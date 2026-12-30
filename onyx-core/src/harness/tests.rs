use super::{
    context_manager::{compress_logs, ContextBudget, Turn},
    engine::{HarnessEngine, HarnessEvent, State},
};
use crate::{
    config::{ApiProvider, Config},
    git::shadow::Shadow,
    llm::router::SmartRouter,
};
use anyhow::Result;
use serde_json::{json, Value};
use std::{fs, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::mpsc,
    time::timeout,
};

#[test]
fn memory_and_logs() {
    let mut budget = ContextBudget::new(32768);
    for i in 0..5 {
        let mut turn = Turn {
            goal: format!("goal-{i}"),
            answer: "ok".into(),
            ..Default::default()
        };
        turn.reads
            .push(("read".into(), format!("large\n{}end-{i}", "x".repeat(1500))));
        if i == 0 {
            turn.modified.insert("a.rs".into(), "exact patch".into());
        }
        budget.remember(turn);
    }
    let history = budget.history(10000);
    assert!(history.contains("exact patch") && !history.contains("end-1"));
    for i in 2..5 {
        assert!(history.contains(&format!("end-{i}")))
    }
    let logs = (0..100)
        .map(|i| match i {
            30 => "ERROR a".into(),
            40 => "Failed b".into(),
            50 => "warning c".into(),
            _ => format!("line {i}"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let result = compress_logs(&logs);
    assert_eq!(result.lines().count(), 43);
    assert!(
        result.contains("line 14") && result.contains("line 75") && !result.contains("line 74")
    );
    assert_eq!(compress_logs("one\ntwo"), "one\ntwo");
}

fn call(name: &str, args: Value) -> Value {
    json!({"tool_calls":[{"id":"call","index":0,"function":{"name":name,"arguments":args.to_string()}}]})
}

fn patch(old: &str, new: &str) -> Value {
    call(
        "apply_patch",
        json!({"path":"src/main.rs","patch":format!("<<<<<<< SEARCH\n{old}\n=======\n{new}\n>>>>>>> REPLACE")}),
    )
}

async fn serve(listener: TcpListener, responses: Vec<Value>) -> Result<Vec<Value>> {
    let mut requests = vec![];
    for answer in responses {
        let (mut socket, _) = listener.accept().await?;
        let mut raw = vec![];
        let request = loop {
            let mut chunk = [0; 4096];
            let n = socket.read(&mut chunk).await?;
            anyhow::ensure!(n > 0, "Solicitud incompleta");
            raw.extend_from_slice(&chunk[..n]);
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                if let Ok(value) = serde_json::from_slice::<Value>(&raw[pos + 4..]) {
                    break value;
                }
            }
        };
        requests.push(request);
        let reason = if answer.get("tool_calls").is_some() {
            "tool_calls"
        } else {
            "stop"
        };
        let data = json!({"choices":[{"delta":answer,"finish_reason":reason}],"usage":{"prompt_tokens":50,"completion_tokens":12}});
        let reply=format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {data}\n\ndata: [DONE]\n\n");
        socket.write_all(reply.as_bytes()).await?;
    }
    Ok(requests)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Case {
    Explain,
    Heal,
    Repeat,
    Limit,
}

async fn scenario(case: Case) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("src"))?;
    let file = root.join("src/main.rs");
    let original = "fn main() {}\n// marker\n";
    fs::write(&file, original)?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='phase_three'\nversion='0.1.0'\nedition='2021'\n",
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mut cfg = Config::default();
    cfg.add(ApiProvider {
        name: "OpenAI".into(),
        format: "openai".into(),
        base_url: format!("http://{}", listener.local_addr()?),
        api_key: "test".into(),
    })?;
    cfg.select("OpenAI")?;
    let mut responses = vec![
        call(
            "read_file_lines",
            json!({"path":"src/main.rs","start":1,"end":2}),
        ),
    ];

    let invalid = "fn main() { let _: i32 = true; }";
    let valid = "fn main() { let _: i32 = 1; }";
    if case != Case::Explain {
        responses.push(patch("fn main() {}", invalid));
    }
    match case {
        Case::Explain => responses.push(json!({"content":"Sin cambios"})),
        Case::Heal => responses.push(patch(invalid, valid)),
        Case::Repeat => responses.push(patch("// marker", "// other")),
        Case::Limit => {
            let mut old = invalid.to_string();
            for i in 1..=3 {
                let new = format!("fn main() {{ missing_{i}(); }}");
                responses.push(patch(&old, &new));
                old = new;
            }
        }
    }
    let server = tokio::spawn(serve(listener, responses));
    let (events, mut rx) = mpsc::unbounded_channel();
    let mut memory = ContextBudget::default();
    memory.remember(Turn {
        goal: "prior memory".into(),
        ..Default::default()
    });
    let mut router = SmartRouter::default();
    let mut states = Vec::new();
    let mut ready = false;
    let mut intervention = String::new();
    let mut extensions = crate::ext::Extensions::default();
    let mut harness = HarnessEngine::new(
        root,
        home.path(),
        &cfg,
        &mut router,
        &mut memory,
        events,
        &mut extensions,
    )?;
    let handle = async {
        while let Some(event) = rx.recv().await {
            match event {
                HarnessEvent::Progress(state) => states.push(state),
                HarnessEvent::Dialog(_) => panic!("Turno directo bloqueado"),
                HarnessEvent::Intervention(detail) => intervention = detail,
                HarnessEvent::Ready(_) => ready = true,
                _ => {}
            }
        }
    };
    let run = async move { harness.run_turn("private goal").await };
    let (result, ()) = tokio::join!(run, handle);
    result?;
    assert_eq!(ready, matches!(case, Case::Explain | Case::Heal), "{case:?} {intervention}");
    let requests = server.await??;
    assert_eq!(requests[0]["model"], cfg.architect_model);
    let tools = requests[0]["tools"].as_array().unwrap();
    for name in ["repo_map", "read_file_lines", "list_files", "grep_search", "apply_patch",
        "write_file", "set_working_dir", "run_command", "verify_project", "load_skill", "install_mcp_from_url", "create_or_import_skill"] {
        assert!(tools.iter().any(|tool| tool["function"]["name"] == name), "{name}");
    }
    assert!(requests[1].to_string().contains("// marker"));
    for req in &requests[2..] {
        let user = req["messages"][1]["content"].as_str().unwrap();
        let data: Value = serde_json::from_str(user)?;
        assert_eq!(data.as_object().unwrap().len(), 2);
        assert!(data["error"].as_str().unwrap().contains("error"));
        assert!(!user.contains("private goal") && !user.contains("prior memory"));
    }
    match case {
        Case::Heal => {
            assert!(fs::read_to_string(&file)?.contains(valid));
            assert_eq!(Shadow::open(root, home.path())?.undo()?, 1);
        }
        Case::Repeat => {
            assert!(states.contains(&State::CircuitBreaker), "{intervention}");
            assert!(memory.history(1000).is_empty());
        }
        Case::Limit => {
            assert_eq!(
                states
                    .iter()
                    .filter(|s| matches!(s, State::SelfHealing(_)))
                    .count(),
                3
            );
            assert!(intervention.contains("tres correcciones"), "{intervention}");
        }
        Case::Explain => assert!(!states.contains(&State::ApplyingPatches)),
    }
    assert_eq!(fs::read_to_string(&file)?, original);
    Ok(())
}

#[tokio::test]
async fn turn_with_real_verifier() -> Result<()> {
    for case in [Case::Explain, Case::Heal, Case::Repeat, Case::Limit] {
        timeout(Duration::from_secs(40), scenario(case)).await??;
    }
    Ok(())
}



#[tokio::test]
async fn swarm_preserves_worktree_and_rejects_regressions() -> Result<()> {
    use crate::{legal::{Legal, PHRASE}, pro::runtime::{fixture, Bundle, License}};
    let dir = tempfile::tempdir()?;
    let home = tempfile::tempdir()?;
    let root = dir.path();
    let repo = git2::Repository::init(root)?;
    fs::create_dir(root.join("src"))?;
    let file = root.join("src/main.rs");
    let original = "fn double(n:i32)->i32 {n*2}";
    fs::write(&file, format!("{original}\nfn main() {{}}\n"))?;
    fs::write(root.join("Cargo.toml"),
        "[package]\nname='sample_swarm'\nversion='0.1.0'\nedition='2021'\n")?;
    let mut index = repo.index()?;
    index.add_path(std::path::Path::new("src/main.rs"))?;
    index.add_path(std::path::Path::new("Cargo.toml"))?;
    index.write()?;
    let tree = repo.find_tree(index.write_tree()?)?;
    let sig = git2::Signature::now("test", "test@example.org")?;
    let head = repo.commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])?;
    let dirty = format!("{original}\nfn main() {{}}\n// user edit\n");
    fs::write(&file, &dirty)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mut cfg = Config::default();
    cfg.add(ApiProvider {
        name: "OpenAI".into(),
        format: "openai".into(),
        base_url: format!("http://{}", listener.local_addr()?),
        api_key: "test".into(),
    })?;
    cfg.select("OpenAI")?;
    let path = home.path().join("pro.bundle");
    fs::write(&path, fixture()?)?;
    cfg.pro_sha256 = Some(Bundle::open(&path)?.hash);
    cfg.pro_bundle = Some(path);
    let mut legal = Legal::default();
    legal.accept(home.path(), None)?;
    legal.accept(home.path(), Some(PHRASE))?;
    let license = License::load(&cfg, &legal)?.unwrap();
    let good = "fn double(n:i32)->i32 {n+n}";
    let server = tokio::spawn(serve(listener, vec![
        json!({"content":"{\"summary\":\"double in src/main.rs\"}"}),
        patch(original, "fn double(n:i32)->i32 {n*3}"),
        patch(original, good),
        json!({"content":"double(3) == 6"}),
    ]));
    let mut budget = ContextBudget::default();
    let mut router = SmartRouter::default();
    let mut extensions = crate::ext::Extensions::default();
    let (events, mut rx) = mpsc::unbounded_channel();
    let mut harness = HarnessEngine::new(root, home.path(), &cfg, &mut router,
        &mut budget, events, &mut extensions)?;
    assert!(harness.run_turn("/swarm refactor").await.is_err());
    harness.pro = Some(&license);
    let run = async move { harness.run_turn("/swarm refactor").await };
    let listen = async {
        let mut summary = String::new();
        while let Some(event) = rx.recv().await {
            match event {
                HarnessEvent::Dialog(dialog) => {
                    assert!(dialog.detail.contains("double(3) == 6"));
                    let _ = dialog.send.send(crate::ext::Choice::Accept);
                }
                HarnessEvent::Intervention(detail) => panic!("{detail}"),
                HarnessEvent::Text(text) => summary.push_str(&text),
                _ => {}
            }
        }
        summary
    };
    let (result, summary) = tokio::join!(run, listen);
    result?;
    assert!(summary.contains("1/2"), "{summary}");
    let requests = server.await??;
    assert_ne!(requests[1]["messages"][1], requests[2]["messages"][1]);
    assert!(!format!("{requests:?}").contains("buyer@example.org"));
    assert_eq!(repo.worktrees()?.len(), 0);
    assert_eq!(repo.head()?.target(), Some(head));
    assert_eq!(repo.index()?.write_tree()?, tree.id());
    assert_eq!(fs::read_to_string(&file)?, dirty.replace(original, good));
    assert_eq!(Shadow::open(root, home.path())?.undo()?, 1);
    assert_eq!(fs::read_to_string(&file)?, dirty);
    Ok(())
}

