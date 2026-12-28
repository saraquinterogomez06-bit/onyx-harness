use crate::{Choice, Desktop, Response};
use serde::Serialize;
use tauri::{
    webview::WebviewBuilder, window::WindowBuilder, AppHandle, Manager, PhysicalPosition,
    State, Webview, WebviewUrl, Window,
};

pub const PREFIX: &str = "onyx-question-";

#[derive(Clone, Serialize)]
pub struct Data {
    pub dialog_id: u64,
    pub question: String,
    pub options: Vec<String>,
    pub context: String,
}

fn request_id(view: &Webview) -> Response<u64> {
    view.label().strip_prefix(PREFIX).and_then(|id| id.parse().ok()).ok_or("Vista inválida".into())
}

#[tauri::command]
pub fn agent_prompt_data(view: Webview, state: State<'_, Desktop>) -> Response<Data> {
    state.dialogs.prompt(request_id(&view)?)
}

#[tauri::command]
pub fn answer_agent_prompt(view: Webview, state: State<'_, Desktop>, answer: Option<String>) -> Response<()> {
    let id = request_id(&view)?;
    state.dialogs.prompt(id)?;
    state.dialogs.respond(id, answer.map(Choice::Value).unwrap_or(Choice::Cancel))
}

fn anchor(main: &Window, card: &Window) -> tauri::Result<()> {
    let origin = main.inner_position()?;
    let size = main.inner_size()?;
    let scale = main.scale_factor()?;
    let margin = (18.0 * scale).round() as i32;
    let height = card.outer_size()?.height as i32;
    card.set_position(PhysicalPosition::new(
        origin.x + margin, origin.y + (size.height as i32 - height - margin).max(0),
    ))
}

pub fn reposition(main: &Window) {
    for (label, card) in main.app_handle().windows() {
        if label.starts_with(PREFIX) {
            let _ = anchor(main, &card);
        }
    }
}

// An owned window sits above the native browser children without hiding the page
// or making the prompt topmost over unrelated applications.
pub fn open(app: &AppHandle, id: u64) -> Response<()> {
    let main = app.get_window("main").ok_or("Ventana principal cerrada")?;
    let label = format!("{PREFIX}{id}");
    let card = WindowBuilder::new(app, label.clone())
        .title("OnyxHarness")
        .parent(&main).map_err(|e| e.to_string())?
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .closable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .inner_size(360.0, 250.0)
        .build().map_err(|e| e.to_string())?;
    let attach = || -> tauri::Result<()> {
        anchor(&main, &card)?;
        let builder = WebviewBuilder::new(label.clone(), WebviewUrl::App("index.html".into()))
            .disable_drag_drop_handler()
            .on_navigation(|url| {
                matches!(url.scheme(), "tauri" | "http" | "https") &&
                    matches!(url.host_str(), Some("tauri.localhost" | "localhost")) &&
                    matches!(url.path(), "/" | "/index.html")
            })
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
        card.add_child(builder, PhysicalPosition::new(0, 0), card.inner_size()?)?;
        card.show()
    };
    if let Err(e) = attach() {
        let _ = card.destroy();
        return Err(e.to_string());
    }
    Ok(())
}

pub fn dismiss(app: &AppHandle, id: u64) {
    if let Some(card) = app.get_window(&format!("{PREFIX}{id}")) {
        let _ = card.destroy();
    }
}
