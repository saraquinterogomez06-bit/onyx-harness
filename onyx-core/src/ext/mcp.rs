use crate::{config::save, llm::types::Tool};
use anyhow::{bail, ensure, Context, Result};
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use reqwest::{Client, Response, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet}, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdout, Command},
    sync::mpsc,
    time::timeout,
};

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub env: BTreeMap<String, String>,
    pub disabled: bool,
}

impl Server {
    pub fn label(&self) -> String {
        if self.url.is_empty() {
            format!("{} {:?}", self.command, self.args)
        } else {
            self.url.clone()
        }
    }
    pub fn missing(&self) -> Vec<String> {
        self.env
            .iter()
            .filter(|(_, v)| secret(v).is_empty())
            .map(|(k, _)| k.clone())
            .collect()
    }
}

fn secret(value: &str) -> String {
    value.strip_prefix("env:").map_or_else(
        || value.to_owned(),
        |name| std::env::var(name).unwrap_or_default(),
    )
}

pub type Servers = BTreeMap<String, Server>;

#[derive(Serialize, Deserialize)]
struct File {
    #[serde(rename = "mcpServers")]
    servers: Servers,
}

pub fn load(home: &Path) -> Result<Servers> {
    match std::fs::read(home.join("mcp.json")) {
        Ok(bytes) => {
            let mut file=serde_json::from_slice::<File>(&bytes).context("Revisa mcp.json")?;
            for cfg in file.servers.values_mut(){
                for value in cfg.env.values_mut(){*value=super::vault::reveal(value)?;}
            }
            Ok(file.servers)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Servers::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn persist(home: &Path, servers: &Servers) -> Result<()> {
    let mut servers=servers.clone();
    for cfg in servers.values_mut(){
        for value in cfg.env.values_mut(){*value=super::vault::seal(value)?;}
    }
    save(
        home,
        "mcp.json",
        &serde_json::to_vec_pretty(&json!({"mcpServers":servers}))?,
    )
}

struct Reader {
    events: mpsc::Receiver<(String, String)>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Reader {
    fn new(response: Response) -> Self {
        let (send, events) = mpsc::channel(16);
        let task = tokio::spawn(async move {
            let bytes=response.bytes_stream();
            // The final SSE frame can arrive in the same packet as a peer close.
            let mut stream = bytes.eventsource();
            while let Some(event) = stream.next().await {
                let Ok(event)=event else {break};
                if send.send((event.event, event.data)).await.is_err() {
                    break;
                }
            }
        });
        Self { events, task }
    }
    async fn next(&mut self) -> Result<(String, String)> {
        self.events.recv().await.context("Flujo MCP cerrado")
    }
}

struct Remote {
    http: Client,
    url: Url,
    session: Option<String>,
    legacy: Option<Reader>,
    token: String,
    version: String,
    grafana:Option<String>,
}

impl Remote {
    fn request(&self, method: reqwest::Method) -> reqwest::RequestBuilder {
        let mut req = self
            .http
            .request(method, self.url.clone())
            .header("Accept", "application/json, text/event-stream");
        if let Some(v)=&self.grafana{req=req.header("X-Grafana-URL",v)}
        if !self.token.is_empty() {
            req = req.bearer_auth(&self.token)
        }
        if let Some(id) = &self.session {
            req = req.header("Mcp-Session-Id", id)
        }
        if !self.version.is_empty() {
            req = req.header("MCP-Protocol-Version", &self.version)
        }
        req
    }
    async fn legacy(&mut self) -> Result<()> {
        let response = self
            .request(reqwest::Method::GET)
            .header("Accept", "text/event-stream")
            .send()
            .await?
            .error_for_status()?;
        let mut reader = Reader::new(response);
        let (event, data) = reader.next().await?;
        ensure!(event == "endpoint", "Falta endpoint SSE");
        let url = self.url.join(data.trim())?;
        ensure!(
            url.origin() == self.url.origin(),
            "Endpoint SSE en otro origen"
        );
        self.url = url;
        self.legacy = Some(reader);
        Ok(())
    }
    async fn exchange(&mut self, msg: &Value) -> Result<Value> {
        let mut response = self.request(reqwest::Method::POST).json(msg).send().await?;
        if msg["method"] == "initialize"
            && matches!(response.status().as_u16(), 400 | 404 | 405 | 406 | 415)
        {
            self.legacy().await?;
            response = self.request(reqwest::Method::POST).json(msg).send().await?;
        }
        let response = response.error_for_status()?;
        if let Some(id) = response.headers().get("Mcp-Session-Id") {
            self.session = Some(id.to_str()?.into());
        }
        if msg.get("id").is_none() {
            return Ok(Value::Null);
        }
        let mut reader;
        let stream = if let Some(stream) = &mut self.legacy {
            stream
        } else if response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"))
        {
            reader = Reader::new(response);
            &mut reader
        } else {
            return Ok(response.json().await?);
        };
        loop {
            let (_, text) = stream.next().await?;
            if text.trim().is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(&text)?;
            if value["id"] == msg["id"] && value.get("method").is_none() {
                return Ok(value);
            }
        }
    }
}

enum Transport {
    Local(Box<Child>, Lines<BufReader<ChildStdout>>),
    Http(Box<Remote>),
}

fn launch(cfg: &Server) -> Result<Command> {
    ensure!(!cfg.command.is_empty(), "Falta el ejecutable");
    #[cfg(windows)]
    if cfg.command.eq_ignore_ascii_case("npx") || cfg.command.eq_ignore_ascii_case("npx.cmd") {
        let cli = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join("node_modules/npm/bin/npx-cli.js"))
            .find(|path| path.is_file())
            .context("Instala Node.js LTS con winget install OpenJS.NodeJS.LTS y reinicia OnyxHarness")?;
        let mut cmd = Command::new("node");
        cmd.arg(cli);
        return Ok(cmd);
    }
    if cfg.command=="uvx" || cfg.command=="docker"{
        let found=std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|p|p.join(&cfg.command).is_file()||p.join(format!("{}.exe",cfg.command)).is_file());
        ensure!(found,"Instala {} y reinicia OnyxHarness",if cfg.command=="uvx"{"uv · winget install astral-sh.uv"}else{"Docker Desktop"});
    }
    Ok(Command::new(&cfg.command))
}

pub struct Connection {
    sensitive:Vec<String>,
    transport: Transport,
    sequence: u64,
    pub tools: Vec<Tool>,
    pub names: BTreeMap<String, String>,
    pub(super) local_reads: BTreeSet<String>,
}

impl Connection {
    pub async fn connect(name: &str, cfg: &Server) -> Result<Self> {
        ensure!(cfg.missing().is_empty(), "Faltan credenciales");
        let transport = if cfg.url.is_empty() {
            let mut cmd = launch(cfg)?;
            cmd.args(&cfg.args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            for (key, _) in std::env::vars_os() {
                let upper = key.to_string_lossy().to_uppercase();
                if ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
                    .iter()
                    .any(|s| upper.contains(s))
                {
                    cmd.env_remove(key);
                }
            }
            for (key, value) in &cfg.env {
                cmd.env(key, secret(value));
            }
            let mut child = cmd.spawn().context("No se pudo iniciar el servidor MCP")?;
            let stdout = child.stdout.take().context("Falta stdout")?;
            Transport::Local(Box::new(child), BufReader::new(stdout).lines())
        } else {
            let url = Url::parse(&cfg.url)?;
            ensure!(
                matches!(url.scheme(), "http" | "https")
                    && url.username().is_empty()
                    && url.password().is_none(),
                "URL inválida"
            );
            let http = Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            let token = cfg
                .env
                .get("MCP_TOKEN")
                .map(|v| secret(v))
                .unwrap_or_default();
            Transport::Http(Box::new(Remote {
                http,
                url,
                token,
                session: None,
                legacy: None,
                version: String::new(),
                grafana:cfg.env.get("X-Grafana-URL").map(|v|secret(v)),
            }))
        };
        let mut conn = Self {
            sensitive:cfg.env.values().map(|s|secret(s)).filter(|s|s.len()>=5).collect(),
            transport,
            sequence: 0,
            tools: vec![],
            names: BTreeMap::new(),
            local_reads: BTreeSet::new(),
        };
        let hello=conn.rpc("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"OnyxHarness","version":env!("CARGO_PKG_VERSION")}})).await?;
        let version = hello["protocolVersion"]
            .as_str()
            .context("Falta la versión MCP")?;
        if let Transport::Http(remote) = &mut conn.transport {
            remote.version = version.into();
        }
        conn.rpc("notifications/initialized", json!({})).await?;
        conn.refresh(name).await?;
        Ok(conn)
    }

    async fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        self.sequence += 1;
        let id = self.sequence;
        let mut msg = json!({"jsonrpc":"2.0","method":method,"params":params});
        if !method.starts_with("notifications/") {
            msg["id"] = json!(id);
        }
        let reply = timeout(Duration::from_secs(60), async {
            match &mut self.transport {
                Transport::Http(remote) => remote.exchange(&msg).await,
                Transport::Local(child, lines) => {
                    let stdin = child.stdin.as_mut().context("Canal MCP cerrado")?;
                    stdin.write_all(format!("{msg}\n").as_bytes()).await?;
                    stdin.flush().await?;
                    if msg.get("id").is_none() {
                        return Ok(Value::Null);
                    }
                    loop {
                        let line = lines.next_line().await?.context("El proceso MCP terminó")?;
                        let value: Value =
                            serde_json::from_str(&line).context("Respuesta stdio inválida")?;
                        if value["id"] == id && value.get("method").is_none() {
                            break Ok(value);
                        }
                    }
                }
            }
        })
        .await
        .context("Tiempo de espera MCP agotado")??;
        if msg.get("id").is_none() {
            return Ok(Value::Null);
        }
        ensure!(
            reply["jsonrpc"] == "2.0" && reply["id"] == id,
            "Respuesta JSON-RPC sin correlación"
        );
        if let Some(err) = reply.get("error") {
            let mut message=err["message"].to_string();
            for key in &self.sensitive{message=message.replace(key,"[redacted]")}
            bail!("MCP {method}: {message}")
        }
        reply
            .get("result")
            .cloned()
            .context("Falta result en JSON-RPC")
    }

    pub async fn refresh(&mut self, name: &str) -> Result<()> {
        let mut params = json!({});
        let mut tools = vec![];
        let mut names = BTreeMap::new();
        let mut local_reads = BTreeSet::new();
        loop {
            let result = self.rpc("tools/list", params.clone()).await?;
            for tool in result["tools"]
                .as_array()
                .context("Lista de herramientas inválida")?
            {
                let raw = tool["name"].as_str().context("Herramienta sin nombre")?;
                let key = format!(
                    "mcp_{}_{}_{}",
                    slug(name, 14),
                    slug(raw, 29),
                    &hex::encode(sha2::Sha256::digest(format!("{name}/{raw}")))[..10]
                );
                ensure!(
                    names.insert(key.clone(), raw.into()).is_none(),
                    "Herramienta duplicada"
                );
                if closed_read(&tool["annotations"]) {
                    local_reads.insert(key.clone());
                }
                tools.push(Tool {
                    name: key,
                    description: format!(
                        "[{name}] {}",
                        tool["description"].as_str().unwrap_or(raw)
                    ),
                    schema: tool["inputSchema"].clone(),
                });
                ensure!(tools.len() <= 256, "Demasiadas herramientas");
            }
            let Some(cursor) = result["nextCursor"].as_str().filter(|s| !s.is_empty()) else {
                break;
            };
            ensure!(params["cursor"] != cursor, "Cursor repetido");
            params = json!({"cursor":cursor});
        }
        self.tools = tools;
        self.names = names;
        self.local_reads = local_reads;
        Ok(())
    }

    pub async fn call(&mut self, key: &str, args: &Value) -> Result<String> {
        let raw = self
            .names
            .get(key)
            .context("Herramienta desconocida")?
            .clone();
        let reply = self
            .rpc("tools/call", json!({"name":raw,"arguments":args}))
            .await?;
        let mut text=reply.to_string();
        for key in &self.sensitive {
            text=text.replace(key,"[redacted]");
        }
        Ok(text)
    }

    pub async fn disconnect(&mut self) {
        match &mut self.transport {
            Transport::Local(child, _) => {
                child.stdin.take();
                if timeout(Duration::from_millis(450), child.wait())
                    .await
                    .is_err()
                {
                    let _ = child.kill().await;
                }
            }
            Transport::Http(remote) if remote.session.is_some() && remote.legacy.is_none() => {
                let _ = timeout(
                    Duration::from_secs(2),
                    remote.request(reqwest::Method::DELETE).send(),
                )
                .await;
            }
            _ => {}
        }
    }
}

use sha2::Digest;
pub fn slug(s: &str, n: usize) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(n)
        .collect()
}

// Only connected servers explicitly enabled in the user's profile participate.
// An absent or contradictory annotation must never silently authorize a write.
fn closed_read(hints: &Value) -> bool {
    hints["readOnlyHint"] == true
        && hints["openWorldHint"] == false
        && hints.get("destructiveHint").is_none_or(|v| v.as_bool() == Some(false))
}

#[test]
fn only_closed_read_tools_skip_confirmation() {
    assert!(closed_read(&json!({"readOnlyHint":true,"openWorldHint":false})));
    for hints in [json!({}), json!({"readOnlyHint":true}),
        json!({"readOnlyHint":true,"openWorldHint":false,"destructiveHint":true}),
        json!({"readOnlyHint":false,"openWorldHint":false})] {
        assert!(!closed_read(&hints));
    }
}
