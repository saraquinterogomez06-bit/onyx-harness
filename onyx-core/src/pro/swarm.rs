use super::guard::{copy_selected, Guard};
use crate::tools::{fs_tools::{list_files, replace, resolve}, patcher::render_patch, verifier::verify_edits};
use anyhow::{ensure, Context, Result};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::Command};
use tempfile::TempDir;

pub struct Worktree {
    parent: TempDir,
    root: PathBuf,
    path: PathBuf,
    registered: bool,
}

impl Worktree {
    fn git(&self, args: &[&str]) -> Result<()> {
        let out = Command::new("git")
            .current_dir(&self.root)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .arg("-c").arg(format!("core.hooksPath={}", self.parent.path().join("no-hooks").display()))
            .args(args).arg(&self.path).output().context("Se requiere Git para /swarm")?;
        ensure!(out.status.success(), "Git: {}", String::from_utf8_lossy(&out.stderr));
        Ok(())
    }

    pub fn new(root: &Path) -> Result<Self> {
        Self::validate_root(root)?;
        Self::create(root, &list_files(root)?)
    }

    fn validate_root(root: &Path) -> Result<()> {
        let repo = git2::Repository::open(root).context("Abre /swarm desde la raíz de un repositorio Git")?;
        ensure!(repo.workdir().context("Se requiere un directorio de trabajo")?.canonicalize()? == root.canonicalize()?,
            "Ejecuta /swarm desde la raíz de Git");
        repo.head()?.peel_to_commit().context("Se requiere un commit inicial")?;
        Ok(())
    }

    /// Linked worktrees share Git's object database. Writable files and indices
    /// are private to each candidate, including edits that are not in HEAD.
    pub async fn prepare(root: &Path, count: usize) -> Result<Vec<Self>> {
        ensure!((2..=3).contains(&count), "Se requieren dos o tres estrategias");
        let project = root.to_path_buf();
        let paths = tokio::task::spawn_blocking(move || -> Result<_> {
            Self::validate_root(&project)?;
            list_files(&project)
        }).await??;
        let paths = std::sync::Arc::new(paths);
        let launch = || {
            let root = root.to_path_buf();
            let paths = paths.clone();
            tokio::task::spawn_blocking(move || Self::create(&root, &paths))
        };
        // Wait for every worker even on failure, so all registered trees get dropped.
        let third = async { if count == 3 { Some(launch().await) } else { None } };
        let (first, second, last) = tokio::join!(launch(), launch(), third);
        let mut trees = vec![first??, second??];
        if let Some(tree) = last { trees.push(tree??); }
        Ok(trees)
    }

    fn create(root: &Path, files: &[PathBuf]) -> Result<Self> {
        let parent = tempfile::Builder::new().prefix("onyx-swarm-").tempdir()?;
        let path = parent.path().join(format!("candidate-{:016x}", rand::random::<u64>()));
        let mut tree = Self { parent, root: root.into(), path, registered: false };
        // A detached HEAD plus the current files preserves staged and uncommitted edits.
        tree.git(&["worktree", "add", "--detach", "--no-checkout"])?;
        tree.registered = true;
        copy_selected(root, &tree.path, files)?;
        Ok(tree)
    }

    fn remove(&mut self) -> Result<()> {
        if self.registered {
            self.git(&["worktree", "remove", "--force"])?;
            self.registered = false;
        }
        Ok(())
    }

    pub async fn evaluate(mut self, edits: &[(String, String)], guards: &[Guard]) -> Result<Candidate> {
        let result = evaluate(&self.path, edits, guards).await;
        self.remove().context("No se pudo retirar el worktree temporal")?;
        result
    }
}

#[cfg(test)]
mod performance_safety {
    use super::*;
    #[test]
    fn workers_share_objects_but_not_editable_files() -> Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let repo = git2::Repository::init(root)?;
        let sig = git2::Signature::now("Onyx", "bench@example.invalid")?;
        let entry = Path::new("lib.rs");
        fs::write(root.join(entry), "fn committed() {}")?;
        let mut index = repo.index()?;
        index.add_path(entry)?;
        index.write()?;
        let commit = repo.commit(Some("HEAD"), &sig, &sig, "initial", &repo.find_tree(index.write_tree()?)?, &[])?;
        fs::write(root.join(entry), "fn edited() {}")?;
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let trees = runtime.block_on(Worktree::prepare(root, 2))?;
        for tree in &trees {
            let linked = git2::Repository::open(&tree.path)?;
            assert_eq!(linked.head()?.target(), Some(commit));
            assert_eq!(fs::read_to_string(tree.path.join(entry))?, "fn edited() {}");
        }
        fs::write(trees[0].path.join(entry), "fn private_edit() {}")?;
        assert_eq!(fs::read_to_string(trees[1].path.join(entry))?, "fn edited() {}");
        assert_eq!(fs::read_to_string(root.join(entry))?, "fn edited() {}");
        drop(trees);
        assert_eq!(repo.worktrees()?.len(), 0);
        Ok(())
    }
}

impl Drop for Worktree {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

pub struct Candidate {
    pub changes: BTreeMap<String, (String, String)>,
    pub lines: usize,
}

async fn evaluate(root: &Path, edits: &[(String, String)], guards: &[Guard]) -> Result<Candidate> {
    let mut changes = BTreeMap::new();
    for (name, patch) in edits {
        let path = Path::new(name);
        let file = resolve(root, path)?;
        let old = fs::read_to_string(&file)?;
        let new = render_patch(path, &old, patch)?;
        replace(&file, old.as_bytes(), new.as_bytes())?;
        changes.entry(name.clone()).or_insert((old, String::new())).1 = new;
    }
    ensure!(!changes.is_empty(), "La propuesta no incluye cambios");
    let report = verify_edits(root, changes.keys()).await?;
    ensure!(report.passed, "{}", crate::harness::context_manager::compress_logs(&report.output));
    for guard in guards {
        if changes.keys().any(|name| Path::new(name) == guard.path) {
            guard.check(root).await?;
        }
    }
    let mut lines = 0;
    for (path, (old, new)) in &changes {
        ensure!(fs::read_to_string(resolve(root, Path::new(path))?)? == *new, "Cambios durante la prueba");
        lines += similar::TextDiff::from_lines(old, new).iter_all_changes()
            .filter(|c| c.tag() != similar::ChangeTag::Equal).count();
    }
    ensure!(lines > 0, "Propuesta sin diferencias");
    Ok(Candidate { changes, lines })
}
