use anyhow::{Context, Result};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

pub struct Verification {
    pub passed: bool,
    pub output: String,
}

pub async fn verify_project(root: &Path) -> Result<String> {
    Ok(verify_status(root).await?.output)
}

fn static_report(result: Result<String>) -> Result<Verification> {
    Ok(match result {
        Ok(output) => Verification { passed: true, output },
        Err(error) => Verification { passed: false, output: format!("{error:#}") },
    })
}

pub async fn verify_edits<'a>(root: &Path, files: impl IntoIterator<Item = &'a String>) -> Result<Verification> {
    let paths: Vec<_> = files.into_iter().map(Path::new).collect();
    if !paths.is_empty() && paths.iter().all(|path| super::static_files::is_static(path)) {
        return static_report(super::static_files::check_files(root, paths));
    }
    verify_status(root).await
}

pub async fn verify_status(root: &Path) -> Result<Verification> {
    verify_with_permissions(root, None).await
}

pub(crate) async fn verify_with_permissions(root: &Path, approval: Option<(&crate::ext::Events, bool)>) -> Result<Verification> {
    let mut jobs = vec![];
    if root.join("Cargo.toml").is_file() {
        jobs.push(("cargo", vec!["check"]))
    }
    if root.join("package.json").is_file() {
        if root.join("node_modules/typescript/bin/tsc").is_file() {
            jobs.push(("node", vec!["node_modules/typescript/bin/tsc", "--noEmit"]));
        } else {
            jobs.push(("tsc", vec!["--noEmit"]))
        }
    }
    if root.join("pyproject.toml").is_file() {
        jobs.push(("ruff", vec!["check", "."]))
    }
    if root.join("go.mod").is_file() {
        jobs.push(("go", vec!["vet", "./..."]))
    }
    if jobs.is_empty() {
        return static_report(super::static_files::check_site(root));
    }
    let mut reports = vec![];
    let mut passed = true;
    for (program, args) in jobs {
        if let Some((events, strict)) = approval {
            if strict || (program == "cargo" && ["build.rs", ".cargo/config.toml", ".cargo/config"].iter().any(|f| root.join(f).exists())) {
                crate::ext::confirm(events, format!("Ejecutar verificación en {}\n{program} {}", root.display(), args.join(" "))).await?;
            }
        }
        let mut name = program;
        let mut output = run(root, name, &args).await;
        if program == "ruff"
            && output.as_ref().is_err_and(|e| {
                e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            })
        {
            if let Some((events, true)) = approval {
                crate::ext::confirm(events, format!("Ejecutar mypy . en {}", root.display())).await?;
            }
            name = "mypy";
            output = run(root, name, &["."]).await;
        }
        let out = output.with_context(|| format!("No se pudo ejecutar {name}"))?;
        passed &= out.status.success();
        reports.push(format!(
            "{name} · {}\n{}{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(Verification {
        passed,
        output: reports.join("\n"),
    })
}

pub(crate) async fn run(root: &Path, name: &str, args: &[&str]) -> Result<std::process::Output> {
    let mut cmd = Command::new(name);
    cmd.current_dir(root)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    for var in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "OPENROUTER_API_KEY",
    ] {
        cmd.env_remove(var);
    }
    Ok(timeout(Duration::from_secs(120), cmd.output())
        .await
        .context("Tiempo de verificación agotado")??)
}
