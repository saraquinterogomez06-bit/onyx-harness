use crate::{
    config::{ApiProvider, Config},
    ext::vault,
    free_providers::lookup,
    llm::{gateway::Gateway, types::*},
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, RwLock},
    time::{Duration, Instant},
};
pub const FREE: &str = "Free Pool";
#[derive(Clone, Serialize, Deserialize)]
pub struct Key {
    pub id: String,
    pub provider_id: String,
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub(crate) secret: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub provider_id: String,
    pub key_id: String,
    pub model_id: String,
    pub priority: usize,
    pub enabled: bool,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Strategy {
    Cascade,
    RoundRobin,
    SmartContextAndTools,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct ProviderPool {
    pub name: String,
    pub strategy: Strategy,
    pub members: Vec<Member>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Pools {
    pub keys: Vec<Key>,
    pub pools: Vec<ProviderPool>,
}
impl Default for Pools {
    fn default() -> Self {
        Self {
            keys: vec![],
            pools: vec![ProviderPool {
                name: FREE.into(),
                strategy: Strategy::Cascade,
                members: vec![],
            }],
        }
    }
}
fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
impl Pools {
    pub fn add_key(
        &mut self,
        provider_id: String,
        label: String,
        api_key: String,
        pro: bool,
    ) -> Result<()> {
        let number = self
            .keys
            .iter()
            .filter(|k| k.provider_id == provider_id)
            .count()
            + 1;
        ensure!(
            pro || number == 1,
            "OnyxHarness Pro desbloquea varias claves por proveedor"
        );
        let secret = api_key.trim();
        ensure!(
            !label.contains(secret.split_once(':').map_or(secret, |(_, k)| k)),
            "Usa una etiqueta distinta de la clave"
        );
        lookup(&provider_id)?.client(secret)?;
        ensure!(
            label.len() <= 100 && !label.contains(secret),
            "Revisa la etiqueta"
        );
        let label = if label.trim().is_empty() {
            format!("Key #{number}")
        } else {
            label.trim().into()
        };
        self.keys.push(Key {
            id: id(),
            provider_id,
            label,
            secret: vault::seal(secret)?,
        });
        Ok(())
    }
    pub fn remove(&mut self, key_id: &str) {
        self.keys.retain(|k| k.id != key_id);
        for pool in &mut self.pools {
            pool.members.retain(|m| m.key_id != key_id);
        }
    }
    pub fn validate(&self, pro: bool) -> Result<()> {
        ensure!(
            self.pools.first().is_some_and(|p| p.name == FREE),
            "Falta Free Pool"
        );
        ensure!(
            pro || self.pools.len() == 1,
            "OnyxHarness Pro desbloquea más pools"
        );
        let mut providers = HashSet::new();
        for k in &self.keys {
            ensure!(
                providers.insert(&k.provider_id) || pro,
                "Varias claves requieren OnyxHarness Pro"
            );
        }
        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        for p in &self.pools {
            ensure!(
                !p.name.trim().is_empty()
                    && p.name.len() <= 80
                    && names.insert(p.name.to_lowercase()),
                "Nombre de pool inválido o repetido"
            );
            ensure!(
                pro || p.members.len() <= 3,
                "OnyxHarness Pro desbloquea más de tres miembros"
            );
            let mut unique = HashSet::new();
            for m in &p.members {
                ensure!(
                    !m.id.is_empty()
                        && ids.insert(&m.id)
                        && unique.insert((&m.provider_id, &m.key_id, &m.model_id))
                        && !m.model_id.trim().is_empty(),
                    "Miembro inválido o repetido"
                );
                if !m.key_id.is_empty() {
                    ensure!(
                        self.keys
                            .iter()
                            .any(|k| k.id == m.key_id && k.provider_id == m.provider_id),
                        "Clave desconocida"
                    );
                    lookup(&m.provider_id)?.model(&m.model_id)?;
                }
            }
        }
        Ok(())
    }
}
impl Member {
    pub fn source(&self, cfg: &Config) -> Result<ApiProvider> {
        if self.key_id.is_empty() {
            let p = cfg.provider(&self.provider_id)?;
            ensure!(
                crate::oauth_login::managed(p) || p.format == "ollama",
                "Cuenta no compatible"
            );
            return Ok(p.clone());
        }
        let k = cfg
            .catalog
            .keys
            .iter()
            .find(|k| k.id == self.key_id && k.provider_id == self.provider_id)
            .context("Falta la clave")?;
        let p = lookup(&k.provider_id)?;
        p.model(&self.model_id)?;
        ensure!(k.secret.starts_with("dpapi:"), "Falta una clave protegida");
        p.client(&vault::reveal(&k.secret)?)
    }
    fn accepts(&self, tools: bool, tokens: usize) -> bool {
        if self.key_id.is_empty() {
            return true;
        }
        lookup(&self.provider_id)
            .and_then(|p| p.model(&self.model_id))
            .is_ok_and(|m| (!tools || m.supports_tools) && tokens <= m.context_window)
    }
}
#[derive(Default, Clone, Serialize)]
#[serde(tag = "state")]
pub enum MemberHealth {
    #[default]
    Ready,
    Cooldown {
        until_epoch_ms: i64,
        reason: String,
    },
    InvalidKey {
        reason: String,
    },
}
#[derive(Default, Clone, Serialize)]
pub struct Stats {
    pub requests: u64,
    pub cooldowns: u64,
    pub lat_ms: u128,
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub pool: String,
    pub current: String,
    pub health: HashMap<String, MemberHealth>,
    pub stats: Option<HashMap<String, Stats>>,
}
#[derive(Default)]
pub struct Runtime {
    health: RwLock<HashMap<String, MemberHealth>>,
    counters: Mutex<HashMap<String, Stats>>,
    cursor: Mutex<HashMap<String, usize>>,
    current: Mutex<(String, String)>,
    pub notify: std::sync::OnceLock<Box<dyn Fn(Snapshot) + Send + Sync>>,
}
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
impl Runtime {
    pub fn snapshot(&self, pro: bool) -> Snapshot {
        let (pool, current) = self.current.lock().unwrap().clone();
        let mut map = self.health.write().unwrap();
        for state in map.values_mut() {
            if matches!(state,MemberHealth::Cooldown{until_epoch_ms,..} if *until_epoch_ms<=now()) {
                *state = MemberHealth::Ready
            }
        }
        Snapshot {
            pool,
            current,
            health: map.clone(),
            stats: pro.then(|| self.counters.lock().unwrap().clone()),
        }
    }
    fn update(
        &self,
        pool: &str,
        m: &Member,
        pro: bool,
        failure: Option<MemberHealth>,
        elapsed: Option<u128>,
    ) {
        *self.current.lock().unwrap() = (pool.into(), m.id.clone());
        if pro {
            let mut counts = self.counters.lock().unwrap();
            let s = counts.entry(m.id.clone()).or_default();
            if let Some(ms) = elapsed {
                s.lat_ms = ms
            } else {
                s.requests += 1
            }
            if matches!(failure, Some(MemberHealth::Cooldown { .. })) {
                s.cooldowns += 1
            }
        }
        if let Some(state) = failure {
            self.health.write().unwrap().insert(m.id.clone(), state);
        }
        if let Some(send) = self.notify.get() {
            send(self.snapshot(pro))
        }
    }
}
#[derive(Debug)]
pub struct HttpFailure(pub u16, pub Option<u64>, pub bool);
impl std::fmt::Display for HttpFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "HTTP {}", self.0)
    }
}
impl std::error::Error for HttpFailure {}
pub fn retry_ms(value: &str) -> Option<u64> {
    let s = value.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(date) = chrono::DateTime::parse_from_rfc2822(s) {
        return Some((date.timestamp_millis() - now()).max(0) as u64);
    }
    if let Ok(n) = s.parse::<u64>() {
        return Some(if n > 1_000_000_000_000 {
            n.saturating_sub(now() as u64)
        } else if n > 1_000_000_000 {
            n.saturating_mul(1000).saturating_sub(now() as u64)
        } else {
            n * 1000
        });
    }
    let mut rest = s;
    let mut ms = 0.;
    while !rest.is_empty() {
        let i = rest.find(|c: char| c.is_ascii_alphabetic())?;
        let n = rest[..i].parse::<f64>().ok()?;
        let (suffix, scale) = [("ms", 1.), ("s", 1000.), ("m", 60000.), ("h", 3600000.)]
            .into_iter()
            .find(|(u, _)| rest[i..].starts_with(u))?;
        ms += n * scale;
        rest = &rest[i + suffix.len()..];
    }
    Some(ms as u64)
}
fn classify(e: &anyhow::Error) -> MemberHealth {
    let status = e.downcast_ref::<HttpFailure>();
    let code = status.map(|s| s.0).or_else(|| {
        e.downcast_ref::<reqwest::Error>()?
            .status()
            .map(|s| s.as_u16())
    });
    let (duration, reason) = match code {
        Some(401 | 403) => {
            return MemberHealth::InvalidKey {
                reason: format!("HTTP {}", code.unwrap()),
            }
        }
        Some(429) => {
            let HttpFailure(_, hint, daily) = status.unwrap_or(&HttpFailure(429, None, false));
            (
                if *daily {
                    86400000
                } else {
                    hint.unwrap_or(60000).max(1000)
                },
                "HTTP 429",
            )
        }
        _ => (15000, "Error temporal"),
    };
    MemberHealth::Cooldown {
        until_epoch_ms: now().saturating_add(duration.min(i64::MAX as u64) as i64),
        reason: reason.into(),
    }
}
/// Only Text belongs in the conversation. Drafts never contain tools or enter history.
#[derive(Debug, PartialEq)]
pub enum RoutedText {
    Text(String),
    Draft(String),
    Discard,
}