#[tokio::test]
async fn workspace_tools_static_turn() -> Result<()> {
    let dir = tempfile::tempdir_in(std::env::current_dir()?)?;
    let home = tempfile::tempdir_in(std::env::current_dir()?)?;
    let root = dir.path();
    fs::write(root.join("ejemplo.ts"), "export const OLD_PROJECT = true;")?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mut cfg = Config::default();
    cfg.add(ApiProvider {
        name: "OpenAI".into(),
        format: "openai".into(),
        base_url: format!("http://{}", listener.local_addr()?),
        api_key: "test".into(),
    })?;
    cfg.select("OpenAI")?;
    let responses = vec![
        call("set_working_dir", json!({"path":"sitio"})),
        call("write_file", json!({"path":"public/index.html","content":"<!doctype html><html><body><p>Hola</p></body></html>"})),
        call("write_file", json!({"path":"public/css/site.css","content":"body { color: ivory; }"})),
        call("write_file", json!({"path":"README.md","content":"# Demo"})),
        call("write_file", json!({"path":"data/site.json","content":"{\"title\":\"Onyx\"}"})),
        call("repo_map", json!({})),
        call("verify_project", json!({})),
        json!({"content":"Sitio listo"}),
    ];
    let server = tokio::spawn(serve(listener, responses));
    let (events, mut rx) = mpsc::unbounded_channel();
    let mut memory = ContextBudget::default();
    let mut router = SmartRouter::default();
    let mut ready = false;
    let mut intervention = String::new();
    let mut extensions = crate::ext::Extensions::default();
    let mut harness = HarnessEngine::new(
        root,
        home.path(),
        &cfg,
        &mut router,
        &mut memory,
        events,
        &mut extensions,
    )?;
    harness.run_turn("Crea una página aparte").await?;
    let active_root = harness.workspace().to_owned();
    drop(harness);
    let mut checkpoint = None;
    while let Ok(event) = rx.try_recv() {
        match event {
            HarnessEvent::Ready(_) => ready = true,
            HarnessEvent::Checkpoint(value) => checkpoint = Some(value),
            HarnessEvent::Intervention(detail) => intervention = detail,
            HarnessEvent::Dialog(_) => panic!("Se solicitó aprobación para trabajar en el proyecto"),
            _ => {}
        }
    }
    assert!(ready, "{intervention}");
    let new_root = root.join("sitio").canonicalize()?;
    assert_eq!(active_root, new_root);
    let requests = server.await??;
    assert_eq!(requests.len(), 8);
    let last = requests.last().unwrap().to_string();
    assert!(last.contains("index.html") && last.contains("site.css") && !last.contains("ejemplo.ts"));
    assert!(last.contains("OK"));
    assert!(crate::tools::verifier::verify_project(&new_root).await?.contains("OK"));
    let shadow = Shadow::open(&new_root, home.path())?;
    let id = checkpoint.unwrap();
    assert_eq!(shadow.changes(&id)?.len(), 4);
    assert_eq!(shadow.undo()?, 4);
    assert!(!new_root.join("public/index.html").exists());
    assert!(root.join("ejemplo.ts").is_file());
    Ok(())
}

