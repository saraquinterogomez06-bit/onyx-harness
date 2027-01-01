use crate::harness::{
    context_manager::ContextBudget,
    engine::{HarnessEngine, HarnessEvent},
};
use crate::{
    config::{ApiProvider, Config},
    legal::Legal,
};
use anyhow::{ensure, Context, Result};
use crate::pro::{memory, runtime::{Bundle, License}};
use std::path::{Path, PathBuf};
use tokio::sync::mpsc::{Receiver, Sender};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    License,
    Connect,
    Tour,
    Workspace,
    Nda,
}

pub enum Command {
    Accept,
    Select(String),
    Add(ApiProvider),
    OAuth(String),
    Models([String; 4]),
    Finish,
    ApiKey(String, String),
    Submit(String),
    Bundle(String),
    Confirm(String),
    Cancel,
}

pub struct View {
    pub savings: Option<(f64, f64)>,
    pub action: Option<Action>,
    pub stage: Stage,
    pub providers: Vec<(String, bool)>,
    pub roles: [String; 4],
    pub pro: bool,
    pub license: Option<String>,
    pub error: Option<String>,
}

pub enum Action {
    Start(String, tokio::sync::mpsc::UnboundedReceiver<HarnessEvent>),
    Settings,

    Reply(String, String),
}

#[derive(serde::Serialize)]
pub struct ProviderInfo {
    name: String,
    format: String,
    base_url: String,
    available: bool,
    has_key: bool,
    oauth: bool,
}

#[derive(serde::Serialize)]
pub struct Settings {
    pub catalog:crate::provider_pool::Pools,
    pub free_providers:&'static [crate::free_providers::Provider],
    pub pool_status:crate::provider_pool::Snapshot,
    pub ask_approval: bool,
    stage: Stage,
    workspace: PathBuf,
    providers: Vec<ProviderInfo>,
    roles: [String; 4],
    eula_accepted: bool,
    nda_accepted: bool,
    pro: bool,
    license: Option<String>,
    pro_expires_at: Option<String>,
    warning: Option<String>,
    pub savings: Option<(f64, f64)>,
}

pub struct Engine {
    pub auto_verify: bool,
    pub stop_verify: std::sync::Arc<std::sync::atomic::AtomicBool>,
    root: PathBuf,
    extensions: crate::ext::Extensions,
    memory: ContextBudget,
    router: crate::llm::router::SmartRouter,
    tour: bool,
    action: Option<Action>,
    dir: PathBuf,
    cfg: Config,
    legal: Legal,
    pending: Option<Bundle>,
    pro: Option<License>,
    warning: Option<String>,
}

impl Engine {
    pub fn load(dir: PathBuf) -> Result<Self> {
        let cfg = Config::load(&dir)?;
        let legal = Legal::load(&dir)?;
        let mut engine = Self {
            auto_verify: false,
            stop_verify: Default::default(),
            root: std::env::current_dir()?,
            extensions: Default::default(),
            router: Default::default(),
            memory: Default::default(),
            dir,
            cfg,
            legal,
            pending: None,
            pro: None,
            warning: None,
            tour: false,
            action: None,
        };
        engine.refresh();
        engine.cfg.pool_pro=engine.active_license().is_some();
        Ok(engine)
    }

    fn refresh(&mut self) {
        self.pro = None;
        self.warning = None;
        if self.cfg.pro_bundle.is_some() {
            match Legal::load(&self.dir).and_then(|legal| License::load(&self.cfg, &legal)) {
                Ok(license) => self.pro = license,
                Err(error) => self.warning = Some(error.to_string()),
            }
        }
    }

    pub fn stage(&self) -> Stage {
        if !self.legal.accepted(false) {
            Stage::License
        } else if self.pending.is_some() {
            Stage::Nda
        } else if self.tour {
            Stage::Tour
        } else if !self.cfg.tour_complete {
            Stage::Connect
        } else {
            Stage::Workspace
        }
    }

    fn view(&mut self) -> View {
        let cfg = &self.cfg;
        View {
            savings: self.router.saving(),
            action: self.action.take(),
            stage: self.stage(),
            providers: cfg
                .providers
                .iter()
                .map(|p| (p.name.clone(), p.available()))
                .collect(),
            roles: self.roles(),
            pro: self.active_license().is_some(),
            license: self.active_license().map(License::label),
            error: self.warning.take(),
        }
    }