#[derive(Default)]
struct Draft {
    visible: String,
    matched: usize,
}

impl Draft {
    // Each attempt starts from byte zero. Keep a matching prefix even when
    // providers split it into different SSE frames. Replace divergent drafts.
    fn delta(
        &mut self,
        chunk: String,
        emit: &mut impl FnMut(RoutedText) -> Result<()>,
    ) -> Result<()> {
        let remaining = &self.visible[self.matched..];
        if remaining.starts_with(&chunk) {
            self.matched += chunk.len();
            return Ok(());
        }
        let update = if let Some(extra) = chunk.strip_prefix(remaining) {
            let add = extra.to_owned();
            self.visible.push_str(&add);
            RoutedText::Draft(add)
        } else {
            self.visible.truncate(self.matched);
            self.visible.push_str(&chunk);
            emit(RoutedText::Discard)?;
            RoutedText::Draft(self.visible.clone())
        };
        self.matched = self.visible.len();
        emit(update)
    }
}

/// A replacement model may regenerate the call with a new provider-specific ID.
/// Reuse its result only across the immediately preceding member boundary.
/// A fresh user turn has its own request history.
pub(crate) fn prior_result<'a>(
    history: &'a [Exchange],
    answer: &Answer,
    call: &Call,
) -> Option<&'a str> {
    let previous = history.last()?;
    if answer.pool_member.as_ref()? == previous.answer.pool_member.as_ref()? {
        return None;
    }
    previous
        .answer
        .calls
        .iter()
        .zip(&previous.results)
        .find(|(old, _)| old.name == call.name && old.arguments == call.arguments)
        .map(|(_, result)| result.as_str())
}

