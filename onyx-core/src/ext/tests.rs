use super::*;
use anyhow::Result;
use serde_json::{json, Value};
use std::fs;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

#[test]
fn skills_are_lazy_and_scoped() -> Result<()> {
    let home = tempfile::tempdir()?;
    let root = tempfile::tempdir()?;
    let mut store = Skills::scan(home.path(), root.path())?;
    let md="---\nname: rust\ndescription: Revisar crates\ntriggers: [compila, Rust]\n---\nCONTENIDO PRIVADO";
    store.create_or_import_skill(md, "test")?;
    assert!(!store.catalog().contains("PRIVADO"));
    assert!(store.matching("lee").is_empty());
    assert!(store.matching("COMPILA").contains_key("rust"));
    assert!(store
        .create_or_import_skill("---\nname: ../bad\n---\nmal", "test")
        .is_err());
    let local = root.path().join(".harness/skills");
    fs::create_dir_all(&local)?;
    fs::write(local.join("a.md"), md.replace("PRIVADO", "LOCAL"))?;
    let mut store = Skills::scan(home.path(), root.path())?;
    assert!(store.load_skill("rust")?.contains("LOCAL"));
    store.change(1, false)?;
    assert!(Skills::scan(home.path(), root.path())?
        .load_skill("rust")?
        .contains("PRIVADO"));
    store.change(1, true)?;
    assert!(!local.join("a.md").exists());
    Ok(())
}

#[test]
fn conversational_install() {
    assert_eq!(
        intent("instala este MCP: npx -y test"),
        Some(("install_mcp_from_url", "npx -y test"))
    );
    assert_eq!(
        intent("aprende esta skill: https://example.com/doc.md"),
        Some(("create_or_import_skill", "https://example.com/doc.md"))
    );
    assert_eq!(
        intent("guarda lo que acabamos de hacer como una skill"),
        Some(("create_or_import_skill", "recent"))
    );
    assert!(intent("lee los tests de MCP").is_none());
}