    pub fn workspace(&self) -> &Path {
        &self.root
    }

    pub fn checkpoints(&self) -> Result<Vec<(String, i64, Vec<PathBuf>)>> {
        crate::git::shadow::Shadow::open(&self.root, &self.dir)?.recent()
    }

    pub fn changes(&self, checkpoint: &str) -> Result<Vec<(PathBuf, String)>> {
        crate::git::shadow::Shadow::open(&self.root, &self.dir)?.changes(checkpoint)
    }

    pub fn set_routing_profile(&mut self, profile: crate::llm::router::RoutingProfile) {
        self.router.profile = profile;
    }

    pub fn turn_usage(&self) -> &crate::llm::router::TurnUsage {
        &self.router.turn
    }

    pub fn restore_conversation(&mut self, history: Vec<(String, String)>) {
        self.reset_conversation();
        for (goal, answer) in history {
            self.memory.remember(crate::harness::context_manager::Turn {
                goal, answer, ..Default::default()
            });
        }
    }

    pub fn reset_conversation(&mut self) {
        self.memory.clear();
    }

    pub fn set_approval_mode(&mut self, ask: bool) -> Result<Settings> {
        let mut next = self.cfg.clone();
        next.ask_approval = ask;
        next.store(&self.dir)?;
        self.cfg = next;
        Ok(self.settings())
    }

    pub fn catalog_provider(&self, name: &str) -> Result<ApiProvider> {
        ensure!(matches!(self.stage(), Stage::Workspace | Stage::Connect | Stage::Tour), "Completa los acuerdos primero");
        let p = self.cfg.provider(name)?;
        ensure!(p.available(), "Guarda primero la clave del proveedor");
        Ok(p.clone())
    }

    fn active_license(&self) -> Option<&License> {
        self.pro.as_ref().filter(|license| license.active())
    }

    pub fn oauth_ready(&self, name: &str) -> Result<()> {
        ensure!(matches!(self.stage(), Stage::Connect | Stage::Workspace), "Completa los acuerdos primero");
        crate::oauth_login::provider(name)?;
        if let Ok(existing) = self.cfg.provider(name) {
            ensure!(crate::oauth_login::managed(existing), "Ya existe otro proveedor con este nombre");
        }
        Ok(())
    }

    pub fn pool_runtime(&self)->std::sync::Arc<crate::provider_pool::Runtime>{
        self.cfg.pool_runtime.clone()
    }

    pub fn edit_catalog(&mut self,change:impl FnOnce(&mut crate::provider_pool::Pools,bool)->Result<()>)->Result<Settings>{
        ensure!(matches!(self.stage(),Stage::Connect|Stage::Workspace),"Completa los acuerdos primero");
        let mut next=self.cfg.clone();
        let pro=self.active_license().is_some();
        change(&mut next.catalog,pro)?;
        next.catalog.validate(pro)?;
        for active in [&self.cfg.explorer_provider,&self.cfg.architect_provider] {
            if self.cfg.pool(active).is_some(){
                ensure!(next.virtual_provider(active).is_ok(),"Cambia el proveedor del rol antes de desactivar su último miembro");
            }
        }
        for pool in &next.catalog.pools{
            ensure!(next.provider(&pool.name).is_err(),"Este nombre ya pertenece a un proveedor");
            for member in &pool.members {
                if member.key_id.is_empty(){member.source(&next)?;}
            }
        }
        next.store(&self.dir)?;
        self.cfg=next;
        Ok(self.settings())
    }

