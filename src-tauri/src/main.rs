#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod terminal;
mod project_tools;
mod browser_sessions;
mod events;
mod prompt;

use events::Dialogs;
use onyx_core::{
    config::{self, ApiProvider},
    engine::{Command, Settings},
    ext::Choice,
    legal::{FREE_EULA_TEXT, PHRASE, PRO_NDA_TEXT},
    Engine,
};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, State};
use tokio::sync::{mpsc, Mutex, OwnedMutexGuard};

type Response<T> = Result<T, String>;

struct Desktop {
    engine: Arc<Mutex<Engine>>,
    dialogs: Dialogs,
    tools: project_tools::Tools,
}

impl Desktop {
    fn acquire(&self) -> Response<OwnedMutexGuard<Engine>> {
        self.engine.clone().try_lock_owned()
            .map_err(|_| "Hay una tarea en curso".into())
    }

    fn configure(&self, command: Command) -> Response<Settings> {
        self.acquire()?.configure(command).map_err(|e| e.to_string())
    }

    fn submit(&self, app: AppHandle, input: String) -> Response<u64> {
        self.submit_with_view(app, input, None)
    }

    fn submit_with_view(&self, app: AppHandle, input: String, image: Option<String>) -> Response<u64> {
        let (task_id, mut engine, (send, receive)) = onyx_core::dispatch::admit(
            &input, || self.acquire(), mpsc::unbounded_channel,
        )?;
        engine.auto_verify = self.tools.verify.load(std::sync::atomic::Ordering::Relaxed);
        engine.stop_verify = self.tools.stop.clone();
        engine.stop_verify.store(false, std::sync::atomic::Ordering::Relaxed);
        let tools = self.tools.clone();
        let dialogs = self.dialogs.clone();
        tauri::async_runtime::spawn(async move {
            // Git operations and the non-Send turn future stay on the same worker.
            let runtime = tokio::runtime::Handle::current();
            let worker = tauri::async_runtime::spawn_blocking(move || {
                let result = runtime.block_on(engine.execute_desktop(&input, send, image, true));
                (engine, result)
            });
            let success = events::forward(&app, task_id, dialogs, receive).await;
            let mut workspace = None;
            let outcome = match worker.await {
                Ok((guard, result)) => {
                    workspace = Some(guard.workspace().to_owned());
                    tools.change_project(guard.workspace());
                    events::usage(&app, task_id, &guard);
                    drop(guard);
                    result.map(|_| success).map_err(|e| format!("{e:#}"))
                }
                Err(_) => Err("El motor se interrumpió".into()),
            };
            events::finish(&app, task_id, outcome, workspace);
        });
        Ok(task_id)
    }
}

#[tauri::command]
fn pool_status(runtime:State<'_,Arc<onyx_core::provider_pool::Runtime>>)->onyx_core::provider_pool::Snapshot{
    runtime.snapshot(false)
}

#[tauri::command]
fn save_provider_pools(state:State<'_,Desktop>,pools:Vec<onyx_core::provider_pool::ProviderPool>)->Response<Settings>{
    state.acquire()?.edit_catalog(|catalog,_|{catalog.pools=pools;Ok(())}).map_err(|e|e.to_string())
}

#[tauri::command]
fn save_free_provider_key(state:State<'_,Desktop>,provider_id:String,api_key:String,label:String)->Response<Settings>{
    state.acquire()?.edit_catalog(|catalog,pro|catalog.add_key(provider_id,label,api_key,pro)).map_err(|e|e.to_string())
}

#[tauri::command]
fn delete_free_provider_key(state:State<'_,Desktop>,key_id:String)->Response<Settings>{
    state.acquire()?.edit_catalog(|catalog,_|{catalog.remove(&key_id);Ok(())}).map_err(|e|e.to_string())
}

