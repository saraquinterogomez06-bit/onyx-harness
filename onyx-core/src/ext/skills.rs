use crate::config::save;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
struct Metadata {
    #[serde(flatten)]
    extra: BTreeMap<String, serde_yaml::Value>,
    name: String,
    description: String,
    #[serde(default)]
    triggers: Vec<String>,
    #[serde(default = "enabled")]
    enabled: bool,
}

fn enabled() -> bool {
    true
}

pub struct Skill {
    meta: Metadata,
    body: String,
    file: PathBuf,
    local: bool,
}

impl Skill {
    fn parse(source: &str, file: PathBuf, local: bool) -> Result<Self> {
        ensure!(
            source.len() <= 131072 && !source.contains('\0'),
            "Skill binaria o mayor de 128 KiB"
        );
        let text = source.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (header, body) = text
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .context("Falta frontmatter YAML")?;
        let meta: Metadata = serde_yaml::from_str(header).context("Frontmatter inválido")?;
        ensure!(
            !meta.name.is_empty()
                && meta.name.len() <= 64
                && meta
                    .name
                    .chars()
                    .all(|c| c.is_alphanumeric() || "-_".contains(c)),
            "Nombre de skill inválido"
        );
        ensure!(
            !meta.description.trim().is_empty()
                && meta.description.len() <= 512
                && !meta.description.chars().any(char::is_control),
            "Descripción inválida"
        );
        ensure!(
            meta.triggers.iter().all(|s| !s.trim().is_empty()) && !body.trim().is_empty(),
            "Contenido o trigger vacío"
        );
        Ok(Self {
            meta,
            body: body.into(),
            file,
            local,
        })
    }

    fn document(&self) -> Result<String> {
        Ok(format!(
            "---\n{}---\n{}",
            serde_yaml::to_string(&self.meta)?,
            self.body
        ))
    }
    pub fn name(&self) -> &str {
        &self.meta.name
    }
    pub fn label(&self) -> String {
        format!(
            "{} · {} · {}",
            self.meta.name,
            if self.local { "proyecto" } else { "global" },
            self.meta.description
        )
    }
    pub fn active(&self) -> bool {
        self.meta.enabled
    }
}

#[derive(Default)]
pub struct Skills {
    entries: Vec<Skill>,
    dir: PathBuf,
    pub errors: Vec<String>,
}

impl Skills {
    pub fn scan(home: &Path, root: &Path) -> Result<Self> {
        let dir = home.join("skills");
        fs::create_dir_all(&dir)?;
        let mut skills = Self {
            dir: dir.clone(),
            ..Self::default()
        };
        for (folder, local) in [(dir, false), (root.join(".harness/skills"), true)] {
            if !folder.exists() {
                continue;
            }
            if local && !folder.canonicalize()?.starts_with(root.canonicalize()?) {
                continue;
            }
            for entry in fs::read_dir(folder)? {
                let entry = entry?;
                let path = entry.path();
                if !entry.file_type()?.is_file() || path.extension().is_none_or(|e| e != "md") {
                    continue;
                }
                let read = || -> Result<Skill> {
                    ensure!(
                        entry.metadata()?.len() <= 131072,
                        "Archivo demasiado grande"
                    );
                    Skill::parse(&fs::read_to_string(&path)?, path.clone(), local)
                };
                match read() {
                    Ok(skill) => skills.entries.push(skill),
                    Err(e) => skills.errors.push(format!("{} · {e}", path.display())),
                }
            }
        }
        skills.entries.sort_by(|a, b| {
            (&a.meta.name, a.local, &a.file).cmp(&(&b.meta.name, b.local, &b.file))
        });
        Ok(skills)
    }
    pub fn list(&self) -> impl Iterator<Item = &Skill> {
        self.entries.iter()
    }

    fn active(&self) -> BTreeMap<&str, &Skill> {
        self.entries
            .iter()
            .filter(|s| s.active())
            .map(|s| (s.meta.name.as_str(), s))
            .collect()
    }
    pub fn catalog(&self) -> String {
        self.active()
            .values()
            .map(|s| format!("{} · {}", s.meta.name, s.meta.description))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn load_skill(&self, name: &str) -> Result<String> {
        Ok(self
            .active()
            .get(name)
            .context("Skill desactivada o inexistente")?
            .body
            .clone())
    }
    pub fn matching(&self, goal: &str) -> BTreeMap<String, String> {
        let goal = goal.to_lowercase();
        self.active()
            .into_iter()
            .filter(|(_, s)| {
                s.meta
                    .triggers
                    .iter()
                    .any(|t| goal.contains(&t.to_lowercase()))
            })
            .map(|(n, s)| (n.to_owned(), s.body.clone()))
            .collect()
    }
    pub fn create_or_import_skill(&mut self, source: &str, fallback: &str) -> Result<String> {
        let text = source.trim_start_matches('\u{feff}');
        let mut skill = if text.starts_with("---") {
            Skill::parse(text, PathBuf::new(), false)?
        } else {
            let name = fallback
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .take(48)
                .collect::<String>();
            let desc = text
                .lines()
                .map(|l| l.trim().trim_start_matches('#').trim())
                .find(|s| !s.is_empty())
                .context("Documento vacío")?;
            let meta = Metadata {
                name: name.clone(),
                description: desc.chars().take(120).collect(),
                triggers: if fallback.starts_with("tarea-") {
                    vec![name, desc.chars().take(80).collect()]
                } else {
                    vec![name]
                },
                enabled: true,
                extra: Default::default(),
            };
            Skill::parse(
                &format!("---\n{}---\n{text}", serde_yaml::to_string(&meta)?),
                PathBuf::new(),
                false,
            )?
        };
        let name = skill.meta.name.clone();
        ensure!(
            !self
                .entries
                .iter()
                .any(|s| s.meta.name.eq_ignore_ascii_case(&name)),
            "Ya existe la skill {name}"
        );
        skill.file = self.dir.join(format!("{name}.md"));
        let doc = skill.document()?;
        Skill::parse(&doc, skill.file.clone(), false)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir)?;
        std::io::Write::write_all(&mut tmp, doc.as_bytes())?;
        tmp.persist_noclobber(&skill.file)
            .context("El archivo ya existe o no se puede escribir")?;
        self.entries.push(skill);
        Ok(name)
    }