    pub fn settings(&self) -> Settings {
        let cfg = &self.cfg;
        let pro=self.active_license().is_some();
        let mut catalog=cfg.catalog.clone();
        for key in &mut catalog.keys{key.secret.clear()}
        let mut providers=cfg.catalog.pools.iter().map(|pool|ProviderInfo{
            name:pool.name.clone(),format:"pool".into(),base_url:"".into(),
            available:cfg.virtual_provider(&pool.name).is_ok(),has_key:false,oauth:false
        }).collect::<Vec<_>>();
        providers.extend(cfg.providers.iter().map(|p| ProviderInfo {
                name: p.name.clone(),
                base_url: p.base_url.clone(),
                format: p.format.clone(),
                available: p.available(),
                has_key: !p.api_key.is_empty() && !crate::oauth_login::managed(p),
                oauth: crate::oauth_login::managed(p),
            }));
        Settings {
            catalog,providers,free_providers:crate::free_providers::CATALOG,
            pool_status:cfg.pool_runtime.snapshot(pro),
            ask_approval: cfg.ask_approval,
            stage: self.stage(),
            workspace: self.root.clone(),

            roles: self.roles(),
            eula_accepted: self.legal.accepted(false),
            nda_accepted: self.legal.pro_nda_accepted && self.legal.accepted(true),
            pro: self.active_license().is_some(),
            license: self.active_license().map(License::label),
            pro_expires_at: self.pro.as_ref().and_then(License::expires_at).map(str::to_owned),
            warning: self.pro.as_ref().and_then(|license| license.check().err())
                .map(|error| error.to_string()).or_else(|| self.warning.clone()),
            savings: self.router.saving(),
        }
    }

    fn roles(&self) -> [String; 4] {
        let cfg = &self.cfg;
        [
            cfg.explorer_provider.clone(),
            cfg.explorer_model.clone(),
            cfg.architect_provider.clone(),
            cfg.architect_model.clone(),
        ]
    }

    pub fn set_workspace(&mut self, path: &Path) -> Result<()> {
        ensure!(path.is_absolute() && path.is_dir(), "Elige una carpeta absoluta existente");
        let root = path.canonicalize()?;
        ensure!(root.parent().is_some(), "Elige un proyecto, no la raÃ­z del disco");
        if root != self.root {
            self.memory.clear();
            self.extensions = Default::default();
            self.root = root;
        }
        Ok(())
    }

    /// The desktop client provides its own onboarding. Legal stages remain mandatory.
    pub fn configure(&mut self, command: Command) -> Result<Settings> {
        ensure!(!matches!(command, Command::Submit(_)), "Usa el canal de tareas");
        self.update(command)?;
        if self.stage() == Stage::Tour {
            self.update(Command::Finish)?;
        }
        Ok(self.settings())
    }

    pub async fn execute(&mut self, input: &str, events: crate::ext::Events) -> Result<()> {
        self.execute_desktop(input, events, None, false).await
    }

    pub async fn execute_desktop(
        &mut self,
        input: &str,
        events: crate::ext::Events,
        screenshot: Option<String>,
        desktop_preview: bool,
    ) -> Result<()> {
        self.router.turn = Default::default();
        self.legal = Legal::load(&self.dir)?;
        self.refresh();
        self.cfg.pool_pro=self.active_license().is_some();
        if self.warning.as_deref() == Some(crate::pro::runtime::EXPIRED) && input.split_whitespace().next() == Some("/swarm") {
            anyhow::bail!("{}", crate::pro::runtime::EXPIRED);
        }
        ensure!(self.stage() == Stage::Workspace, "Completa la configuraciÃ³n y los acuerdos pendientes");
        let input = input.trim();
        ensure!(!input.is_empty(), "Escribe un mensaje");
        if let Some(id) = input.strip_prefix("/undo ") {
            ensure!(id.split(':').count() <= 2 && id.split(':').all(|oid| oid.len()==40 && oid.bytes().all(|b| b.is_ascii_hexdigit())), "Identificador invÃ¡lido");
        }
        if matches!(input, "/undo" | "/map" | "/cost") || input.starts_with("/undo ") {
            if input.starts_with("/undo") && self.cfg.ask_approval {
                crate::ext::confirm(&events, format!("Restaurar el checkpoint en {}\n{input}", self.root.display())).await?;
            }
            self.update(Command::Submit(input.to_owned()))?;
            if let Some(Action::Reply(_, text)) = self.action.take() {
                events.send(HarnessEvent::Text(text)).map_err(|_| anyhow::anyhow!("SesiÃ³n cerrada"))?;
            }
            return Ok(());
        }
        if input.starts_with('/') {
            let name = input.split_once(' ').map_or(input, |(name, _)| name);
            ensure!(input == "/verify" || matches!(name, "/swarm" | "/mcp" | "/skills"),
                "Comando desconocido");
        }
        let mut harness = HarnessEngine::new(
            &self.root, &self.dir, &self.cfg, &mut self.router,
            &mut self.memory, events, &mut self.extensions,
        )?;
        harness.screenshot = screenshot;
        harness.desktop_preview = desktop_preview;
        harness.auto_verify = self.auto_verify;
        harness.stop_verify = self.stop_verify.clone();
        harness.pro = self.pro.as_ref();
        let result = harness.run_turn(input).await;
        let active = harness.workspace().to_owned();
        drop(harness);
        if self.root != active {
            self.root = active;
        }
        result
    }