#[tauri::command]
fn free_signup(provider_id:String)->Response<()>{
    let p=onyx_core::free_providers::lookup(&provider_id).map_err(|e|e.to_string())?;
    open::that(p.signup_url).map_err(|e|e.to_string())
}

#[tauri::command]
async fn test_free_provider_key(provider_id:String,api_key:String,model_id:String)->Response<u128>{
    onyx_core::provider_pool::test_key(&provider_id,&api_key,&model_id).await.map_err(|e|e.to_string())
}

#[tauri::command]
fn set_routing_profile(state: State<'_, Desktop>, profile: onyx_core::llm::router::RoutingProfile) -> Response<()> {
    state.acquire()?.set_routing_profile(profile);
    Ok(())
}

#[tauri::command]
async fn workspace_files(state: State<'_, Desktop>) -> Response<Vec<PathBuf>> {
    let root = state.acquire()?.workspace().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        onyx_core::tools::fs_tools::list_files(&root).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_chat(app: AppHandle, markdown: String) -> Response<bool> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app.dialog().file()
            .set_file_name("OnyxHarness.md")
            .add_filter("Markdown", &["md"])
            .blocking_save_file() else { return Ok(false) };
        let mut path = file.into_path().map_err(|e| e.to_string())?;
        if path.extension().is_none() {
            path.set_extension("md");
        }
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md")) {
            return Err("Selecciona un archivo .md".into());
        }
        std::fs::write(path, markdown).map_err(|e| e.to_string())?;
        Ok(true)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn star_on_github() -> Response<()> {
    open::that("https://github.com/saraquinterogomez06-bit/onyx-harness").map_err(|e| e.to_string())
}

