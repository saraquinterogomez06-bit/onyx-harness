use onyx_core::{
    ext::{Choice, Dialog, Mode},
    harness::engine::State,
    HarnessEvent,
};
use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc::UnboundedReceiver, oneshot};

use onyx_core::dispatch::next_id;

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Progress { state: State },
    Text { text: String },
    PoolDraft { delta: Option<String> },
    Dialog {
        dialog_id: u64,
        mode: Mode,
        title: String,
        detail: String,
        rows: Vec<String>,
    },
    AskUserPrompt {
        dialog_id: u64,
        question: String,
        options: Vec<String>,
        context: String,
        floating: bool,
    },
    PromptClosed { dialog_id: u64 },
    FileChanged { path: String },
    LocalServer { url: String },
    LocalOutput { text: String },
    Checkpoint { id: String },
    Usage { input: u64, output: u64, cached: u64, partial: bool, savings: Option<(f64, f64)> },
    Ready { savings_percent: Option<f64> },
    Intervention { detail: String },
    Finished { success: bool, workspace: Option<std::path::PathBuf> },
}

#[derive(Clone, Serialize)]
struct Payload {
    task_id: u64,
    #[serde(flatten)]
    event: Event,
}

fn emit(app: &AppHandle, task_id: u64, event: Event) -> bool {
    let payload = Payload { task_id, event };
    app.emit_to("main", "harness-event", payload).is_ok()
}

struct Pending {
    id: u64,
    mode: Mode,
    rows: usize,
    prompt: Option<crate::prompt::Data>,
    reply: oneshot::Sender<Choice>,
}