    fn update(&mut self, command: Command) -> Result<()> {
        if self.stage() == Stage::Workspace {
            match command {
                Command::Submit(input) => {
                    let message = input.trim();
                    self.action = match message {
                        "" => None,
                        "/settings" => Some(Action::Settings),
                        "/undo" => self.restore(None)?,
                        _ if message.starts_with("/undo ") => self.restore(message.strip_prefix("/undo "))?,
                        "/cost" => Some(Action::Reply(message.into(), self.router.report())),
                        "/map" => Some(Action::Reply(message.into(), crate::RepoMap::build(&self.root)?.text)),
                        _ => anyhow::bail!("Comando desconocido"),
                    };
                    return Ok(());
                }
                _ => {}
            }
        }
        self.configure_profile(command)
    }

    fn restore(&mut self, checkpoint: Option<&str>) -> Result<Option<Action>> {
        let message = "/undo";
        let root = self.root.clone();
        let paths = crate::git::shadow::Shadow::open(&root, &self.dir)?.undo_expected(checkpoint)?;
        let n = paths.len();
        if self.active_license().is_some() && n > 0 {
            let last = self.memory.latest_edit().filter(|turn|
                paths.iter().all(|p| turn.modified.keys().any(|k| Path::new(k) == p)));
            let rule = memory::undo_rule(last.map(|turn| turn.goal.as_str()));
            if let Err(e) = memory::save(&self.dir, &root, &paths, &rule) {
                self.warning = Some(format!("No se guardÃ³ la regla: {e}"));
            }
        }
        self.memory.clear();
        Ok(Some(Action::Reply(
            message.into(),
            format!("{n} archivos restaurados"),
        )))
    }

    fn configure_profile(&mut self, command: Command) -> Result<()> {
        let tour = self.stage() == Stage::Connect
            && matches!(command, Command::Select(_) | Command::Add(_) | Command::OAuth(_));
        let mut next = self.cfg.clone();
        next.pool_pro=self.active_license().is_some();
        let mut activate = false;
        match (self.stage(), command) {
            (Stage::License, Command::Accept) => return self.legal.accept(&self.dir, None),
            (Stage::Nda, Command::Cancel) => {
                self.pending = None;
                return Ok(());
            }
            (Stage::Nda, Command::Confirm(input)) => {
                let pending = self.pending.as_ref().context("Elige el mÃ³dulo")?;
                let bundle = Bundle::open(&pending.path)?;
                ensure!(
                    bundle.hash == pending.hash,
                    "El archivo cambiÃ³. Cancela y elÃ­gelo de nuevo"
                );
                self.legal.accept(&self.dir, Some(&input))?;
                next.pro_bundle = Some(bundle.persist(&self.dir)?);
                next.pro_sha256 = Some(bundle.hash);
                activate = true;
            }
            (Stage::Workspace, Command::Bundle(path)) => {
                self.pending = Some(Bundle::open(Path::new(path.trim().trim_matches('"')))?);
                return Ok(());
            }
            (Stage::Workspace, Command::Models([a, fast, b, strong])) => {
                next.assign(&a, &b, &fast, &strong)?;
            }
            (Stage::Connect | Stage::Workspace, Command::OAuth(name)) => {
                self.oauth_ready(&name)?;
                if next.provider(&name).is_err() {
                    next.add(crate::oauth_login::provider(&name)?)?;
                }
                next.select(&name)?;
            }
            (Stage::Connect | Stage::Workspace, Command::Add(provider)) => {
                let name = provider.name.clone();
                next.add(provider)?;
                if self.stage() == Stage::Connect {
                    next.select(&name)?;
                }
            }
            (Stage::Connect | Stage::Workspace, Command::Select(name)) => next.select(&name)?,
            (Stage::Connect | Stage::Workspace, Command::ApiKey(name, key)) => {
                let provider = next.providers.iter_mut()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .context("Proveedor desconocido")?;
                ensure!(!crate::oauth_login::managed(provider), "Desconecta OAuth desde ConfiguraciÃ³n");
                provider.api_key = key;
            }
            (Stage::Tour, Command::Finish) => {
                next.assign(
                    &self.cfg.explorer_provider,
                    &self.cfg.architect_provider,
                    &self.cfg.explorer_model,
                    &self.cfg.architect_model,
                )?;
                next.tour_complete = true;
            }
            _ => anyhow::bail!("AcciÃ³n no disponible"),
        }
        next.store(&self.dir)?;
        self.cfg = next;
        self.tour = tour;
        if activate {
            self.pending = None;
            self.refresh();
        }
        Ok(())
    }
}

