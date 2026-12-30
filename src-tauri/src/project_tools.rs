use super::{Desktop, Response};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use tauri::State;

#[derive(Default, Clone)]
pub(super) struct Tools {
    pub terminal: Arc<Mutex<Option<super::terminal::Session>>>,
    pub verify: Arc<AtomicBool>,
    pub stop: Arc<AtomicBool>,
    epoch: Arc<AtomicU64>,
}

impl Tools {
    pub fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.epoch.fetch_add(1, Ordering::Relaxed);
        self.terminal.lock().unwrap().take();
    }
    pub fn change_project(&self, root: &Path) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
        let mut slot = self.terminal.lock().unwrap();
        if slot.as_ref().is_some_and(|s| s.root != root) {
            slot.take();
        }
    }
}

#[tauri::command]
pub async fn find_text(
    state: State<'_, Desktop>,
    workspace: PathBuf,
    query: String,
) -> Response<onyx_core::tools::search::Results> {
    let epoch = state.tools.epoch.clone();
    let id = epoch.fetch_add(1, Ordering::Relaxed) + 1;
    let root = {
        let engine = state.acquire()?;
        if engine.stage() != onyx_core::engine::Stage::Workspace {
            return Err("Elige el proyecto activo".into());
        }
        engine.workspace().to_owned()
    };
    if root != workspace {
        return Err("El proyecto cambió".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        onyx_core::tools::search::search(&root, &query, &epoch, id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cancel_search(state: State<'_, Desktop>) {
    state.tools.epoch.fetch_add(1, Ordering::Relaxed);
}

#[tauri::command]
pub fn auto_verify(state: State<'_, Desktop>, enabled: bool) {
    state.tools.verify.store(enabled, Ordering::Relaxed);
}

#[tauri::command]
pub fn cancel_verify(state: State<'_, Desktop>) {
    state.tools.stop.store(true, Ordering::Relaxed);
}