    pub fn change(&mut self, index: usize, remove: bool) -> Result<()> {
        let skill = self.entries.get(index).context("Skill inexistente")?;
        let old = Self::read_current(skill)?;
        if remove {
            fs::remove_file(&skill.file)?;
            self.entries.remove(index);
        } else {
            let mut changed = old;
            changed.meta.enabled = !changed.meta.enabled;
            let file = changed
                .file
                .file_name()
                .and_then(|s| s.to_str())
                .context("Ruta inválida")?;
            save(
                changed.file.parent().unwrap(),
                file,
                changed.document()?.as_bytes(),
            )?;
            self.entries[index] = changed;
        }
        Ok(())
    }

    fn read_current(skill: &Skill) -> Result<Skill> {
        ensure!(
            skill.file.symlink_metadata()?.is_file(),
            "Ruta de skill modificada"
        );
        let current = Skill::parse(
            &fs::read_to_string(&skill.file)?,
            skill.file.clone(),
            skill.local,
        )?;
        ensure!(
            current.document()? == skill.document()?,
            "Skill modificada. Abre de nuevo /skills"
        );
        Ok(current)
    }
}

#[derive(Deserialize)]
pub(super) struct Recipe {
    pub id: String,
    pub name: String,
    pub description: String,
    pub body: String,
}

fn gallery() -> &'static [Recipe] {
    static SKILLS: std::sync::OnceLock<Vec<Recipe>> = std::sync::OnceLock::new();
    SKILLS.get_or_init(|| serde_json::from_str(include_str!("../../../src/skills.json"))
        .expect("Catálogo de skills inválido"))
}

impl Skills {
    pub(super) fn lookup(&self, id: &str) -> Result<&'static Recipe> {
        let item = gallery().iter().find(|item| item.id == id).context("Skill fuera del catálogo")?;
        ensure!(!self.list().any(|s| s.name().eq_ignore_ascii_case(id)), "Skill ya instalada");
        Ok(item)
    }

    pub(super) fn install(&mut self, id: &str) -> Result<String> {
        let item = self.lookup(id)?;
        let meta = Metadata {
            name: item.id.clone(),
            description: item.description.clone(),
            triggers: vec![item.id.clone(),item.name.clone()],
            enabled: true,
            extra: Default::default(),
        };
        let markdown = format!("---\n{}---\n{}",serde_yaml::to_string(&meta)?,item.body);
        self.create_or_import_skill(&markdown, id)
    }

    pub(super) fn recommendations(&self, goal: &str) -> String {
        let words = |s: &str| s.to_lowercase().split(|c:char| !c.is_alphanumeric())
            .filter(|w| w.len()>2 && !matches!(*w,"para"|"con"|"las"|"los"|"que"|"del"|"una"|"the"|"and"|"por"|"sin"))
            .map(str::to_owned).collect::<std::collections::BTreeSet<_>>();
        let query = words(goal);
        let mut matches = Vec::new();
        for entry in gallery() {
            let score = words(&entry.name).intersection(&query).count()*3
                + words(&entry.description).intersection(&query).count();
            if score >= 3 && self.lookup(&entry.id).is_ok() {
                matches.push((std::cmp::Reverse(score), &entry.id, &entry.description));
            }
        }
        matches.sort();
        matches.into_iter().take(6).map(|(_,id,desc)|format!("{id}: {desc}")).collect::<Vec<_>>().join("\n")
    }
}

#[test]
fn catalog_installs_valid_markdown_without_overwrites() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut store = Skills::scan(dir.path(), dir.path())?;
    assert!(gallery().len() >= 200);
    assert!(store.recommendations("React renders").contains("react"));
    assert!(store.install("../x").is_err());
    let mut bodies = std::collections::BTreeSet::new();
    for item in gallery() {
        assert!(bodies.insert(&item.body));
        store.install(&item.id)?;
        assert!(store.install(&item.id).is_err());
    }
    let store = Skills::scan(dir.path(),dir.path())?;
    assert!(store.errors.is_empty());
    for item in gallery() {
        assert_eq!(store.load_skill(&item.id)?.trim(),item.body.trim());
    }
    Ok(())
}