pub fn run(dir: PathBuf, mut commands: Receiver<Command>, events: Sender<Result<View>>) {
    let mut engine = match Engine::load(dir) {
        Ok(engine) => engine,
        Err(e) => {
            let _ = events.blocking_send(Err(e));
            return;
        }
    };
    if events.blocking_send(Ok(engine.view())).is_err() {
        return;
    }
    let mut runtime = None;
    while let Some(command) = commands.blocking_recv() {
        if let Command::Submit(input) = &command {
            engine.refresh();
            let input = input.trim();
            if engine.stage() == Stage::Workspace
                && !input.is_empty()
                && (!input.starts_with('/')
                    || matches!(input, "/verify" | "/mcp" | "/skills" | "/swarm")
                    || input.starts_with("/swarm ")
                    || input.starts_with("/mcp ")
                    || input.starts_with("/skills "))
            {
                let result = (|| -> Result<()> {
                    if runtime.is_none() {
                        runtime = Some(
                            tokio::runtime::Builder::new_multi_thread()
                                .worker_threads(2)
                                .enable_all()
                                .build()?,
                        );
                    }
                    let mut view = engine.view();
                    let (progress, receiver) = tokio::sync::mpsc::unbounded_channel();
                    let display = if crate::ext::intent(input)
                        .is_some_and(|(op, _)| op == "install_mcp_from_url")
                        || input.starts_with("/mcp ")
                    {
                        "Instalar MCP"
                    } else {
                        input
                    };
                    view.action = Some(Action::Start(display.into(), receiver));
                    events
                        .blocking_send(Ok(view))
                        .map_err(|_| anyhow::anyhow!("SesiÃ³n cerrada"))?;
                    runtime.as_ref().context("Falta el runtime")?
                        .block_on(engine.execute(input, progress))
                })();
                let mut view = engine.view();
                if let Err(e) = result {
                    view.error = Some(e.to_string());
                }
                if events.blocking_send(Ok(view)).is_err() {
                    break;
                }
                continue;
            }
        }
        let result = engine.update(command);
        let mut view = engine.view();
        if let Err(e) = result {
            view.error = Some(e.to_string());
        }
        if events.blocking_send(Ok(view)).is_err() {
            break;
        }
    }
    if let Some(rt) = runtime {
        rt.block_on(engine.extensions.close());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legal::PHRASE;
    use std::fs;

    fn setup(dir: &Path) -> Result<Engine> {
        let mut engine = Engine::load(dir.into())?;
        assert_eq!(engine.stage(), Stage::License);
        assert!(engine.update(Command::Finish).is_err());
        engine.update(Command::Accept)?;
        assert_eq!(engine.stage(), Stage::Connect);
        engine.update(Command::Add(ApiProvider {
            name: "Local".into(),
            base_url: "http://localhost:11434".into(),
            api_key: String::new(),
            format: "ollama".into(),
        }))?;
        assert_eq!(engine.stage(), Stage::Tour);
        engine.update(Command::Finish)?;
        Engine::load(dir.into())
    }

    #[test]
    fn onboarding_and_roles_survive_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut engine = setup(dir.path())?;
        assert_eq!(engine.stage(), Stage::Workspace);
        engine.update(Command::Add(ApiProvider {
            name: "Otro".into(),
            base_url: "https://example.org/v1".into(),
            api_key: "test".into(),
            format: "openai".into(),
        }))?;
        let roles = ["Local", "rÃ¡pido", "Otro", "potente"].map(String::from);
        engine.update(Command::Models(roles.clone()))?;
        assert_eq!(Engine::load(dir.path().into())?.view().roles, roles);
        let path = dir.path().join("legal.json");
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
        json["free"]["sha256"] = "anterior".into();
        fs::write(path, serde_json::to_vec(&json)?)?;
        assert_eq!(Engine::load(dir.path().into())?.stage(), Stage::License);
        Ok(())
    }

    #[test]
    fn desktop_settings_do_not_return_keys_or_require_a_tour() -> Result<()> {
        let home = tempfile::tempdir()?;
        let mut engine = Engine::load(home.path().to_owned())?;
        let add = Command::Add(ApiProvider {
            name: "DesktopTest".into(),
            base_url: "https://example.org/v1".into(),
            api_key: "fixture-credential".into(),
            format: "openai".into(),
        });
        ensure!(engine.configure(Command::Select("DesktopTest".into())).is_err());
        engine.configure(Command::Accept)?;
        let state = engine.configure(add)?;
        assert_eq!(state.stage, Stage::Workspace);
        let serialized = serde_json::to_string(&state)?;
        assert!(!serialized.contains("fixture-credential"));
        assert!(!serialized.contains("api_key"));
        engine.configure(Command::ApiKey("DesktopTest".into(), "rotated-key".into()))?;
        let mut engine = Engine::load(home.path().into())?;
        assert_eq!(engine.cfg.provider("DesktopTest")?.api_key, "rotated-key");
        engine.configure(Command::ApiKey("DesktopTest".into(), String::new()))?;
        assert!(!Config::load(home.path())?.provider("DesktopTest")?.available());
        Ok(())
    }

    #[tokio::test]
    async fn undo_uses_selected_workspace_and_emits_reply() -> Result<()> {
        let home = tempfile::tempdir()?;
        let project = tempfile::tempdir()?;
        let path = Path::new("example.rs");
        let file = project.path().join(path);
        fs::write(&file, "fn before() {}")?;
        let mut engine = setup(home.path())?;
        engine.set_workspace(project.path())?;
        let mut shadow = crate::GitShadow::begin(project.path(), home.path())?;
        shadow.write(path, b"fn before() {}", b"fn after() {}")?;
        let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
        engine.execute("/undo", send).await?;
        assert!(matches!(receive.recv().await, Some(HarnessEvent::Text(text)) if text.starts_with("1 ")));
        assert_eq!(fs::read_to_string(file)?, "fn before() {}");
        Ok(())
    }

    #[test]
    fn nda_blocks_until_exact_phrase_and_matching_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut engine = setup(dir.path())?;
        let path = dir.path().join("pro.bundle");
        let select = || Command::Bundle(path.display().to_string());
        assert!(engine.update(select()).is_err());
        fs::write(&path, "fixture")?;
        assert!(engine.update(select()).is_err());
        fs::write(&path, crate::pro::runtime::fixture()?)?;
        engine.update(select())?;
        assert_eq!(engine.stage(), Stage::Nda);
        assert!(engine.update(Command::Submit("/undo".into())).is_err());
        for invalid in ["", "acepto el nda", "ACEPTO EL NDA "] {
            assert!(engine.update(Command::Confirm(invalid.into())).is_err());
        }
        assert!(!Legal::load(dir.path())?.accepted(true));
        fs::write(&path, crate::pro::runtime::fixture()?)?;
        assert!(engine.update(Command::Confirm(PHRASE.into())).is_err());
        engine.update(Command::Cancel)?;
        assert!(Engine::load(dir.path().into())?.pro.is_none());
        engine.update(select())?;
        engine.update(Command::Confirm(PHRASE.into()))?;
        assert!(engine.pro.is_some() && Engine::load(dir.path().into())?.pro.is_some());
        fs::remove_file(path)?;
        assert!(Engine::load(dir.path().into())?.pro.is_some());
        fs::write(engine.cfg.pro_bundle.unwrap(), "otro")?;
        assert!(Engine::load(dir.path().into())?.pro.is_none());
        Ok(())
    }
}
