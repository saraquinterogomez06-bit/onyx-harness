use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

type Sessions = BTreeMap<String, Session>;
static DISK: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    tabs: Vec<Tab>,
    active_tab_id: u32,
}

#[derive(Serialize, Deserialize)]
struct Tab {
    id: u32,
    url: String,
    title: String,
    #[serde(rename = "favicon", alias = "icon", default)]
    icon: String,
}

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().home_dir().map_err(|e| e.to_string())?.join(".onyx-harness");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("browser_sessions.json"))
}

fn validate(sessions: &Sessions) -> Result<(), String> {
    let mut ids = HashSet::new();
    for (chat, session) in sessions {
        if chat.is_empty() || (session.active_tab_id != 0 &&
            !session.tabs.iter().any(|tab| tab.id == session.active_tab_id)) {
            return Err("Chat o pestaña activa inválidos".into());
        }
        for tab in &session.tabs {
            if tab.id == 0 || !ids.insert(tab.id) {
                return Err("Identificador de pestaña duplicado o reservado".into());
            }
            if !tab.url.is_empty() { super::browser::address(&tab.url)?; }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn load_chat_browser_state(app: AppHandle) -> Result<Sessions, String> {
    let _guard = DISK.lock().map_err(|e| e.to_string())?;
    let file = match File::open(path(&app)?) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Sessions::new()),
        Err(e) => return Err(e.to_string()),
    };
    let sessions = serde_json::from_reader(file).map_err(|e| e.to_string())?;
    validate(&sessions)?;
    Ok(sessions)
}

// Commit both sides of a transfer together. Never truncate the last valid snapshot.
#[tauri::command]
pub async fn save_chat_browser_state(app: AppHandle, sessions: Sessions) -> Result<(), String> {
    validate(&sessions)?;
    let _guard = DISK.lock().map_err(|e| e.to_string())?;
    let destination = path(&app)?;
    let mut tmp = tempfile::NamedTempFile::new_in(destination.parent().ok_or("Ruta inválida")?)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut tmp, &sessions).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(destination).map_err(|e| e.to_string())?;
    Ok(())
}
