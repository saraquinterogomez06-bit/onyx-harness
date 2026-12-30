use crate::{
    config::{ApiProvider, Config},
    context::repo_map::RepoMap,
    git::shadow::Shadow,
    llm::{gateway::Gateway, router::{RoutingProfile, SmartRouter, Task}, types::*},
    tools::{fs_tools::*, patcher::apply_patch, verifier::verify_project},
};
use anyhow::Result;
use serde_json::json;
use std::{fs, path::Path};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn repository_languages_and_boundaries() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join(".gitignore"), "ignored.py\n")?;
    fs::write(root.join("ignored.py"), "class Hidden: pass")?;
    fs::write(root.join(".env"), "TOKEN=secret")?;
    fs::write(
        root.join("main.py"),
        "import sys\nclass Demo:\n    def run(self):\n        print(42)\n",
    )?;
    fs::write(
        root.join("main.ts"),
        "import { a } from './a';\nexport function foo(x:number):number {return x;}\nclass C {}",
    )?;
    fs::write(
        root.join("main.rs"),
        "use std::io;\npub struct Sample { v:u8 }\nfn work() {}",
    )?;
    let map = RepoMap::build(root)?;
    for item in [
        "import sys",
        "def run(self)",
        "class Demo",
        "function foo",
        "class C",
        "use std::io",
        "struct Sample",
        "fn work",
    ] {
        assert!(map.text.contains(item), "{item}: {}", map.text);
    }
    assert!(!map.text.contains("Hidden") && !map.text.contains("print(42)"));
    assert!(resolve(root, Path::new(".env")).is_err());
    assert!(resolve(root, Path::new("../main.py")).is_err());
    assert_eq!(
        read_file_lines(root, Path::new("main.py"), 2, 2)?,
        "class Demo:"
    );
    assert!(grep_search(root, "print")?.contains("main.py:4:"));
    Ok(())
}

#[test]
fn checkpoints_preserve_head_index_and_external_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let repo = git2::Repository::init(root)?;
    let path = Path::new("app.py");
    let file = root.join(path);
    fs::write(&file, "value = 0\n")?;
    let mut index = repo.index()?;
    index.add_path(path)?;
    index.write()?;
    let tree = repo.find_tree(index.write_tree()?)?;
    let sig = git2::Signature::now("test", "test@localhost")?;
    let head = repo.commit(Some("HEAD"), &sig, &sig, "base", &tree, &[])?;
    fs::write(&file, "value = 1\n")?;
    index.add_path(path)?;
    index.write()?;
    let staged = fs::read(repo.path().join("index"))?;
    let old = "# existing change\r\ndef f():\r\n    value = 2\r\n    return value\r\n";
    fs::write(&file, old)?;
    let home = tempfile::tempdir()?;
    let mut shadow = Shadow::open(root, home.path())?;
    let patch = |n, m| format!("<<<<<<< SEARCH\nvalue={n}\n=======\nvalue = {m}\n>>>>>>> REPLACE");
    apply_patch(root, &mut shadow, path, &patch(2, 3))?;
    apply_patch(root, &mut shadow, path, &patch(3, 4))?;
    let other = Path::new("lib.rs");
    fs::write(root.join(other), "fn a() {}\n")?;
    apply_patch(
        root,
        &mut shadow,
        other,
        "<<<<<<< SEARCH\nfn a() {}\n=======\nfn b() {}\n>>>>>>> REPLACE",
    )?;
    assert_eq!(fs::read_to_string(&file)?, old.replace("= 2", "= 4"));
    assert!(repo
        .references_glob("refs/harness/checkpoints/*")?
        .next()
        .is_some());
    let mut next = Shadow::open(root, home.path())?;
    apply_patch(root, &mut next, path, &patch(4, 5))?;
    next.undo()?;
    fs::write(&file, "external = True")?;
    assert!(shadow.undo().is_err());
    assert_eq!(fs::read_to_string(root.join(other))?, "fn b() {}\n");
    fs::write(&file, old.replace("= 2", "= 4"))?;
    assert_eq!(Shadow::open(root, home.path())?.undo()?, 2);
    assert_eq!(fs::read_to_string(&file)?, old);
    assert_eq!(fs::read_to_string(root.join(other))?, "fn a() {}\n");
    assert_eq!(repo.head()?.target(), Some(head));
    assert_eq!(fs::read(repo.path().join("index"))?, staged);
    Ok(())
}

#[test]
fn invalid_or_ambiguous_patch_is_atomic() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = tempfile::tempdir()?;
    let root = dir.path();
    let path = Path::new("main.ts");
    let src = "let x = 1;\nx++;\nx++;\n";
    fs::write(root.join(path), src)?;
    let mut s = Shadow::open(root, home.path())?;
    for block in ["<<<<<<< SEARCH\nx++;\n=======\nx--;\n>>>>>>> REPLACE",
        "<<<<<<< SEARCH\nlet x = 1;\n=======\nlet x = (;\n>>>>>>> REPLACE",
        "<<<<<<< SEARCH\nlet x = 1;\n=======\nlet y = 2;\n>>>>>>> REPLACE\n<<<<<<< SEARCH\nmissing\n=======\nnew\n>>>>>>> REPLACE"]{
        assert!(apply_patch(root,&mut s,path,block).is_err());
        assert_eq!(fs::read_to_string(root.join(path))?,src);
    }
    apply_patch(
        root,
        &mut s,
        path,
        "<<<<<<< SEARCH\nlet x=1;\n=======\nlet x=2;\n>>>>>>> REPLACE",
    )?;
    Shadow::open(root, home.path())?.undo()?;
    assert_eq!(fs::read_to_string(root.join(path))?, src);
    Ok(())
}

