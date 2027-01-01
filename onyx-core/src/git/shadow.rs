use crate::tools::fs_tools::{replace, resolve};
use anyhow::{ensure, Context, Result};
use git2::{ErrorCode, Oid, Repository, Signature};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Shadow {
    root: PathBuf,
    repo: Repository,
    reference: String,
    round: Option<Oid>,
    baseline: Option<BTreeMap<PathBuf, Oid>>,
}

impl Shadow {
    pub fn open(root: &Path, home: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let key = hex::encode(Sha256::digest(root.as_os_str().as_encoded_bytes()));
        let repo = match Repository::discover(&root) {
            Ok(repo) => repo,
            Err(e) if e.code() == ErrorCode::NotFound => {
                let path = home.join("checkpoints").join(&key);
                fs::create_dir_all(&path)?;
                Repository::init_bare(path)?
            }
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            root,
            repo,
            reference: format!("refs/harness/checkpoints/{key}"),
            round: None,
            baseline: None,
        })
    }

    // Pin the editable worktree before scouting. Publish an undo ref only on the first write.
    pub fn begin(root: &Path, home: &Path) -> Result<Self> {
        let mut shadow = Self::open(root, home)?;
        let mut baseline = BTreeMap::new();
        for path in crate::tools::fs_tools::list_files(root)? {
            if crate::context::repo_map::language(&path).is_none() && !crate::tools::static_files::is_static(&path) {
                continue;
            }
            let file = root.join(&path);
            if file.metadata()?.len() > crate::tools::fs_tools::LIMIT {
                continue;
            }
            baseline.insert(path, shadow.repo.blob(&fs::read(file)?)?);
        }
        shadow.baseline = Some(baseline);
        Ok(shadow)
    }

    pub fn rollback(&self) -> Result<usize> {
        if self.round.is_none() {
            return Ok(0);
        }
        self.undo()
    }

    fn tip(&self) -> Result<Option<Oid>> {
        match self.repo.refname_to_id(&self.reference) {
            Ok(id) => Ok(Some(id)),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    // One commit per turn. Its tree keeps the first and last content of each touched file.
    pub fn write(&mut self, path: &Path, old: &[u8], new: &[u8]) -> Result<()> {
        self.record(path, Some(old), new)
    }

    pub fn create(&mut self, path: &Path, new: &[u8]) -> Result<()> {
        self.record(path, None, new)
    }

    fn record(&mut self, path: &Path, original: Option<&[u8]>, new: &[u8]) -> Result<()> {
        let old = original.unwrap_or_default();
        let file = if original.is_some() {
            let file = resolve(&self.root, path)?;
            ensure!(fs::read(&file)? == old, "El archivo cambió");
            file
        } else {
            crate::tools::workspace::new_destination(&self.root, path)?
        };
        let mut tx = self.repo.transaction()?;
        tx.lock_ref(&self.reference)?;
        let tip = self.tip()?;
        ensure!(
            self.round.is_none() || self.round == tip,
            "Otra sesión editó el proyecto"
        );
        let current = tip.map(|id| self.repo.find_commit(id)).transpose()?;
        let same = self.round.is_some();
        let tree = if same {
            Some(current.as_ref().context("Falta checkpoint")?.tree()?)
        } else {
            None
        };
        let mut entries: BTreeMap<PathBuf, usize> = if same {
            serde_json::from_slice(current.as_ref().unwrap().message_bytes())?
        } else {
            BTreeMap::new()
        };
        let mut builder = self.repo.treebuilder(tree.as_ref())?;
        let slot = entries.len();
        let index = *entries.entry(path.into()).or_insert(slot);
        let before = format!("{index}-before");
        let after = format!("{index}-after");
        let previous = builder.get(&after)?.map(|e| e.id());
        if let Some(previous) = previous {
            ensure!(original.is_some(), "El archivo se eliminó durante la ronda");
            ensure!(
                self.repo.find_blob(previous)?.content() == old,
                "Cambios externos durante la ronda"
            );
        } else {
            if let Some(baseline) = self.baseline.as_ref().filter(|_| original.is_some()) {
                ensure!(
                    baseline.get(path) == Some(&Oid::hash_object(git2::ObjectType::Blob, old)?),
                    "El archivo cambió desde el checkpoint"
                );
            }
            builder.insert(before, self.repo.blob(old)?, 0o100644)?;
            if original.is_none() {
                builder.insert(format!("{index}-created"), self.repo.blob(b"new")?, 0o100644)?;
            }
        }
        builder.insert(after, self.repo.blob(new)?, 0o100644)?;
        let tree = self.repo.find_tree(builder.write()?)?;
        let parent = if same {
            current
                .as_ref()
                .and_then(|c| c.parent_ids().next())
                .map(|id| self.repo.find_commit(id))
                .transpose()?
        } else {
            current
        };
        let sig = Signature::now("OnyxHarness", "onyx@localhost")?;
        let parents = parent.iter().collect::<Vec<_>>();
        let id = self.repo.commit(
            None,
            &sig,
            &sig,
            &serde_json::to_string(&entries)?,
            &tree,
            &parents,
        )?;
        tx.set_target(&self.reference, id, None, "checkpoint")?;
        if original.is_some() {
            replace(&file, old, new)?;
        } else {
            create_new(&file, new)?;
            if let Err(error) = resolve(&self.root, path) {
                remove_created(&file, new)?;
                return Err(error);
            }
        }
        if let Err(e) = tx.commit() {
            if original.is_some() { replace(&file, new, old)?; }
            else { remove_created(&file, new)?; }
            return Err(e.into());
        }
        self.round = Some(id);
        Ok(())
    }

    pub fn undo(&self) -> Result<usize> {
        Ok(self.undo_paths()?.len())
    }

    pub fn checkpoint(&self) -> Option<String> {
        self.round.map(|id| id.to_string())
    }

    pub fn changes(&self, checkpoint: &str) -> Result<Vec<(PathBuf, String)>> {
        let id = Oid::from_str(checkpoint)?;
        ensure!(self.tip()? == Some(id), "El checkpoint ya no es el último");
        let commit = self.repo.find_commit(id)?;
        let tree = commit.tree()?;
        let entries: BTreeMap<PathBuf, usize> = serde_json::from_slice(commit.message_bytes())?;
        let mut files = Vec::new();
        for (path, i) in entries {
            resolve(&self.root, &path)?;
            let blob = |suffix: &str| -> Result<String> {
                let entry = tree.get_name(&format!("{i}-{suffix}")).context("Checkpoint incompleto")?;
                Ok(String::from_utf8(self.repo.find_blob(entry.id())?.content().to_vec())?)
            };
            let before = blob("before")?;
            let after = blob("after")?;
            let diff = similar::TextDiff::from_lines(&before, &after)
                .unified_diff().context_radius(3).to_string();
            files.push((path, diff));
        }
        Ok(files)
    }

    pub fn recent(&self) -> Result<Vec<(String, i64, Vec<PathBuf>)>> {
        let mut result = Vec::new();
        let mut cursor = self.tip()?;
        while let Some(id) = cursor {
            let commit = self.repo.find_commit(id)?;
            let entries: BTreeMap<PathBuf, usize> = serde_json::from_slice(commit.message_bytes())?;
            result.push((id.to_string(), commit.time().seconds(), entries.into_keys().collect()));
            if result.len() == 20 { break; }
            cursor = commit.parent_ids().next();
        }
        Ok(result)
    }

    pub fn undo_paths(&self) -> Result<Vec<PathBuf>> {
        self.undo_expected(None)
    }

    pub fn undo_expected(&self, expected: Option<&str>) -> Result<Vec<PathBuf>> {
        let mut tx = self.repo.transaction()?;
        tx.lock_ref(&self.reference)?;
        let id = self.tip()?.context("No hay ediciones que deshacer")?;
        ensure!(
            self.round.is_none() || self.round == Some(id),
            "Otra sesión modificó el checkpoint"
        );
        // A single ID pins the tip. The history picker pins both the tip and
        // the oldest round to undo, so concurrent edits invalidate the request.
        let (expected, target) = match expected {
            Some(pair) => pair.split_once(':').unwrap_or((pair, pair)),
            None => ("", ""),
        };
        ensure!(expected.is_empty() || id.to_string() == expected, "Otra tarea modificó el proyecto");
        let mut commit = self.repo.find_commit(id)?;
        let mut pending = BTreeMap::<PathBuf, (Vec<u8>, Vec<u8>, bool)>::new();
        loop {
            let tree = commit.tree()?;
            let entries: BTreeMap<PathBuf, usize> = serde_json::from_slice(commit.message_bytes())?;
            for (path, i) in entries {
                let blob = |suffix: &str| -> Result<Vec<u8>> {
                    let entry = tree.get_name(&format!("{i}-{suffix}")).context("Checkpoint incompleto")?;
                    Ok(self.repo.find_blob(entry.id())?.content().to_vec())
                };
                let old = blob("before")?;
                let new = blob("after")?;
                let created = tree.get_name(&format!("{i}-created")).is_some();
                if let Some((_, previous, added)) = pending.get_mut(&path) {
                    ensure!(!*added && *previous == new, "Cambios intermedios en {}", path.display());
                    *previous = old;
                    *added = created;
                } else {
                    pending.insert(path, (new, old, created));
                }
            }
            if target.is_empty() || commit.id().to_string() == target { break; }
            commit = commit.parent(0).context("Checkpoint fuera del historial")?;
        }
        let mut changes = Vec::new();
        let mut undone = Vec::new();
        for (path,(new,old,created)) in pending {
            let file = resolve(&self.root, &path)?;
            let actual = fs::read(&file)?;
            if !created && actual == old { continue; }
            ensure!(actual == new, "{} tiene cambios posteriores. Se conserva la ronda", path.display());
            undone.push(path);
            changes.push((file, new, old, created));
        }
        if let Some(parent) = commit.parent_ids().next() {
            tx.set_target(&self.reference, parent, None, "undo")?;
        } else {
            tx.remove(&self.reference)?;
        }
        let mut restored = 0;
        let result = (|| -> Result<()> {
            for (file, new, old, created) in &changes {
                if *created { remove_created(file, new)?; }
                else { replace(file, new, old)?; }
                restored += 1;
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = result {
            for (file, new, old, created) in changes[..restored].iter().rev() {
                if *created { create_new(file, new)?; }
                else { replace(file, old, new)?; }
            }
            return Err(error);
        }
        Ok(undone)
    }
}

fn create_new(file: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut temp = tempfile::NamedTempFile::new_in(file.parent().context("Ruta inválida")?)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(file).map_err(|error| error.error)?;
    Ok(())
}

fn remove_created(file: &Path, expected: &[u8]) -> Result<()> {
    ensure!(fs::read(file)? == expected, "Se conserva el archivo con cambios externos");
    fs::remove_file(file)?;
    Ok(())
}

#[test]
fn restore_history_checks_every_file_before_writing() -> Result<()> {
    let root = tempfile::tempdir()?;
    let home = tempfile::tempdir()?;
    let path = Path::new("one.rs");
    let file = root.path().join(path);
    fs::write(&file,b"a")?;
    let mut first = Shadow::begin(root.path(),home.path())?;
    first.write(path,b"a",b"b")?;
    let mut second = Shadow::begin(root.path(),home.path())?;
    second.write(path,b"b",b"c")?;
    second.create(Path::new("two.rs"),b"two")?;
    let history = second.recent()?;
    assert_eq!(history.len(),2);
    let target = format!("{}:{}",history[0].0,history[1].0);
    fs::write(&file,b"external")?;
    assert!(second.undo_expected(Some(&target)).is_err());
    assert!(root.path().join("two.rs").exists());
    fs::write(&file,b"c")?;
    second.undo_expected(Some(&target))?;
    assert_eq!(fs::read(file)?,b"a");
    assert!(!root.path().join("two.rs").exists());
    assert!(second.recent()?.is_empty());
    Ok(())
}