#[test]
fn workspace_tools_validation() -> Result<()> {
    use crate::tools::{static_files::validate, workspace::expand};
    use std::path::Path;
    let project = tempfile::tempdir_in(std::env::current_dir()?)?;
    let root = project.path();
    for (name, good, bad) in [
        ("INDEX.HTML", "<!doctype html><h1>Hola</h1><br><img src='x'>", "<main><p>mal</section>"),
        ("test.css", "main { content: '}' }", "main { color:red;"),
        ("README.md", "# Hola", "  "),
        ("data.json", "{\"ok\":true}", "{no}"),
    ] {
        let path = Path::new(name);
        assert!(validate(path, good).is_ok(), "{name}");
        assert!(validate(path, bad).is_err(), "{name}");
        assert!(!crate::pro::guard::needs_test(root, path, good)?);
    }
    let abs = root.join("sitio").join("index.html");
    assert_eq!(expand(root, "sitio/index.html")?, expand(root, abs.to_str().unwrap())?);
    let downloads = expand(root, "~/Downloads/onyx-prueba/index.html")?;
    assert!(downloads.ends_with("Downloads/onyx-prueba/index.html"));
    for denied in ["../secret", "a/.git/config", ".env", "dir/.ssh/id_rsa"] {
        assert!(expand(root, denied).is_err(), "{denied}");
    }
    Ok(())
}