#[tokio::test]
async fn verifier_runs_cargo() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='verify_local'\nversion='0.1.0'\nedition='2021'\n",
    )?;
    fs::create_dir(root.join("src"))?;
    fs::write(root.join("src/main.rs"), "fn main(){let _:i32=true;}")?;
    let report = verify_project(root).await?;
    assert!(report.contains("E0308"), "{report}");
    Ok(())
}

#[test]
fn routes_and_charges() -> Result<()> {
    let mut cfg = Config::default();
    cfg.add(ApiProvider {
        name: "OpenAI".into(),
        format: "openai".into(),
        api_key: "test".into(),
        base_url: "https://example.org".into(),
    })?;
    cfg.select("OpenAI")?;
    let mut router = SmartRouter::default();
    let (p, m) = SmartRouter::route(&cfg, "Busca los tests")?;
    assert_eq!(m, cfg.explorer_model);
    assert_eq!(
        SmartRouter::route(&cfg, "Lee y modifica el parser")?.1,
        cfg.architect_model
    );
    for (profile, task, expected) in [
        (RoutingProfile::Auto, Task::Read, &cfg.explorer_model),
        (RoutingProfile::Auto, Task::Design, &cfg.architect_model),
        (RoutingProfile::Explorer, Task::Design, &cfg.explorer_model),
        (RoutingProfile::Architect, Task::Read, &cfg.architect_model),
    ] {
        assert_eq!(&SmartRouter::route(&cfg, profile.task(task))?.1, expected);
    }
    router.record(
        &cfg,
        &p,
        &m,
        Usage {
            input: Some(1000000),
            output: Some(1000000),
            ..Default::default()
        },
    );
    let (usd, percent) = router.saving().unwrap();
    assert!((usd - 11.75).abs() < 0.00001 && (percent - 94.).abs() < 0.00001);
    Ok(())
}

#[tokio::test]
async fn three_streaming_protocols() -> Result<()> {
    for (format, path, auth, events) in [
        (
            "openai",
            "/v1/chat/completions",
            "authorization: bearer test",
            vec![
                json!({"choices":[{"delta":{"content":"sí","tool_calls":[{"index":0,"id":"ab","function":{"name":"grep_search","arguments":"{\"qu"}}]}}]}),
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"ery\":\"abc\"}"}}]},"finish_reason":"tool_calls"}]}),
                json!({"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":3}}),
            ],
        ),
        (
            "anthropic",
            "/v1/messages",
            "x-api-key: test",
            vec![
                json!({"type":"message_start","message":{"usage":{"input_tokens":12}}}),
                json!({"type":"content_block_delta","delta":{"text":"sí"}}),
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"ab","name":"grep_search","input":{}}}),
                json!({"type":"content_block_delta","index":1,"delta":{"partial_json":"{\"query\":"}}),
                json!({"type":"content_block_delta","index":1,"delta":{"partial_json":"\"abc\"}"}}),
                json!({"type":"message_delta","usage":{"output_tokens":3}}),
                json!({"type":"message_stop"}),
            ],
        ),
        (
            "gemini",
            "/v1beta/models/model:streamGenerateContent?alt=sse",
            "x-goog-api-key: test",
            vec![
                json!({"candidates":[{"content":{"parts":[{"text":"sí"}]}}]}),
                json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"grep_search","args":{"query":"abc"}},"thoughtSignature":"opaque"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":12,"candidatesTokenCount":3}}),
            ],
        ),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.windows(11).any(|s| s == b"grep_search") {
                let mut buf = [0; 4096];
                let n = socket.read(&mut buf).await.unwrap();
                assert!(n > 0);
                request.extend_from_slice(&buf[..n]);
            }
            let request = String::from_utf8_lossy(&request);
            assert!(request.starts_with(&format!("POST {path} ")));
            assert!(request.to_lowercase().contains(auth));
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
            for v in events {
                for chunk in format!("data: {v}\r\n\r\n").as_bytes().chunks(5) {
                    socket.write_all(chunk).await.unwrap();
                    tokio::task::yield_now().await;
                }
            }
        });
        let p = ApiProvider {
            name: "test".into(),
            base_url: url,
            api_key: "test".into(),
            format: format.into(),
        };
        let tools = [Tool {
            name: "grep_search".into(),
            description: "find".into(),
            schema: json!({"type":"object","properties":{"query":{"type":"string"}}}),
        }];
        let r = Request {
            system: "test",
            input_limit: 24576,
            model: "model",
            tools: &tools,
            prompt: "test",
            history: &[],
        };
        let mut output = String::new();
        let a = Gateway::new()?
            .stream(&p, r, |s| {
                output.push_str(&s);
                std::future::ready(Ok(()))
            })
            .await?;
        server.await?;
        assert_eq!(output, "sí");
        assert_eq!(a.calls[0].arguments["query"], "abc");
        assert_eq!(a.usage.input, Some(12));
        assert_eq!(a.usage.output, Some(3));
    }
    Ok(())
}