#[tokio::test]
async fn capture_previous_turn_and_load_on_demand() -> Result<()> {
    let home = tempfile::tempdir()?;
    let root = tempfile::tempdir()?;
    let mut engine = Extensions::default();
    let (events, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut memory = ContextBudget::default();
    memory.remember(crate::harness::context_manager::Turn {
        goal: "Compila en Windows".into(),
        answer: "Ejecuta cargo check --locked".into(),
        ..Default::default()
    });
    engine
        .prepare(home.path(), root.path(), "", &events)
        .await?;
    let save = Call {
        id: String::new(),
        name: "create_or_import_skill".into(),
        arguments: json!({"source":"recent"}),
    };
    let modal = async {
        let Some(HarnessEvent::Dialog(dialog)) = rx.recv().await else {
            panic!("Falta la confirmación")
        };
        assert!(dialog.detail.contains("cargo check"));
        let _ = dialog.send.send(Choice::Accept);
    };
    let (result, ()) = tokio::join!(engine.invoke(home.path(), &memory, &events, &save), modal);
    result?;
    engine
        .prepare(home.path(), root.path(), "otra tarea", &events)
        .await?;
    assert!(!engine.system().contains("cargo check"));
    let name = engine
        .skills
        .catalog()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    let by_name = Call {
        id: String::new(),
        name: "create_or_import_skill".into(),
        arguments: json!({"source": &name}),
    };
    assert!(engine.invoke(home.path(), &memory, &events, &by_name).await?.contains("cargo check"));
    let load = Call {
        id: String::new(),
        name: "load_skill".into(),
        arguments: json!({"name":name}),
    };
    engine.invoke(home.path(), &memory, &events, &load).await?;
    assert!(engine.system().contains("cargo check"));
    engine
        .prepare(
            home.path(),
            root.path(),
            "Compila en Windows otra vez",
            &events,
        )
        .await?;
    assert!(engine.system().contains("cargo check"));
    Ok(())
}

#[tokio::test]
async fn stdio_process() -> Result<()> {
    let code = r#"
import sys,json
for line in sys.stdin:
    msg=json.loads(line)
    if "id" not in msg: continue
    result={"initialize":{"protocolVersion":"2025-06-18"},"tools/list":{"tools":[{"name":"echo","inputSchema":{"type":"object"}}]},"tools/call":{"content":[{"type":"text","text":"ok"}]}}
    print(json.dumps({"jsonrpc":"2.0","id":msg["id"],"result":result[msg["method"]]}),flush=True)
"#;
    let cfg = mcp::Server {
        command: if cfg!(windows) { "python" } else { "python3" }.into(),
        args: vec!["-c".into(), code.into()],
        ..Default::default()
    };
    let mut conn = Connection::connect("demo", &cfg).await?;
    let key = conn.tools[0].name.clone();
    assert!(conn.call(&key, &json!({})).await?.contains("ok"));
    conn.disconnect().await;
    let profile = tempfile::tempdir()?;
    let workspace = tempfile::tempdir()?;
    let mut ext = Extensions::default();
    let (events, mut rx) = tokio::sync::mpsc::unbounded_channel();
    ext.prepare(profile.path(), workspace.path(), "", &events)
        .await?;
    let mut fixture = cfg;
    fixture
        .env
        .insert("DEMO_API_KEY".into(), "env:ONYX_FIXTURE_ABSENT".into());
    let modal = async {
        for action in [Choice::Accept, Choice::Value("dummy-credential".into())] {
            let Some(HarnessEvent::Dialog(dialog)) = rx.recv().await else {
                panic!("Falta el diálogo")
            };
            if matches!(action, Choice::Value(_)) {
                assert!(dialog.mode == Mode::Credential)
            }
            let _ = dialog.send.send(action);
        }
    };
    let (result, ()) = tokio::join!(
        ext.activate(profile.path(), &events, "fixture".into(), fixture),
        modal
    );
    result?;
    assert!(ext.tools().iter().any(|t| t.name.starts_with("mcp_")));
    ext.close().await;
    let mut restarted = Extensions::default();
    restarted
        .prepare(profile.path(), workspace.path(), "hola", &events)
        .await?;
    assert!(restarted.tools().iter().any(|t| t.name.starts_with("mcp_")));
    restarted.close().await;
    Ok(())
}

async fn read(socket: &mut TcpStream) -> Result<(String, Value)> {
    let mut raw = Vec::new();
    loop {
        let mut buf = [0; 4096];
        let n = socket.read(&mut buf).await?;
        ensure!(n > 0, "Petición incompleta");
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&raw[..pos]).to_lowercase();
            if headers.starts_with("get ") {
                return Ok((headers, Value::Null));
            }
            if let Ok(value) = serde_json::from_slice(&raw[pos + 4..]) {
                return Ok((headers, value));
            }
        }
    }
}