impl Pending {
    fn accepts(&self, choice: &Choice) -> bool {
        match (self.mode, choice) {
            (_, Choice::Cancel) | (Mode::Confirm, Choice::Accept) | (Mode::List, Choice::Add) => true,
            (Mode::List, Choice::Remove(i) | Choice::Toggle(i)) => *i < self.rows,
            (Mode::List, Choice::Value(v)) => !v.is_empty() && v.len() <= 2048,
            (Mode::Input | Mode::Credential, Choice::Value(v)) => !v.trim().is_empty(),
            (Mode::AgentPrompt, Choice::Value(v)) => !v.trim().is_empty() && v.len() <= 6000,
            _ => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Dialogs(Arc<Mutex<Option<Pending>>>);

impl Dialogs {
    pub fn prompt(&self, id: u64) -> Result<crate::prompt::Data, String> {
        self.0.lock().map_err(|_| "Canal cerrado")?.as_ref()
            .filter(|item| item.id == id).and_then(|item| item.prompt.clone())
            .ok_or_else(|| "Pregunta caducada".into())
    }

    pub fn respond(&self, id: u64, choice: Choice) -> Result<(), String> {
        let mut slot = self.0.lock().map_err(|_| "Canal de diálogo cerrado")?;
        let current = slot.as_ref().filter(|d| d.id == id).ok_or("Diálogo caducado")?;
        if !current.accepts(&choice) {
            return Err("Respuesta incompatible con el diálogo".into());
        }
        let current = slot.take().ok_or("Diálogo caducado")?;
        current.reply.send(choice).map_err(|_| "Diálogo cerrado".into())
    }

    async fn relay(&self, app: &AppHandle, task_id: u64, dialog: Dialog) {
        let Dialog { title, detail, rows, mode, mut send } = dialog;
        let dialog_id = next_id();
        let prompt = (mode == Mode::AgentPrompt).then(|| crate::prompt::Data {
            dialog_id, question: title.clone(), options: rows.clone(), context: detail.clone(),
        });
        let (reply, receive) = oneshot::channel();
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(Pending { id: dialog_id, mode, rows: rows.len(), prompt, reply });
        } else {
            let _ = send.send(Choice::Cancel);
            return;
        }
        let event = if mode == Mode::AgentPrompt {
            let floating = crate::prompt::open(app, dialog_id).is_ok();
            Event::AskUserPrompt { dialog_id, question: title, context: detail, options: rows, floating }
        } else {
            Event::Dialog { dialog_id, mode, title, detail, rows }
        };
        let answer = if emit(app, task_id, event) {
            tokio::select! {
                _ = send.closed() => Choice::Cancel,
                reply = tokio::time::timeout(Duration::from_secs(600), receive) =>
                    reply.ok().and_then(Result::ok).unwrap_or(Choice::Cancel),
            }
        } else {
            Choice::Cancel
        };
        if let Ok(mut slot) = self.0.lock() {
            slot.take();
        }
        if mode == Mode::AgentPrompt {
            crate::prompt::dismiss(app, dialog_id);
            emit(app, task_id, Event::PromptClosed { dialog_id });
        }
        if mode!=Mode::AgentPrompt {emit(app,task_id,Event::PromptClosed{dialog_id});}
        let _ = send.send(answer);
    }
}

// Drain only ready fragments. Never wait for another token or cross a
// discard, confirmation, approval or progress boundary.
struct EventStream {
    events: UnboundedReceiver<HarnessEvent>,
    pending: Option<HarnessEvent>,
}

impl EventStream {
    async fn next(&mut self) -> Option<HarnessEvent> {
        let mut first = match self.pending.take() {
            Some(event) => event,
            None => self.events.recv().await?,
        };
        let (text, draft) = match &mut first {
            HarnessEvent::PoolDraft(Some(text)) => (text, true),
            HarnessEvent::Text(text) => (text, false),
            _ => return Some(first),
        };
        for _ in 1..256 {
            if text.len() >= 16384 {
                break;
            }
            let Ok(event) = self.events.try_recv() else { break };
            match event {
                HarnessEvent::PoolDraft(Some(delta)) if draft => text.push_str(&delta),
                HarnessEvent::Text(delta) if !draft && !delta.starts_with("\n\n**") => {
                    text.push_str(&delta)
                }
                other => {
                    self.pending = Some(other);
                    break;
                }
            }
        }
        Some(first)
    }
}

pub async fn forward(
    app: &AppHandle,
    task_id: u64,
    dialogs: Dialogs,
    events: UnboundedReceiver<HarnessEvent>,
) -> bool {
    let mut success = true;
    let mut stream = EventStream { events, pending: None };
    while let Some(event) = stream.next().await {
        let event = match event {
            HarnessEvent::Progress(state) => Event::Progress { state },
            HarnessEvent::LocalOutput(text) => Event::LocalOutput { text },
            HarnessEvent::Preview(html) => match crate::browser::serve(app, html).await {
                Ok(url) => Event::LocalServer { url },
                Err(detail) => {
                    success = false;
                    Event::Intervention { detail }
                }
            },
            HarnessEvent::WorkspaceChanged(root) => {
                use tauri::Manager;
                app.state::<crate::Desktop>().tools.change_project(&root);
                continue;
            }
            HarnessEvent::Text(text) => Event::Text { text },
            HarnessEvent::PoolDraft(delta) => Event::PoolDraft { delta },
            HarnessEvent::FileChanged(path) => Event::FileChanged { path },
            HarnessEvent::Checkpoint(id) => Event::Checkpoint { id },
            HarnessEvent::Ready(savings_percent) => Event::Ready { savings_percent },
            HarnessEvent::Intervention(detail) => {
                success = false;
                Event::Intervention { detail }
            }
            HarnessEvent::Dialog(dialog) => {
                dialogs.relay(app, task_id, dialog).await;
                continue;
            }
        };
        emit(app, task_id, event);
    }
    success
}

pub fn usage(app: &AppHandle, task_id: u64, engine: &onyx_core::Engine) {
    let turn = engine.turn_usage();
    emit(app, task_id, Event::Usage {
        input: turn.input,
        output: turn.output,
        cached: turn.cached,
        partial: turn.partial,
        savings: engine.settings().savings,
    });
}

pub fn finish(app: &AppHandle, task_id: u64, result: Result<bool, String>, workspace: Option<std::path::PathBuf>) {
    let success = result.unwrap_or_else(|detail| {
        emit(app, task_id, Event::Intervention { detail });
        false
    });
    emit(app, task_id, Event::Finished { success, workspace });
    if app.get_window("main").is_some_and(|window| window.is_focused().unwrap_or(true)) {
        return;
    }
    let body = if success { "Tarea finalizada" } else { "La tarea requiere atención" };
    // Never put project details, user messages or credentials on the lock screen.
    if app.notification().builder().title("OnyxHarness").body(body).show().is_err() {
        eprintln!("No se pudo entregar la notificación de OnyxHarness");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_are_correlated_checked_and_single_use() {
        let dialogs = Dialogs::default();
        let (reply, mut rx) = oneshot::channel();
        *dialogs.0.lock().unwrap() = Some(Pending { id: 8, mode: Mode::List, rows: 1, prompt: None, reply });
        assert!(dialogs.respond(7, Choice::Cancel).is_err());
        assert!(dialogs.respond(8, Choice::Accept).is_err());
        assert!(dialogs.respond(8, Choice::Remove(1)).is_err());
        assert!(dialogs.respond(8, Choice::Toggle(0)).is_ok());
        assert!(matches!(rx.try_recv(), Ok(Choice::Toggle(0))));
        assert!(dialogs.respond(8, Choice::Cancel).is_err());
    }

    #[test]
    fn progress_preserves_retry_count() {
        let payload = Payload { task_id: 3, event: Event::Progress { state: State::SelfHealing(2) } };
        assert_eq!(serde_json::to_value(payload).unwrap(), serde_json::json!({
            "task_id": 3, "type": "progress", "state": {"name": "self_healing", "attempt": 2}
        }));
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    #[tokio::test]
    async fn keeps_discard_commit_and_verification_in_order() {
        use HarnessEvent::{PoolDraft, Text};
        let (tx, events) = unbounded_channel();
        let mut stream = EventStream { events, pending: None };
        tx.send(PoolDraft(Some("old".into()))).unwrap();
        assert!(matches!(stream.next().await, Some(PoolDraft(Some(s))) if s == "old"));
        for event in [
            PoolDraft(None), PoolDraft(Some("Sí".into())), PoolDraft(Some(" ⚡".into())),
            Text("Sí ⚡".into()), Text("\n\n**Auto-Verify**".into()), Text(" ok".into()),
        ] {
            tx.send(event).unwrap();
        }
        drop(tx);
        assert!(matches!(stream.next().await, Some(PoolDraft(None))));
        assert!(matches!(stream.next().await, Some(PoolDraft(Some(s))) if s == "Sí ⚡"));
        assert!(matches!(stream.next().await, Some(Text(s)) if s == "Sí ⚡"));
        assert!(matches!(stream.next().await, Some(Text(s)) if s == "\n\n**Auto-Verify** ok"));
        assert!(stream.next().await.is_none());
    }

    #[tokio::test]
    async fn measures_queued_draft_delivery() {
        use HarnessEvent::PoolDraft;
        for count in [1, 256, 4096, 32768] {
            let (tx, events) = unbounded_channel();
            for _ in 0..count {
                tx.send(PoolDraft(Some("abcd".into()))).unwrap();
            }
            drop(tx);
            let mut stream = EventStream { events, pending: None };
            let mut payloads = 0;
            let mut output = String::new();
            while let Some(event) = stream.next().await {
                let PoolDraft(Some(text)) = event else { panic!("unexpected event") };
                payloads += 1;
                output.push_str(&text);
            }
            assert_eq!(output, "abcd".repeat(count));
            assert_eq!(payloads, (count + 255) / 256);
            println!("{count} queued fragments -> {payloads} draft payloads");
        }
    }
}
