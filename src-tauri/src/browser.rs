use std::time::Duration;
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder}, AppHandle, Emitter, Manager,
    PhysicalPosition, PhysicalSize, Rect, Url, WebviewUrl,
};

const LABEL: &str = "onyx-preview";
type Reply<T> = Result<T, String>;

fn allowed(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("").trim_end_matches('.');
    matches!(url.scheme(), "http" | "https")
        && !host.is_empty()
        && !host.ends_with(".localhost")
        && !matches!(host, "tauri.localhost" | "ipc.localhost" | "asset.localhost")
        && !(matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0") && url.port() == Some(1420))
        && url.username().is_empty() && url.password().is_none()
}

pub(super) fn address(raw: &str) -> Reply<Url> {
    let url = Url::parse(raw).map_err(|_| "URL inválida")?;
    if !allowed(&url) { return Err("Usa una dirección web HTTP o HTTPS sin credenciales".into()) }
    Ok(url)
}

#[derive(serde::Deserialize)]
pub struct Area {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    #[serde(default)]
    personal: bool,
}

#[derive(Default)]
pub struct BrowserManager {
    active: std::sync::Mutex<Option<String>>,
}

fn label(tab: u32) -> String {
    format!("{LABEL}-{tab}")
}

impl BrowserManager {
    fn hide(&self, app: &AppHandle, only: Option<&str>) -> Reply<()> {
        let mut active = self.active.lock().map_err(|e| e.to_string())?;
        if let Some(id) = active.as_ref() {
            if only.is_none() || only == Some(id.as_str()) {
                if let Some(view) = app.get_webview(id) {
                    view.hide().map_err(|e| e.to_string())?;
                    if let Some(main) = app.get_webview("main") {
                        let _ = main.set_focus();
                    }
                }
                *active = None;
            }
        }
        Ok(())
    }

    fn layout(&self, app: &AppHandle, id: &str, area: Area, url: Option<String>) -> Reply<()> {
        if area.width > 32768 || area.height > 32768 || area.left < 0 || area.top < 0 {
            return Err("Dimensiones inválidas".into());
        }
        let pos = PhysicalPosition::new(area.left, area.top);
        let size = PhysicalSize::new(area.width.max(1), area.height.max(1));
        let fail = |e: tauri::Error| e.to_string();
        let mut active = self.active.lock().map_err(|e| e.to_string())?;
        let switching = active.as_deref() != Some(id);
        if switching {
            if let Some(old) = active.take().and_then(|key| app.get_webview(&key)) {
                old.hide().map_err(fail)?;
            }
        }
        if let Some(view) = app.get_webview(id) {
            view.set_bounds(Rect { position: pos.into(), size: size.into() }).map_err(fail)?;
            if switching { view.show().map_err(fail)?; }
        } else {
            let target = address(&url.ok_or("Escribe una URL")?)?;
            let parent = app.get_window("main").ok_or("Ventana principal cerrada")?;
            let handle = app.clone();
            let opener = id.to_owned();
            let shortcuts = app.clone();
            let origin = id.to_owned();
            let builder = WebviewBuilder::new(id, WebviewUrl::External(target))
                .incognito(!area.personal)
                .disable_drag_drop_handler()
                // The native child receives its own keystrokes while it has focus.
                .initialization_script(r#"
                    window.addEventListener('keydown', event => {
                        if (event.isTrusted && !event.repeat && (event.ctrlKey || event.metaKey)
                            && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'b') {
                            event.preventDefault();
                            location.assign('onyx-browser://toggle/');
                        }
                    }, true);
                "#)
                .on_navigation(move |url| {
                    if url.as_str() == "onyx-browser://toggle/" {
                        let _ = shortcuts.emit_to("main", "browser-hide", &origin);
                        return false;
                    }
                    allowed(url)
                })
                .on_download(|_, _| false)
                .on_new_window(move |url, _| {
                    if allowed(&url) {
                        let _ = handle.emit_to("main", "browser-open", (&opener, url.as_str()));
                    }
                    NewWindowResponse::Deny
                })
                .on_document_title_changed(|view, title| {
                    let _ = view.app_handle().emit_to("main", "browser-title",
                        (view.label(), title.chars().take(200).collect::<String>()));
                })
                .on_page_load(|view, payload| {
                    if allowed(payload.url()) {
                        let _ = view.app_handle().emit_to("main", "browser-location",
                            (view.label(), payload.url().as_str()));
                    }
                });
            // Use a dedicated WebView2 store, separate from the privileged workspace.
            let builder = if area.personal {
                let profile = app.path().app_local_data_dir().map_err(fail)?.join("BrowserProfile");
                builder.data_directory(profile)
            } else {
                builder
            };
            parent.add_child(builder, pos, size).map_err(fail)?;
        }
        *active = Some(id.to_owned());
        Ok(())
    }
}

#[cfg(windows)]
fn external(target: &Url) -> Reply<()> {
    use windows::core::{HSTRING, PCWSTR, w};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let address = HSTRING::from(target.as_str());
    // The address is validated HTTP(S), NUL terminated, and lives through ShellExecuteW.
    let result = unsafe {
        ShellExecuteW(None, w!("open"), &address, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    if result.0 as isize <= 32 { return Err("No se pudo abrir el navegador del sistema".into()); }
    Ok(())
}

#[cfg(not(windows))]
fn external(target: &Url) -> Reply<()> {
    let launcher = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(launcher).arg(target.as_str())
        .status().map_err(|e| e.to_string())?.success()
        .then_some(()).ok_or_else(|| "No se pudo abrir el navegador del sistema".into())
}

fn check_inspection(url: &Url) -> Reply<()> {
    if url.host_str().is_some_and(|host| host.trim_end_matches('.') == "accounts.google.com") {
        return Err("La página de acceso de Google está protegida".into());
    }
    Ok(())
}

async fn inspect(view: tauri::Webview, script: &str) -> Reply<String> {
    let before = view.url().map_err(|e| e.to_string())?;
    check_inspection(&before)?;
    if !allowed(&before) { return Err("Espera a que termine la navegación".into()); }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let sender = std::sync::Mutex::new(Some(tx));
    view.eval_with_callback(script.to_owned(), move |json| {
        if let Some(tx) = sender.lock().ok().and_then(|mut slot| slot.take()) { let _ = tx.send(json); }
    }).map_err(|e| e.to_string())?;
    let result = tokio::time::timeout(Duration::from_secs(5), rx).await
        .map_err(|_| "La página no respondió")?.map_err(|_| "La pestaña se cerró")?;
    if view.url().map_err(|e| e.to_string())? != before || result.len() > 160_000 {
        return Err("La página cambió o excedió el límite de lectura".into());
    }
    let mut data: serde_json::Value = serde_json::from_str(&result).map_err(|e| e.to_string())?;
    let object = data.as_object_mut().ok_or("La página todavía no está disponible")?;
    object.insert("url".into(), serde_json::Value::String(before.to_string()));
    Ok(data.to_string())
}

// Creation, visibility and navigation are serialized by the main renderer.
#[tauri::command]
pub async fn preview(app: AppHandle, tab: u32, action: String, area: Option<Area>, url: Option<String>) -> Reply<String> {
    let manager = app.state::<BrowserManager>();
    let id = label(tab);
    let view = app.get_webview(&id);
    let fail = |e: tauri::Error| e.to_string();
    match action.as_str() {
        "hide" => manager.hide(&app, Some(&id))?,
        "close" => {
            manager.hide(&app, Some(&id))?;
            if let Some(view) = view { view.close().map_err(fail)?; }
        }
        "layout" => manager.layout(&app, &id, area.ok_or("Faltan dimensiones")?, url)?,
        "external" => {
            let target = address(&url.ok_or("Falta la URL")?)?;
            external(&target)?;
        }
        _ => {
            let view = view.ok_or("Abre primero una página")?;
            match action.as_str() {
                "navigate" => view.navigate(address(&url.ok_or("Falta la URL")?)?).map_err(fail)?,
                "back" => view.eval("window.history.back()").map_err(fail)?,
                "forward" => view.eval("window.history.forward()").map_err(fail)?,
                "reload" => view.reload().map_err(fail)?,
                "location" => return view.url().map(|u| u.to_string()).map_err(fail),
                "metadata" => return inspect(view, include_str!("metadata.js")).await,
                "extract" => return inspect(view, include_str!("extract.js")).await,
                _ => return Err("Acción de navegación desconocida".into()),
            }
        }
    }
    Ok(String::new())
}

#[cfg(windows)]
#[tauri::command]
pub async fn capture_preview(app: AppHandle, tab: u32) -> Reply<String> {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::w;
    let view = app.get_webview(&label(tab)).ok_or("Abre una vista para capturar")?;
    let origin = view.url().map_err(|e| e.to_string())?;
    check_inspection(&origin)?;
    if !allowed(&origin) { return Err("La página aún está cargando".into()) }
    let (send, receive) = tokio::sync::oneshot::channel::<Reply<String>>();
    view.with_webview(move |platform| {
        // Only the child renderer is captured. No desktop or clipboard access.
        let callback = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, result| {
            let data = status.map_err(|e| e.to_string()).and_then(|_| {
                let value: serde_json::Value = serde_json::from_str(&result).map_err(|e| e.to_string())?;
                value["data"].as_str().filter(|s| !s.is_empty() && s.len() <= 5_000_000)
                    .map(str::to_owned).ok_or("Captura vacía o demasiado grande".to_string())
            });
            let _ = send.send(data);
            Ok(())
        }));
        unsafe {
            if let Ok(core) = platform.controller().CoreWebView2() {
                let _ = core.CallDevToolsProtocolMethod(
                    w!("Page.captureScreenshot"),
                    w!("{\"format\":\"jpeg\",\"quality\":82,\"captureBeyondViewport\":false}"),
                    &callback,
                );
            }
        }
    }).map_err(|e| e.to_string())?;
    let data = tokio::time::timeout(Duration::from_secs(10), receive).await
        .map_err(|_| "La captura tardó demasiado")?.map_err(|_| "WebView2 no pudo capturar esta vista")??;
    if view.url().map_err(|e| e.to_string())? != origin {
        return Err("La página cambió durante la captura. Vuelve a intentarlo.".into());
    }
    Ok(data)
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn capture_preview(tab: u32) -> Reply<String> {
    let _ = tab;
    Err("La captura visual de esta edición necesita WebView2 para Windows".into())
}

#[tauri::command]
pub async fn local_online(port: u16) -> bool {
    if port < 1024 || port == 1420 { return false }
    for host in [std::net::IpAddr::from([127,0,0,1]), std::net::IpAddr::from([0u16,0,0,0,0,0,0,1])] {
        if matches!(tokio::time::timeout(Duration::from_millis(330),
            tokio::net::TcpStream::connect((host, port))).await, Ok(Ok(_))) {
            return true;
        }
    }
    false
}

#[derive(Default)]
pub struct Server(std::sync::Mutex<Option<tauri::async_runtime::JoinHandle<()>>>);

// A single read-only document, bound only to loopback. No file browser or shell.
pub async fn serve(app: &AppHandle, html: String) -> Reply<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await.map_err(|e| e.to_string())?;
    let socket = listener.local_addr().map_err(|e| e.to_string())?;
    let route = format!("http://{socket}/");
    let body = std::sync::Arc::new(html);
    let worker = tauri::async_runtime::spawn(async move {
        while let Ok(Ok((mut conn, _))) = tokio::time::timeout(Duration::from_secs(3600), listener.accept()).await {
            let html = body.clone();
            tauri::async_runtime::spawn(async move {
                let mut buf = [0; 8192];
                let _ = tokio::time::timeout(Duration::from_secs(4), async {
                    let mut size = 0;
                    while size < buf.len() && !buf[..size].windows(4).any(|p| p == b"\r\n\r\n") {
                        let n = conn.read(&mut buf[size..]).await?;
                        if n == 0 { return Ok::<(),std::io::Error>(()) }
                        size += n;
                    }
                    let request = String::from_utf8_lossy(&buf[..size]);
                    let valid = request.starts_with("GET /") && request.lines()
                        .any(|l| l.eq_ignore_ascii_case(&format!("Host: {socket}")));
                    if !valid {
                        return conn.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n").await;
                    }
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", html.len());
                    conn.write_all(head.as_bytes()).await?;
                    conn.write_all(html.as_bytes()).await
                }).await;
            });
        }
    });
    let server = app.state::<Server>();
    let mut slot = server.0.lock().map_err(|_| "Servidor local bloqueado")?;
    if let Some(old) = slot.replace(worker) { old.abort(); }
    Ok(route)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_external_http_addresses() {
        for bad in ["file:///C:/Windows/", "javascript:alert(1)", "https://tauri.localhost/",
            "http://127.0.0.1:1420/", "http://user:pass@localhost:3000/", "ipc://main"] {
            assert!(address(bad).is_err());
        }
        for good in ["http://localhost:5173/", "https://example.org/demo", "http://[::1]:8080/"] {
            assert!(address(good).is_ok());
        }
    }
}

#[cfg(windows)]
pub async fn self_test(app: AppHandle) -> Reply<usize> {
    let demo = include_str!("../demo-browser/index.html");
    let url = serve(&app, demo.into()).await?;
    let area = Area { left: 260, top: 115, width: 410, height: 320, personal: false };
    preview(app.clone(), 0, "layout".into(), Some(area), Some(url.clone())).await?;
    let test = async {
        for _ in 0..50 {
            if app.get_webview(&label(0)).and_then(|view| view.url().ok()).is_some_and(|active| active.as_str() == url) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tokio::time::sleep(Duration::from_millis(850)).await;
        let image = capture_preview(app.clone(), 0).await?;
        if image.len() < 3500 || !image.starts_with("/9j/") {
            return Err("WebView2 no devolvió la vista de prueba".to_owned());
        }
        Ok(image.len())
    }.await;
    preview(app, 0, "close".into(), None, None).await?;
    test
}