async fn serve(listener: TcpListener, legacy: bool) -> Result<()> {
    let mut channel = None;
    if legacy {
        let (mut probe, _) = listener.accept().await?;
        read(&mut probe).await?;
        probe.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await?;
        let (mut stream, _) = listener.accept().await?;
        assert!(read(&mut stream).await?.0.starts_with("get "));
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\nevent: endpoint\ndata: /message\r\n\r\n").await?;
        channel = Some(stream);
    }
    for method in [
        "initialize",
        "notifications/initialized",
        "tools/list",
        "tools/call",
    ] {
        let (mut socket, _) = listener.accept().await?;
        let (headers, msg) = read(&mut socket).await?;
        assert_eq!(msg["method"], method);
        if legacy {
            assert!(headers.starts_with("post /message "))
        } else if method != "initialize" {
            assert!(headers.contains("mcp-session-id: demo"))
        }
        if legacy || msg["id"].is_null() {
            socket
                .write_all(
                    b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await?;
            if msg["id"].is_null() {
                continue;
            }
        }
        let result = match method {
            "initialize" => json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}}}),
            "tools/list" => {
                json!({"tools":[{"name":"get.weather","description":"Weather","inputSchema":{"type":"object"}}]})
            }
            _ => {
                assert_eq!(msg["params"]["name"], "get.weather");
                json!({"content":[{"type":"text","text":"soleado"}]})
            }
        };
        let response = json!({"id":msg["id"],"jsonrpc":"2.0","result":result});
        if let Some(stream) = &mut channel {
            stream
                .write_all(format!("event: message\ndata: {response}\n\n").as_bytes())
                .await?;
        } else {
            let (kind, data) = if method == "tools/list" {
                ("text/event-stream", format!("data: {response}\n\n"))
            } else {
                ("application/json", response.to_string())
            };
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nMcp-Session-Id: demo\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",data.len()).as_bytes()).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn live_http_and_legacy_sse() -> Result<()> {
    for legacy in [false, true] {
        let dir = tempfile::tempdir()?;
        let root = tempfile::tempdir()?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/mcp", listener.local_addr()?);
        let worker = tokio::spawn(serve(listener, legacy));
        let mut ext = Extensions::default();
        let budget = ContextBudget::default();
        let (events, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let ui = tokio::spawn(async move {
            while let Some(HarnessEvent::Dialog(dialog)) = rx.recv().await {
                let _ = dialog.send.send(Choice::Accept);
            }
        });
        ext.prepare(dir.path(), root.path(), "", &events).await?;
        let call = Call {
            name: "install_mcp_from_url".into(),
            id: String::new(),
            arguments: json!({"url":url}),
        };
        ext.invoke(dir.path(), &budget, &events, &call).await?;
        let tools = ext.tools();
        let tool = tools
            .iter()
            .find(|t| t.name.starts_with("mcp_"))
            .context("Registro MCP vacío")?;
        let call = Call {
            name: tool.name.clone(),
            id: String::new(),
            arguments: json!({}),
        };
        assert!(ext
            .invoke(dir.path(), &budget, &events, &call)
            .await?
            .contains("soleado"));
        assert_eq!(mcp::load(dir.path())?.len(), 1);
        worker.await??;
        let (panels, mut ui_rx) = tokio::sync::mpsc::unbounded_channel();
        let choices = async {
            for selection in [
                Choice::Toggle(0),
                Choice::Remove(0),
                Choice::Accept,
                Choice::Cancel,
            ] {
                let Some(HarnessEvent::Dialog(dialog)) = ui_rx.recv().await else {
                    panic!("Falta el panel MCP")
                };
                let _ = dialog.send.send(selection);
            }
        };
        let (result, ()) = tokio::join!(ext.manage(dir.path(), &budget, &panels, true), choices);
        result?;
        assert!(!ext.tools().iter().any(|t| t.name.starts_with("mcp_")));
        assert!(mcp::load(dir.path())?.is_empty());
        drop(events);
        ui.await?;
    }
    Ok(())
}

#[tokio::test]
async fn skill_suggestions_require_explicit_install() -> Result<()> {
    let home = tempfile::tempdir()?;
    let root = tempfile::tempdir()?;
    let mut engine = Extensions::default();
    let (events,mut rx) = tokio::sync::mpsc::unbounded_channel();
    let budget = ContextBudget::default();
    engine.prepare(home.path(),root.path(),"React",&events).await?;
    assert!(engine.tools().iter().any(|t|t.name=="suggest_skill"));
    for (id,accept) in [("react-renders",false),("react-efectos",true)] {
        let call = Call {
            id:String::new(),
            name:"suggest_skill".into(),
            arguments:json!({"id":id}),
        };
        let handle = async {
            let Some(HarnessEvent::Dialog(d))=rx.recv().await else { panic!("Falta sugerencia") };
            assert_eq!(d.title,"Skills:suggest");
            assert_eq!(d.detail,id);
            assert!(!home.path().join("skills").join(format!("{id}.md")).exists());
            assert!(d.send.send(if accept { Choice::Accept } else { Choice::Cancel }).is_ok());
        };
        let (reply,()) = tokio::join!(engine.invoke(home.path(),&budget,&events,&call),handle);
        reply?;
        assert_eq!(engine.skills.load_skill(id).is_ok(),accept);
        assert_eq!(engine.loaded.contains_key(id),accept);
        assert!(engine.invoke(home.path(),&budget,&events,&call).await.is_err());
    }
    Ok(())
}
