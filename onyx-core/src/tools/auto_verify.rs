use anyhow::{ensure, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct Check {
    pub dir: PathBuf,
    pub command: &'static str,
}

fn has_build(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .is_some_and(|p| {
            p["scripts"]["build"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
        })
}

pub(crate) fn plan<'a>(
    root: &Path,
    files: impl Iterator<Item = &'a String>,
) -> Result<BTreeSet<Check>> {
    let root = root.canonicalize()?;
    let mut jobs = BTreeSet::new();
    for file in files {
        let path = super::fs_tools::resolve(&root, Path::new(file))?.canonicalize()?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let kind = match path.extension().and_then(|s| s.to_str()) {
            Some("rs") => "rust",
            Some("py" | "pyi") => "python",
            Some("ts" | "js" | "jsx" | "tsx" | "vue" | "css" | "svelte" | "mjs" | "cjs") => "node",
            _ if name == "Cargo.toml" || name == "Cargo.lock" => "rust",
            _ if name == "package.json" || name == "package-lock.json" => "node",
            _ if matches!(&*name, "pyproject.toml" | "pytest.ini" | "requirements.txt") => "python",
            _ => "",
        };
        let mut selected = None;
        for dir in path
            .ancestors()
            .skip(1)
            .take_while(|d| d.starts_with(&root))
        {
            let cargo = dir.join("Cargo.toml").is_file();
            let python = [
                "pyproject.toml",
                "pytest.ini",
                "setup.py",
                "requirements.txt",
                "tests",
            ]
            .iter()
            .any(|p| dir.join(p).exists());
            let node = has_build(dir);
            let command = match kind {
                "rust" if cargo => "cargo check",
                "node" if node => "npm run build",
                "python" if python => "pytest",
                "" if node => "npm run build",
                "" if cargo => "cargo check",
                "" if python => "pytest",
                _ => continue,
            };
            selected = Some(Check {
                dir: dir.into(),
                command,
            });
            break;
        }
        if selected.is_none() && kind == "python" {
            selected = Some(Check {
                dir: root.clone(),
                command: "pytest",
            });
        }
        if let Some(job) = selected {
            jobs.insert(job);
        }
    }
    ensure!(
        !jobs.is_empty(),
        "Auto-Verify: no hay un módulo compatible con Cargo, un script build o pruebas Python."
    );
    Ok(jobs)
}

#[test]
fn nested_mixed_project() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for file in [
        "Cargo.toml",
        "web/a.ts",
        "web/b.ts",
        "api/a.py",
        "api/pytest.ini",
        "src/main.rs",
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, "")?;
    }
    std::fs::write(
        root.join("web/package.json"),
        r#"{"scripts":{"build":"vite build"}}"#,
    )?;
    let paths = ["web/a.ts", "web/b.ts", "api/a.py", "src/main.rs"].map(String::from);
    let jobs = plan(root, paths.iter())?;
    assert_eq!(jobs.len(), 3);
    assert!(jobs
        .iter()
        .any(|j| j.command == "pytest" && j.dir.ends_with("api")));
    assert!(plan(root, paths[..1].iter())?
        .iter()
        .all(|j| j.command == "npm run build"));
    std::fs::write(root.join("web/package.json"), "{}")?;
    assert!(plan(root, paths[..1].iter()).is_err());
    Ok(())
}