#[tauri::command]
fn set_approval_mode(state: State<'_, Desktop>, ask: bool) -> Response<Settings> {
    state.acquire()?.set_approval_mode(ask).map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_models(state: State<'_, Desktop>, provider: String) -> Response<Vec<String>> {
    if state.acquire()?.settings().catalog.pools.iter().any(|p|p.name==provider){return Ok(vec!["auto".into()])}
    let source = state.acquire()?.catalog_provider(&provider).map_err(|e| e.to_string())?;
    source.list_models().await.map_err(|e| e.to_string())
}

#[tauri::command]
fn get_config(state: State<'_, Desktop>) -> Response<Settings> {
    Ok(state.acquire()?.settings())
}

#[tauri::command]
async fn project_map(state: State<'_, Desktop>) -> Response<String> {
    let root = state.acquire()?.workspace().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        onyx_core::RepoMap::build(&root).map(|map| map.text).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn project_summary(state: State<'_, Desktop>) -> Response<serde_json::Value> {
    let root = state.acquire()?.workspace().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let map = onyx_core::RepoMap::build(&root).map_err(|e| e.to_string())?;
        let mut languages = std::collections::BTreeSet::new();
        for path in map.text.lines().filter(|line| !line.starts_with(' ')) {
            let language = match std::path::Path::new(path).extension().and_then(|s| s.to_str()) {
                Some("rs") => "Rust",
                Some("tsx" | "ts" | "mts" | "cts") => "TS",
                Some("js" | "jsx") => "JS",
                Some("py" | "pyi") => "Python",
                Some("html" | "htm") => "HTML",
                Some("css") => "CSS",
                Some("json") => "JSON",
                Some("md" | "markdown") => "Markdown",
                _ => continue,
            };
            languages.insert(language);
        }
        Ok(serde_json::json!({"workspace": root, "files": map.files, "languages": languages}))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_changes(state: State<'_, Desktop>, checkpoint: String) -> Response<Vec<(PathBuf, String)>> {
    let engine = state.acquire()?;
    tauri::async_runtime::spawn_blocking(move || {
        engine.changes(&checkpoint).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn new_session(state: State<'_, Desktop>, workspace: PathBuf, history: Vec<(String, String)>) -> Response<()> {
    let mut engine = state.acquire()?;
    if engine.workspace() != workspace.as_path() {
        return Err("El proyecto cambió durante la apertura del chat".into());
    }
    engine.restore_conversation(history);
    Ok(())
}

#[tauri::command]
fn set_workspace(state: State<'_, Desktop>, path: PathBuf) -> Response<Settings> {
    let mut engine = state.acquire()?;
    engine.set_workspace(&path).map_err(|e| e.to_string())?;
    state.tools.change_project(engine.workspace());
    Ok(engine.settings())
}

#[tauri::command]
fn get_agreements() -> serde_json::Value {
    serde_json::json!({"eula": FREE_EULA_TEXT, "nda": PRO_NDA_TEXT, "phrase": PHRASE})
}

#[tauri::command]
fn accept_eula(state: State<'_, Desktop>) -> Response<Settings> {
    state.configure(Command::Accept)
}

// Environment references are only created by trusted local configuration.
// A webview cannot bind an arbitrary environment variable to a new endpoint.
#[tauri::command]
async fn start_oauth_login(state: State<'_, Desktop>, provider: String) -> Response<Settings> {
    let mut engine = state.acquire()?;
    engine.oauth_ready(&provider).map_err(|e| e.to_string())?;
    onyx_core::oauth_login::start_oauth_login(&provider, |url| {
        open::that(url).map_err(Into::into)
    }).await.map_err(|e| e.to_string())?;
    engine.configure(Command::OAuth(provider)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn disconnect_oauth(state: State<'_, Desktop>, provider: String) -> Response<Settings> {
    let engine = state.acquire()?;
    onyx_core::oauth_login::disconnect_oauth(&provider).await.map_err(|e| e.to_string())?;
    Ok(engine.settings())
}

#[tauri::command]
fn get_auth_status() -> Response<std::collections::BTreeMap<String, onyx_core::oauth_login::Status>> {
    onyx_core::oauth_login::get_auth_status().map_err(|e| e.to_string())
}

fn literal_key(key: String) -> Response<String> {
    let key = key.trim();
    if key.starts_with("oauth:") || key.starts_with("env:") || key.chars().any(char::is_control) {
        return Err("Usa una clave literal o configura la variable en el perfil local".into());
    }
    Ok(key.to_owned())
}

#[tauri::command]
fn add_provider(state: State<'_, Desktop>, mut provider: ApiProvider) -> Response<Settings> {
    provider.api_key = literal_key(provider.api_key)?;
    state.configure(Command::Add(provider))
}

#[tauri::command]
fn set_api_key(state: State<'_, Desktop>, provider: String, api_key: String) -> Response<Settings> {
    state.configure(Command::ApiKey(provider, literal_key(api_key)?))
}

#[tauri::command]
fn remove_api_key(state: State<'_, Desktop>, provider: String) -> Response<Settings> {
    state.configure(Command::ApiKey(provider, String::new()))
}

#[tauri::command]
fn select_provider(state: State<'_, Desktop>, name: String) -> Response<Settings> {
    state.configure(Command::Select(name))
}

#[tauri::command]
fn set_models(
    state: State<'_, Desktop>,
    explorer_provider: String,
    explorer_model: String,
    architect_provider: String,
    architect_model: String,
) -> Response<Settings> {
    state.configure(Command::Models([
        explorer_provider, explorer_model, architect_provider, architect_model,
    ]))
}

#[tauri::command]
fn select_pro_bundle(state: State<'_, Desktop>, path: String) -> Response<Settings> {
    state.configure(Command::Bundle(path))
}

#[tauri::command]
fn accept_pro_nda(state: State<'_, Desktop>, phrase: String) -> Response<Settings> {
    state.configure(Command::Confirm(phrase))
}

#[tauri::command]
fn cancel_pro_nda(state: State<'_, Desktop>) -> Response<Settings> {
    state.configure(Command::Cancel)
}

#[tauri::command]
fn recent_checkpoints(state: State<'_, Desktop>) -> Response<Vec<(String, i64, Vec<PathBuf>)>> {
    state.acquire()?.checkpoints().map_err(|e| e.to_string())
}

#[tauri::command]
fn send_message(app: AppHandle, state: State<'_, Desktop>, message: String) -> Response<u64> {
    state.submit(app, message)
}

#[tauri::command]
fn undo(app: AppHandle, state: State<'_, Desktop>, checkpoint: Option<String>) -> Response<u64> {
    state.submit(app, checkpoint.map_or_else(|| "/undo".into(), |id| format!("/undo {id}")))
}

#[tauri::command]
fn swarm(app: AppHandle, state: State<'_, Desktop>, goal: String) -> Response<u64> {
    state.submit(app, format!("/swarm {}", goal.trim()))
}

#[tauri::command]
fn mcp_credential_page(id:String)->Response<()>{
    let e=onyx_core::ext::directory::entry(&id).map_err(|e|e.to_string())?;
    if !e.credentials.starts_with("https://"){return Err("URL inválida".into())}
    open::that(&e.credentials).map_err(|e|e.to_string())
}

#[tauri::command]
fn mcp(app: AppHandle, state: State<'_, Desktop>, source: Option<String>) -> Response<u64> {
    state.submit(app, format!("/mcp {}", source.unwrap_or_default()))
}

#[tauri::command]
fn skills(app: AppHandle, state: State<'_, Desktop>, source: Option<String>) -> Response<u64> {
    state.submit(app, format!("/skills {}", source.unwrap_or_default()))
}

#[tauri::command]
fn respond_dialog(state: State<'_, Desktop>, dialog_id: u64, choice: Choice) -> Response<()> {
    state.dialogs.respond(dialog_id, choice)
}

#[tauri::command]
fn send_view(app: AppHandle, state: State<'_, Desktop>, message: String, image: String) -> Response<u64> {
    if !image.starts_with("/9j/") || image.len() > 5_000_000 ||
        !image.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)) {
        return Err("La captura JPEG no es válida".into());
    }
    let goal = format!("Analiza la captura adjunta del navegador. {}", message.trim());
    state.submit_with_view(app, goal, Some(image))
}

#[tauri::command]
fn personal_trial(state: State<'_, Desktop>) -> Response<Settings> {
    let path = trial_path()?;
    state.configure(Command::Bundle(path.display().to_string()))
}

fn trial_path() -> Response<PathBuf> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Falta la carpeta de la aplicación")?;
    let bundle = dir.join("pro.bundle");
    onyx_core::pro::runtime::Bundle::open(&bundle).map_err(|e| e.to_string())?;
    Ok(bundle)
}

#[tauri::command]
async fn demo_server(app: AppHandle) -> Response<String> {
    browser::serve(&app, include_str!("../demo-browser/index.html").into()).await
}

#[tauri::command]
fn trial_mode() -> bool {
    !std::env::args_os().any(|arg| arg == "--comprobar-vista-local")
        && (cfg!(feature = "personal-pro")
            || (cfg!(debug_assertions) && std::env::var("ONYX_DESKTOP_TRIAL").as_deref() == Ok("local")))
}

/// Optional startup probe. Normal launches do not write a report or exit.
static MAIN_ENTRY: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

#[tauri::command]
fn startup_ready(app: AppHandle, stage: String, ok: bool) -> Response<()> {
    let Some(start) = MAIN_ENTRY.get() else { return Ok(()) };
    let elapsed = start.elapsed().as_micros();
    let path = std::env::temp_dir().join(format!("onyx-ready-{}.json", std::process::id()));
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(file, &serde_json::json!({
        "main_us": elapsed, "stage": stage, "ok": ok
    })).map_err(|e| e.to_string())?;
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

fn main() {
    let launch = std::time::Instant::now();
    if std::env::args_os().any(|arg| arg == "--startup-bench") {
        let _ = MAIN_ENTRY.set(launch);
    }
    // The local startup probe must not read or update the user's profile.
    let probe_dir = MAIN_ENTRY.get().map(|_| tempfile::tempdir().expect("startup folder"));
    let profile = probe_dir.as_ref().map_or_else(config::directory, |dir| Ok(dir.path().to_owned()));
    let mut engine = profile.and_then(Engine::load)
        .expect("No se pudo abrir el perfil de OnyxHarness");
    if trial_mode() {
        let demo = std::env::current_exe().ok().and_then(|exe| {
            let adjacent = exe.parent()?.join("demo-browser");
            if adjacent.is_dir() { Some(adjacent) } else { None }
        }).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("demo-browser"));
        if demo.is_dir() { let _ = engine.set_workspace(&demo); }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(engine.pool_runtime())
        .manage(Desktop { engine: Arc::new(Mutex::new(engine)), dialogs: Dialogs::default(), tools: Default::default() })
        .manage(browser::Server::default())
        .manage(browser::BrowserManager::default())
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                use tauri::Manager;
                window.state::<Desktop>().tools.close();
            }
            if window.label() == "main" && matches!(event,
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) |
                tauri::WindowEvent::ScaleFactorChanged { .. }) {
                prompt::reposition(window);
            }
        })
        .setup(|app| {
            use tauri::{Manager,Emitter};
            let handle=app.handle().clone();
            let _=app.state::<Arc<onyx_core::provider_pool::Runtime>>().notify.set(Box::new(move |snapshot|{
                let _=handle.emit("pool-health",snapshot);
            }));
            #[cfg(windows)]
            if std::env::args_os().any(|arg| arg == "--comprobar-vista-local") {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let result = tokio::time::timeout(std::time::Duration::from_secs(30), async {
                        trial_path().map_err(|detail| format!("Pro: {detail}"))?;
                        browser::self_test(handle.clone()).await
                    }).await;
                    if let Ok(Err(detail)) = &result {
                        let _ = std::fs::write("diagnostico-webview2.txt", detail);
                    }
                    handle.exit(match result {
                        Ok(Ok(_)) => 0,
                        Ok(Err(_)) => 2,
                        Err(_) => 3,
                    });
                });
            }
            Ok(())
        })
        .invoke_handler({
            let dispatch = desktop_commands();
            let prompt_only = prompt_commands();
            move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
                let label = invoke.message.webview().label().to_owned();
                if label.starts_with(prompt::PREFIX) {
                    return prompt_only(invoke);
                }
                if label != "main" {
                    invoke.resolver.reject("La vista externa no puede usar el motor");
                    return true;
                }
                dispatch(invoke)
            }
        })
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar OnyxHarness");
}

fn prompt_commands() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![prompt::agent_prompt_data, prompt::answer_agent_prompt]
}

fn desktop_commands() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
            browser_sessions::load_chat_browser_state, browser_sessions::save_chat_browser_state,
            startup_ready, browser::preview, browser::capture_preview, browser::local_online,
            send_view, demo_server, personal_trial, project_map, trial_mode,
            project_tools::find_text, project_tools::cancel_search, project_tools::auto_verify, project_tools::cancel_verify,
            terminal::open_terminal, terminal::terminal_input, terminal::resize_terminal, terminal::close_terminal,
            pool_status, save_provider_pools, save_free_provider_key, delete_free_provider_key, free_signup, test_free_provider_key,
            workspace_files, set_routing_profile, export_chat, star_on_github,
            project_summary, get_changes, new_session, get_config, start_oauth_login, disconnect_oauth, get_auth_status, set_workspace, get_agreements, accept_eula, add_provider,
            set_api_key, remove_api_key, select_provider, set_models, list_models, set_approval_mode,
            select_pro_bundle, accept_pro_nda, cancel_pro_nda,
            send_message, recent_checkpoints, undo, swarm, mcp_credential_page, mcp, skills, respond_dialog,
    ]
}