#[tokio::test]
async fn workspace_tools_command_denied() -> Result<()> {
    let folder = tempfile::tempdir_in(std::env::current_dir()?)?;
    let (events, mut rx) = mpsc::unbounded_channel();
    let pending = crate::tools::workspace::run_command(folder.path(), "echo nope > unexpected.txt", ".", &events);
    let reject = async {
        let Some(HarnessEvent::Dialog(dialog)) = rx.recv().await else { panic!("Falta la confirmación") };
        assert!(dialog.detail.contains("unexpected.txt"));
        let _ = dialog.send.send(crate::ext::Choice::Cancel);
    };
    let (result, ()) = tokio::join!(pending, reject);
    assert!(result.is_err() && !folder.path().join("unexpected.txt").exists());
    Ok(())
}

#[tokio::test]
async fn auto_verify_turn_and_undo() -> Result<()> {
    for case in ["off","initial","fix","limit","cancel","deny"] {
        let temp = tempfile::tempdir()?;
        let home = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir(root.join("src"))?;
        let file = root.join("src/main.rs");
        let initial = "fn main() {}\n// marker\n";
        fs::write(&file,initial)?;
        fs::write(root.join("Cargo.toml"),"[package]\nname='verify_local'\nversion='0.1.0'\nedition='2021'\n")?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let mut cfg = Config::default();
        cfg.ask_approval = true;
        cfg.add(ApiProvider{name:"OpenAI".into(),format:"openai".into(),
            base_url:format!("http://{}",listener.local_addr()?),api_key:"test".into()})?;
        cfg.select("OpenAI")?;
        let good = "fn main() { let _ = 1; }";
        let bad = "fn main() { bad(); }";
        let mut replies = vec![
            call("read_file_lines",json!({"path":"src/main.rs","start":1,"end":2})),
            patch("fn main() {}",if matches!(case,"initial"|"off"){good}else{bad}),
        ];
        if case=="fix" { replies.push(patch(bad,good)); }
        if case=="limit" {
            replies.push(patch(bad,"fn main() { bad2(); }"));
            replies.push(patch("fn main() { bad2(); }","fn main() { bad3(); }"));
        }
        let count = replies.len();
        let server = tokio::spawn(serve(listener,replies));
        let (events,mut rx) = mpsc::unbounded_channel();
        let mut memory = ContextBudget::default();
        let mut router = SmartRouter::default();
        let mut extensions = crate::ext::Extensions::default();
        let mut harness = HarnessEngine::new(root,home.path(),&cfg,&mut router,&mut memory,events,&mut extensions)?;
        assert!(!harness.auto_verify);
        harness.auto_verify = case!="off";
        let stop = harness.stop_verify.clone();
        let mut transcript = String::new();
        let mut checkpoint = None;
        let mut ready = false;
        let mut runs = 0;
        let handle = async {
            while let Some(event) = rx.recv().await {
                match event {
                    HarnessEvent::Dialog(dialog) => {
                        let choice=if case=="deny" && dialog.detail.contains("cargo check") {
                            crate::ext::Choice::Cancel
                        } else {crate::ext::Choice::Accept};
                        let _ = dialog.send.send(choice);
                    },
                    HarnessEvent::Text(t) => {
                        if t.contains("Auto-Verify") && t.contains("cargo check") && t.contains("/3 · ") {
                            runs+=1;
                            if case=="cancel" {stop.store(true,std::sync::atomic::Ordering::Relaxed);}
                        }
                        transcript.push_str(&t);
                    }
                    HarnessEvent::Checkpoint(id)=>checkpoint=Some(id),
                    HarnessEvent::Ready(_)=>ready=true,
                    HarnessEvent::Intervention(detail)=>panic!("{case}: {detail}"),
                    _=>{}
                }
            }
        };
        let run = async move { harness.run_turn("local test").await };
        let (outcome,()) = tokio::join!(run,handle);
        outcome?;
        assert!(ready,"{case}: {transcript}");
        assert_eq!(server.await??.len(),count);
        let expected = match case { "off"=>0,"fix"=>2,"limit"=>3,_=>1 };
        assert_eq!(runs,expected,"{case}: {transcript}");
        if matches!(case,"cancel"|"deny"|"limit") { assert!(transcript.contains("detenido"),"{case}: {transcript}"); }
        if case=="cancel" {assert!(transcript.contains("cancelado"));}
        if matches!(case,"fix"|"initial") {assert!(transcript.contains("OK") && fs::read_to_string(&file)?.contains(good));}
        let id = checkpoint.expect("one checkpoint");
        assert_eq!(Shadow::open(root,home.path())?.undo_expected(Some(&id))?.len(),1);
        assert_eq!(fs::read_to_string(file)?,initial);
    }
    Ok(())
}
