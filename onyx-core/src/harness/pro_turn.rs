use super::*;
use crate::{
    pro::{guard::Guard, swarm::Worktree},
    tools::fs_tools::resolve,
};
use futures_util::future::join_all;
use std::{collections::BTreeSet, fs};

impl HarnessEngine<'_> {
    pub(super) async fn prepare_guards(&mut self, goal: &str, paths: BTreeSet<String>) -> Result<Vec<Guard>> {
        self.pro.context("Falta licencia Pro")?.check()?;
        let mut guards = Vec::new();
        for path in paths {
            let file = Path::new(&path);
            if crate::tools::static_files::is_static(file) { continue; }
            let source = fs::read_to_string(resolve(&self.root, file)?)?;
            if !guard::needs_test(&self.root, file, &source)? {
                continue;
            }
            self.progress(State::Guarding)?;
            let prompt = json!({"goal":goal, "path":path, "original":source}).to_string();
            let answer = self.request(Role::Guard, &prompt, &[], &[]).await?;
            guards.push(Guard::new(file.into(), &answer.text)?);
        }
        if !guards.is_empty() {
            let preview = guards.iter().map(Guard::preview).collect::<Vec<_>>().join("\n\n");
            crate::ext::confirm(&self.events, format!(
                "Pruebas temporales antes y después del cambio. Se ejecutarán con tus permisos en una copia local. Revisa las llamadas.\n\n{preview}"
            )).await?;
            for guard in &guards {
                guard.check(&self.root).await.context("La prueba inicial falló. No se aplicaron cambios")?;
            }
        }
        Ok(guards)
    }

    pub(super) async fn swarm(
        &mut self,
        turn: &mut Turn,
        shadow: &mut Shadow,
        context: &serde_json::Value,
    ) -> Result<()> {
        let license = self.pro.context("Swarm requiere Pro")?;
        license.check()?;
        let strategies = license.strategies();
        ensure!(!strategies.is_empty(), "{}", crate::pro::runtime::EXPIRED);
        self.progress(State::Swarming)?;
        let profile = self.router.profile;
        for i in 0..strategies.len() {
            let (provider, model) = SmartRouter::route(self.cfg, profile.task(if i == 1 { Task::Read } else { Task::Design }))?;
            self.authorize_model(&provider, &model).await?;
        }
        // The model requests already run concurrently via join_all below.
        let trees = Worktree::prepare(&self.root, strategies.len()).await?;
        let gateway = &self.gateway;
        let cfg = self.cfg;
        let instructions = format!("{ARCHITECT_SYSTEM_PROMPT}\n{}\nEstrategia Swarm: usa la evidencia ya reunida. Solo está disponible apply_patch.",
            self.extensions.system());
        let limit = self.budget.input_limit();
        let jobs = strategies.iter().enumerate().map(|(i, strategy)| {
            let system = &instructions;
            async move {
                let task = if i == 1 { Task::Read } else { Task::Design };
                let (provider, model) = SmartRouter::route(cfg, profile.task(task))?;
                let prompt = json!({"task":context,"strategy":strategy}).to_string();
                let tools = [agent::patch()];
                let req = Request { model: &model, system, prompt: &prompt, tools: &tools,
                    history: &[], input_limit: limit };
                let (provider,model,answer) = gateway.routed(cfg, provider, req, |_| std::future::ready(Ok(()))).await?;
                Ok::<_, anyhow::Error>((provider, model, answer))
            }
        });
        let answers = join_all(jobs).await;
        let mut proposals = Vec::new();
        let mut failures = Vec::new();
        let mut files = BTreeSet::new();
        for (index, (tree, result)) in trees.into_iter().zip(answers).enumerate() {
            let parsed = result.and_then(|(provider, model, answer)| {
                self.router.record(cfg, &provider, &model, answer.usage);
                let patches = parse_patches(&answer)?;
                ensure!(!patches.is_empty(), "Sin parches");
                for patch in &patches {
                    resolve(&self.root, Path::new(&patch.path))?;
                }
                Ok(patches)
            });
            match parsed {
                Ok(patches) => {
                    let edits = patches.into_iter().map(|p| {
                        files.insert(p.path.clone());
                        (p.path, p.patch)
                    }).collect::<Vec<_>>();
                    proposals.push((index, tree, edits));
                }
                Err(e) => failures.push(format!("{} · {e}", strategies[index])),
            }
        }
        let guards = self.prepare_guards(&turn.goal, files).await?;
        self.progress(State::Verifying)?;
        for (index, _, edits) in &proposals {
            self.authorize_check(&format!("Swarm · estrategia {}: aplicar y comprobar en copia temporal · {}",
                index + 1, edits.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>().join(", "))).await?;
        }
        let checks = proposals.into_iter().map(|(index, tree, edits)| {
            let guards = &guards;
            async move { (index, tree.evaluate(&edits, guards).await) }
        });
        let mut passed = Vec::new();
        for (index, result) in join_all(checks).await {
            match result {
                Ok(candidate) => passed.push((index, candidate)),
                Err(e) => failures.push(format!("{} · {e:#}", strategies[index])),
            }
        }
        let count = passed.len();
        let (index, winner) = passed.into_iter()
            .min_by_key(|(i, c)| (c.lines, c.changes.len(), *i))
            .with_context(|| format!("Ninguna estrategia superó la verificación.\n{}", failures.join("\n")))?;
        self.progress(State::ApplyingPatches)?;
        for (name, (before, after)) in winner.changes {
            self.authorize_edit(Path::new(&name), "Aplicar la propuesta ganadora", &after).await?;
            shadow.write(Path::new(&name), before.as_bytes(), after.as_bytes())?;
            self.emit(HarnessEvent::FileChanged(name.clone()))?;
            turn.modified.insert(name, after);
        }
        self.progress(State::Verifying)?;
        let report = self.review_edits(&turn.modified).await?;
        ensure!(report.passed, "Fallo tras integrar la propuesta: {}", compress_logs(&report.output));
        for guard in &guards {
            if turn.modified.keys().any(|name| Path::new(name) == guard.path) {
                self.authorize_check(&guard.preview()).await?;
                guard.check(&self.root).await?;
            }
        }
        for (file, expected) in &turn.modified {
            ensure!(fs::read_to_string(resolve(&self.root, Path::new(file))?)? == *expected,
                "{file} cambió durante la integración");
        }
        let summary = format!("✓ Swarm · {count}/{} verificadas · {} · {} líneas de diferencia\n{}",
            strategies.len(), strategies[index], winner.lines,
            turn.modified.keys().cloned().collect::<Vec<_>>().join(", "));
        turn.answer.push_str(&summary);
        self.emit(HarnessEvent::Text(summary))?;
        Ok(())
    }
}