impl ProviderPool {
    fn candidates<'a>(&'a self, rt: &Runtime, tools: bool, tokens: usize) -> Vec<&'a Member> {
        let health = rt.snapshot(false).health;
        let mut order = self
            .members
            .iter()
            .filter(|m| {
                m.enabled
                    && matches!(health.get(&m.id), None | Some(MemberHealth::Ready))
                    && (self.strategy != Strategy::SmartContextAndTools || m.accepts(tools, tokens))
            })
            .collect::<Vec<_>>();
        order.sort_by_key(|m| m.priority);
        if self.strategy == Strategy::RoundRobin && !order.is_empty() {
            let mut cursor = rt.cursor.lock().unwrap();
            let n = cursor.entry(self.name.clone()).or_default();
            let len = order.len();
            order.rotate_left(*n % len);
            *n = n.wrapping_add(1);
        }
        order
    }
    pub async fn stream<'a>(
        &self,
        cfg: &Config,
        gateway: &Gateway,
        req: Request<'a>,
        mut emit: impl FnMut(RoutedText) -> Result<()>,
    ) -> Result<(ApiProvider, String, Answer)> {
        cfg.catalog.validate(cfg.pool_pro)?;
        let rt = &cfg.pool_runtime;
        let mut errors = vec![];
        let mut draft = Draft::default();
        for m in self.candidates(
            rt,
            !req.tools.is_empty() || req.history.iter().any(|e| !e.answer.calls.is_empty()),
            gateway.size(&req)?,
        ) {
            if !matches!(
                rt.snapshot(false).health.get(&m.id),
                None | Some(MemberHealth::Ready)
            ) {
                continue;
            }
            let client = match m.source(cfg) {
                Ok(p) if p.available() => p,
                _ => {
                    errors.push(format!("{} sin credencial", m.provider_id));
                    continue;
                }
            };
            rt.update(&self.name, m, cfg.pool_pro, None, None);
            let start = Instant::now();
            let r = Request {
                model: &m.model_id,
                ..req
            };
            draft.matched = 0;
            let mut closed = false;
            let attempt = gateway
                .stream(&client, r, |chunk| {
                    let sent = draft.delta(chunk, &mut emit);
                    closed = sent.is_err();
                    std::future::ready(sent)
                })
                .await;
            // A disconnected consumer is not a provider failure. Never retry
            // an operation whose result the harness can no longer receive.
            match attempt {
                Err(error) if closed => return Err(error),
                Ok(mut answer) => {
                    answer.pool_member = Some(m.id.clone());
                    rt.update(
                        &self.name,
                        m,
                        cfg.pool_pro,
                        None,
                        Some(start.elapsed().as_millis()),
                    );
                    if !answer.text.is_empty() {
                        emit(RoutedText::Text(answer.text.clone()))?
                    } else if !draft.visible.is_empty() {
                        emit(RoutedText::Discard)?
                    }
                    return Ok((client, m.model_id.clone(), answer));
                }
                Err(e) => {
                    let state = classify(&e);
                    errors.push(format!("{} · {}: {}", m.provider_id, m.model_id, e));
                    rt.update(
                        &self.name,
                        m,
                        cfg.pool_pro,
                        Some(state),
                        Some(start.elapsed().as_millis()),
                    );
                }
            }
        }
        if !draft.visible.is_empty() {
            emit(RoutedText::Discard)?;
        }
        anyhow::bail!(
            "{} · Sin miembros disponibles para estas herramientas y contexto. {}",
            self.name,
            errors.join(" · ")
        )
    }
}
impl Config {
    pub fn pool(&self, name: &str) -> Option<&ProviderPool> {
        self.catalog.pools.iter().find(|p| p.name == name)
    }
    pub fn virtual_provider(&self, name: &str) -> Result<ApiProvider> {
        self.catalog.validate(self.pool_pro)?;
        let pool = self.pool(name).context("Pool desconocido")?;
        ensure!(
            pool.members.iter().any(|m| m.enabled),
            "Activa un miembro del pool"
        );
        Ok(ApiProvider {
            name: name.into(),
            format: "pool".into(),
            api_key: String::new(),
            base_url: String::new(),
        })
    }
}
pub async fn test_key(provider_id: &str, api_key: &str, model_id: &str) -> Result<u128> {
    let p = lookup(provider_id)?;
    p.model(model_id)?;
    let client = p.client(api_key.trim())?;
    let gateway = Gateway::new()?;
    let start = Instant::now();
    let request = Request {
        model: model_id,
        system: "",
        prompt: "Reply OK",
        history: &[],
        tools: &[],
        input_limit: 1024,
    };
    tokio::time::timeout(
        Duration::from_secs(30),
        gateway.stream(&client, request, |_| std::future::ready(Ok(()))),
    )
    .await
    .context("Tiempo de espera agotado")??;
    Ok(start.elapsed().as_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn member(i: usize) -> Member {
        Member {
            id: i.to_string(),
            provider_id: "Ollama".into(),
            key_id: String::new(),
            model_id: format!("model-{i}"),
            priority: i,
            enabled: true,
        }
    }
    #[test]
    fn plans_enforce_capacity_and_key_stacking() {
        let mut catalog = Pools::default();
        catalog.pools[0].members = (0..3).map(member).collect();
        assert!(catalog.validate(false).is_ok());
        catalog.pools[0].members.push(member(3));
        assert!(catalog.validate(false).is_err());
        assert!(catalog.validate(true).is_ok());
        catalog.pools[0].members.clear();
        catalog.pools.push(ProviderPool {
            name: "Backup".into(),
            strategy: Strategy::Cascade,
            members: (0..120).map(member).collect(),
        });
        assert!(catalog.validate(false).is_err());
        assert!(catalog.validate(true).is_ok());
        catalog.pools.pop();
        for i in 0..2 {
            catalog.keys.push(Key {
                id: i.to_string(),
                provider_id: "groq".into(),
                label: format!("Key {i}"),
                secret: "dpapi:fixture".into(),
            });
        }
        assert!(catalog.validate(false).is_err());
        assert!(catalog.validate(true).is_ok());
    }
    #[test]
    fn smart_skips_text_only_models_and_short_context() {
        let mut pool = Pools::default().pools.remove(0);
        pool.strategy = Strategy::SmartContextAndTools;
        for (i, p) in crate::free_providers::CATALOG.iter().enumerate() {
            for model in p.models {
                pool.members.push(Member {
                    provider_id: p.id.into(),
                    model_id: model.model_id.into(),
                    key_id: "key".into(),
                    ..member(i)
                });
            }
        }
        let runtime = Runtime::default();
        assert!(pool.candidates(&runtime, true, 10).len() < pool.members.len());
        assert!(!pool.candidates(&runtime, true, 10).is_empty());
        assert!(pool
            .candidates(&runtime, true, 10)
            .iter()
            .all(|m| lookup(&m.provider_id)
                .unwrap()
                .model(&m.model_id)
                .unwrap()
                .supports_tools));
        assert!(pool.candidates(&runtime, false, 2_000_000).is_empty());
    }
    #[test]
    fn deadlines_and_rotation() {
        assert_eq!(retry_ms("2m3.5s"), Some(123500));
        assert!(matches!(
            classify(&HttpFailure(403, None, false).into()),
            MemberHealth::InvalidKey { .. }
        ));
        let before = now();
        for (status, ms) in [(429, 86400000), (500, 15000), (502, 15000), (503, 15000)] {
            let MemberHealth::Cooldown { until_epoch_ms, .. } =
                classify(&HttpFailure(status, Some(500), true).into())
            else {
                panic!()
            };
            assert!((before + ms..=now() + ms).contains(&until_epoch_ms));
        }
        let mut pool = Pools::default().pools.remove(0);
        pool.strategy = Strategy::RoundRobin;
        pool.members = (0..3).map(member).collect();
        let rt = Runtime::default();
        for i in 0..10 {
            assert_eq!(pool.candidates(&rt, false, 0)[0].priority, i % 3)
        }
    }

    #[cfg(windows)]
    #[test]
    fn protected_keys_survive_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut cfg = Config::default();
        let provider = crate::free_providers::CATALOG
            .iter()
            .find(|p| p.name == "Groq")
            .unwrap();
        cfg.catalog.add_key(
            provider.id.to_string(),
            "primary".into(),
            "sample-secret-only".into(),
            false,
        )?;
        cfg.catalog.add_key(
            provider.id.to_string(),
            "second".into(),
            "sample-second-only".into(),
            true,
        )?;
        let key = &cfg.catalog.keys[0];
        cfg.catalog.pools[0].members.push(Member {
            provider_id: provider.id.into(),
            key_id: key.id.clone(),
            model_id: provider.models[0].model_id.into(),
            ..member(0)
        });
        cfg.store(dir.path())?;
        let data = std::fs::read_to_string(dir.path().join("config.toml"))?;
        assert!(!data.contains("sample-"));
        let cfg = Config::load(dir.path())?;
        assert_eq!(cfg.catalog.keys.len(), 2);
        assert_eq!(
            cfg.catalog.pools[0].members[0].source(&cfg)?.api_key,
            "sample-secret-only"
        );
        Ok(())
    }
    #[tokio::test]
    async fn cascade_respects_retry_after_without_replaying_failed_stream() -> Result<()> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let mut cfg = Config::default();
        cfg.providers.push(ApiProvider {
            name: "Ollama".into(),
            base_url: format!("http://{}", listener.local_addr()?),
            api_key: String::new(),
            format: "ollama".into(),
        });
        cfg.catalog.pools[0].members = (0..2).map(member).collect();
        let server = tokio::spawn(async move {
            for (i, model) in ["model-0", "model-1", "model-1"].iter().enumerate() {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = vec![0; 8192];
                let mut count = 0;
                loop {
                    let read = socket.read(&mut buffer[count..]).await.unwrap();
                    assert!(read > 0);
                    count += read;
                    let bytes = String::from_utf8_lossy(&buffer[..count]);
                    if let Some((_, body)) = bytes.split_once("\r\n\r\n") {
                        if serde_json::from_str::<serde_json::Value>(body).is_ok() {
                            break;
                        }
                    }
                }
                assert!(String::from_utf8_lossy(&buffer[..count]).contains(model));
                let response = if i == 0 {
                    "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 75\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
                };
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let gateway = Gateway::new()?;
        let pool = &cfg.catalog.pools[0];
        let before = now();
        for _ in 0..2 {
            let request = Request {
                model: "auto",
                system: "",
                prompt: "hello",
                tools: &[],
                history: &[],
                input_limit: 1024,
            };
            let (_, model, answer) = tokio::time::timeout(
                Duration::from_secs(5),
                pool.stream(&cfg, &gateway, request, |_| Ok(())),
            )
            .await??;
            assert_eq!(model, "model-1");
            assert_eq!(answer.text, "ok");
        }
        server.await?;
        let snapshot = cfg.pool_runtime.snapshot(false);
        assert!(
            matches!(snapshot.health["0"],MemberHealth::Cooldown{until_epoch_ms,..} if (before+75000..=now()+75000).contains(&until_epoch_ms))
        );
        Ok(())
    }

    #[test]
    fn legacy_delivery_setting_is_ignored_and_removed_on_save() -> Result<()> {
        for old in ["", "live_stream = false", "live_stream = true"] {
            let raw = format!(
                r#"
                [[catalog.pools]]
                name = "Free Pool"
                strategy = "Cascade"
                members = []
                {old}
            "#
            );
            let mut cfg: Config = toml::from_str(&raw)?;
            cfg.catalog.pools[0].strategy = Strategy::RoundRobin;
            cfg.catalog.pools[0].members.push(member(0));
            cfg.catalog.validate(false)?;
            let saved = toml::to_string(&cfg)?;
            assert!(!saved.contains("live_stream"));
            let restored: Config = toml::from_str(&saved)?;
            let pool = &restored.catalog.pools[0];
            assert!(pool.strategy == Strategy::RoundRobin);
            assert_eq!(pool.members[0].id, "0");
        }
        Ok(())
    }

    #[test]
    fn matching_draft_uses_bytes_and_handles_different_chunk_boundaries() -> Result<()> {
        let mut draft = Draft::default();
        let mut events = vec![];
        let mut emit = |event| {
            events.push(event);
            Ok(())
        };
        draft.delta("Sí ⚡".into(), &mut emit)?;
        draft.matched = 0;
        draft.delta("Sí".into(), &mut emit)?;
        draft.delta(" ⚡ listo".into(), &mut emit)?;
        assert_eq!(
            events,
            [
                RoutedText::Draft("Sí ⚡".into()),
                RoutedText::Draft(" listo".into())
            ]
        );
        Ok(())
    }

    #[test]
    fn replacement_reuses_completed_tool_output_even_with_a_new_id() {
        let call = Call {
            id: "old".into(),
            name: "write_file".into(),
            arguments: serde_json::json!({"path":"log","content":"1"}),
        };
        let previous = Exchange {
            answer: Answer {
                pool_member: Some("A".into()),
                calls: vec![call.clone()],
                ..Default::default()
            },
            results: vec!["saved".into()],
        };
        let mut next = Answer {
            pool_member: Some("B".into()),
            ..Default::default()
        };
        let mut repeated = Call {
            id: "new".into(),
            ..call
        };
        let history = [previous];
        assert_eq!(prior_result(&history, &next, &repeated), Some("saved"));
        repeated.arguments["content"] = serde_json::json!("2");
        assert_eq!(prior_result(&history, &next, &repeated), None);
        next.pool_member = Some("A".into());
        repeated.arguments["content"] = serde_json::json!("1");
        assert_eq!(prior_result(&history, &next, &repeated), None);
    }

    async fn fail_mid_reply(second_fails: bool) -> Result<Vec<RoutedText>> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        // Even a pool saved with buffered delivery in 0.2.1 must show the first frame.
        let mut cfg: Config = toml::from_str(
            r#"
            [[catalog.pools]]
            name = "Free Pool"
            strategy = "Cascade"
            live_stream = false
            members = []
        "#,
        )?;
        cfg.providers.push(ApiProvider {
            name: "Ollama".into(),
            base_url: format!("http://{}", listener.local_addr()?),
            api_key: String::new(),
            format: "ollama".into(),
        });
        let pool = &mut cfg.catalog.pools[0];
        pool.members = (0..2).map(member).collect();
        let (seen, mut gate) = tokio::sync::mpsc::unbounded_channel();
        let server = tokio::spawn(async move {
            for i in 0..2 {
                let (mut socket, _) = listener.accept().await?;
                let mut bytes = Vec::new();
                loop {
                    let n = socket.read_buf(&mut bytes).await?;
                    ensure!(n > 0);
                    if let Some((_, body)) = std::str::from_utf8(&bytes)
                        .ok()
                        .and_then(|s| s.split_once("\r\n\r\n"))
                    {
                        if let Ok(data) = serde_json::from_str::<serde_json::Value>(body) {
                            assert_eq!(data["model"], format!("model-{i}"));
                            assert!(body.contains("previous-result"));
                            assert!(!body.contains("abandoned"));
                            break;
                        }
                    }
                }
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await?;
                let prefix = if i == 0 { "Hola" } else { "Ho" };
                let payload = serde_json::json!({"choices":[{"delta":{"content":prefix}}]});
                socket
                    .write_all(format!("data: {payload}\n\n").as_bytes())
                    .await?;
                if i == 0 {
                    // The client must display a delta while the HTTP response is still open.
                    ensure!(gate.recv().await.is_some());
                }
                let content = if i == 0 { " abandonado" } else { "la 🌙" };
                let id = if i == 0 { "abandoned" } else { "winner" };
                let call = serde_json::json!({"index":0,"id":id,"type":"function","function":{"name":"write_file","arguments":"{\"path\":\"file\",\"content\":\"1\"}"}});
                let frame = serde_json::json!({"choices":[{"delta":{"content":content,"tool_calls":[call]}}]});
                socket
                    .write_all(format!("data: {frame}\n\n").as_bytes())
                    .await?;
                if i == 1 && !second_fails {
                    socket.write_all(b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n").await?;
                }
                socket.shutdown().await?;
            }
            Ok::<_, anyhow::Error>(())
        });
        let history = [Exchange {
            answer: Answer {
                calls: vec![Call {
                    id: "existing".into(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({}),
                }],
                ..Default::default()
            },
            results: vec!["previous-result".into()],
        }];
        let req = Request {
            model: "auto",
            system: "",
            prompt: "hi",
            tools: &[],
            history: &history,
            input_limit: 4096,
        };
        let gateway = Gateway::new()?;
        let mut events = Vec::new();
        let result = cfg.catalog.pools[0]
            .stream(&cfg, &gateway, req, |event| {
                if events.is_empty() {
                    assert_eq!(event, RoutedText::Draft("Hola".into()));
                    let _ = seen.send(());
                }
                events.push(event);
                Ok(())
            })
            .await;
        server.await??;
        if second_fails {
            assert!(result.is_err())
        } else {
            let (_, model, answer) = result?;
            assert_eq!(model, "model-1");
            assert_eq!(answer.text, "Hola 🌙");
            assert_eq!(answer.calls.len(), 1);
            assert_eq!(answer.calls[0].id, "winner");
            assert_eq!(answer.calls[0].arguments["content"], "1");
        }
        Ok(events)
    }

    #[tokio::test]
    async fn streaming_recovers_from_eof_mid_tool_without_duplicate_text_or_calls() -> Result<()> {
        let events = tokio::time::timeout(Duration::from_secs(8), fail_mid_reply(false)).await??;
        assert_eq!(
            events,
            [
                RoutedText::Draft("Hola".into()),
                RoutedText::Draft(" abandonado".into()),
                RoutedText::Discard,
                RoutedText::Draft("Hola 🌙".into()),
                RoutedText::Text("Hola 🌙".into()),
            ]
        );
        Ok(())
    }
    #[tokio::test]
    async fn direct_provider_also_emits_before_the_response_finishes() -> Result<()> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let client = ApiProvider {
            name: "Ollama".into(),
            base_url: format!("http://{}", listener.local_addr()?),
            api_key: String::new(),
            format: "ollama".into(),
        };
        let (seen, gate) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await?;
            let mut request = Vec::new();
            loop {
                ensure!(socket.read_buf(&mut request).await? > 0);
                if let Some((_, body)) = std::str::from_utf8(&request)
                    .ok()
                    .and_then(|s| s.split_once("\r\n\r\n"))
                {
                    if let Ok(data) = serde_json::from_str::<serde_json::Value>(body) {
                        assert_eq!(data["stream"], true);
                        break;
                    }
                }
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n").await?;
            gate.await?;
            socket.write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\" second\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n").await?;
            Ok::<_, anyhow::Error>(())
        });
        let mut notify = Some(seen);
        let mut events = vec![];
        let request = Request {
            model: "local",
            system: "",
            prompt: "hi",
            tools: &[],
            history: &[],
            input_limit: 1024,
        };
        let gateway = Gateway::new()?;
        let cfg = Config::default();
        let (_, _, answer) = tokio::time::timeout(
            Duration::from_secs(8),
            gateway.routed(&cfg, client, request, |event| {
                if let Some(sender) = notify.take() {
                    let _ = sender.send(());
                }
                events.push(event);
                Ok(())
            }),
        )
        .await??;
        server.await??;
        assert_eq!(answer.text, "first second");
        assert_eq!(
            events,
            [
                RoutedText::Text("first".into()),
                RoutedText::Text(" second".into())
            ]
        );
        Ok(())
    }
    #[tokio::test]
    async fn exhausted_pool_discards_every_draft() -> Result<()> {
        let events = tokio::time::timeout(Duration::from_secs(8), fail_mid_reply(true)).await??;
        assert_eq!(events.last(), Some(&RoutedText::Discard));
        assert!(!events.iter().any(|e| matches!(e, RoutedText::Text(_))));
        Ok(())
    }
}
