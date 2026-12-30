use super::fs_tools::{allowed_name, resolve, LIMIT};
use crate::{ext::{confirm, Events}, git::shadow::Shadow};
use anyhow::{ensure, Context, Result};
use std::{
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::{AsyncRead, AsyncReadExt}, process::Command, time::timeout};

fn check_part(part: &std::ffi::OsStr) -> Result<()> {
    let name = part.to_str().context("Ruta no representable en UTF-8")?;
    ensure!(allowed_name(part) && !name.contains(':') && !name.ends_with([' ', '.'])
        && !name.chars().any(|c| c.is_control()), "Ruta protegida o inválida: {name}");
    #[cfg(windows)]
    {
        let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        ensure!(!matches!(stem.as_str(), "NUL"|"PRN"|"CON"|"AUX"|"CONIN$"|"CONOUT$")
            && !(stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit()), "Nombre reservado por Windows");
    }
    Ok(())
}

// Resolve the existing prefix before authorizing a destination that may not exist yet.
pub fn expand(root: &Path, path: &str) -> Result<PathBuf> {
    ensure!(!path.trim().is_empty() && !path.contains('\0'), "Falta la ruta");
    let requested = Path::new(path);
    let absolute = if let Ok(tail) = requested.strip_prefix("~") {
        std::env::var_os("USERPROFILE").filter(|s| cfg!(windows) && !s.is_empty())
            .map(PathBuf::from).or_else(dirs::home_dir)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .context("Carpeta personal desconocida")?.join(tail)
    } else if requested.is_absolute() {
        requested.to_owned()
    } else {
        ensure!(requested.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
            "Usa una ruta absoluta o relativa sin ..");
        root.join(requested)
    };
    ensure!(absolute.is_absolute(), "La ruta debe incluir la unidad");
    let mut existing = PathBuf::new();
    let mut pending = Vec::<OsString>::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => anyhow::bail!("Usa una ruta sin .."),
            Component::Normal(part) => {
                check_part(part)?;
                if !pending.is_empty() { pending.push(part.into()); continue; }
                let candidate = existing.join(part);
                match fs::symlink_metadata(&candidate) {
                    Ok(meta) => {
                        ensure!(!meta.file_type().is_symlink(), "Enlace simbólico rechazado: {}", candidate.display());
                        #[cfg(windows)]
                        {
                            use std::os::windows::fs::MetadataExt;
                            ensure!(meta.file_attributes() & 0x400 == 0, "Punto de reanálisis: {}", candidate.display());
                        }
                        existing = candidate;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => pending.push(part.into()),
                    Err(e) => return Err(e.into()),
                }
            }
            _ => existing.push(component.as_os_str()),
        }
    }
    let mut full = existing.canonicalize()?;
    for name in pending { full.push(name); }
    Ok(full)
}

pub fn new_destination(root: &Path, relative: &Path) -> Result<PathBuf> {
    ensure!(!relative.as_os_str().is_empty(), "Falta el nombre de archivo");
    for component in relative.components() {
        let Component::Normal(name) = component else { anyhow::bail!("Ruta de creación inválida") };
        check_part(name)?;
    }
    let root = root.canonicalize()?;
    let file = root.join(relative);
    let parent = file.parent().context("Falta carpeta de destino")?;
    ensure!(expand(&root, parent.to_str().context("Ruta no válida")?)? == parent,
        "La carpeta cambió o contiene enlaces");
    fs::create_dir_all(parent)?;
    ensure!(parent.canonicalize()? == parent && !file.try_exists()?, "El destino cambió");
    Ok(file)
}

pub async fn directory(root: &Path, path: &str, events: &Events, ask: bool) -> Result<PathBuf> {
    let dir = expand(root, path)?;
    ensure!(dir.parent().is_some(), "Elige un proyecto, no la raíz del disco");
    if ask || !dir.starts_with(root.canonicalize()?) {
        confirm(events, format!("Cambiar de proyecto y permitir lectura y escritura en esta carpeta:\n{}\nSe creará si no existe.", dir.display())).await?;
    }
    fs::create_dir_all(&dir)?;
    ensure!(dir.canonicalize()? == dir, "Cambió la ruta del proyecto");
    Ok(dir)
}

pub fn write_file(root: &Path, shadow: &mut Shadow, path: &Path, content: &str) -> Result<()> {
    ensure!(content.len() <= LIMIT as usize, "Archivo superior a 2 MiB");
    super::static_files::validate(path, content)?;
    if root.join(path).try_exists()? {
        let file = resolve(root, path)?;
        let before = fs::read_to_string(file)?;
        if before != content { shadow.write(path, before.as_bytes(), content.as_bytes())?; }
    } else {
        shadow.create(path, content.as_bytes())?;
    }
    Ok(())
}

fn read_only(cmd: &str) -> bool {
    if cfg!(windows) { matches!(cmd.to_ascii_lowercase().as_str(), "dir" | "dir /b" | "cd" | "ver") }
    else { matches!(cmd, "pwd" | "ls" | "ls -la") }
}

async fn drain(mut stream: impl AsyncRead + Unpin) -> Result<String> {
    let mut buffer = [0; 8192];
    let mut output = Vec::new();
    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 { break; }
        output.extend_from_slice(&buffer[..n.min(65536 - output.len())]);
    }
    Ok(String::from_utf8_lossy(&output).into_owned())
}

pub async fn run_command(root: &Path, cmd: &str, cwd: &str, events: &Events) -> Result<String> {
    command_with_mode(root, cmd, cwd, events, false).await
}

pub async fn command_with_mode(root: &Path, cmd: &str, cwd: &str, events: &Events, ask: bool) -> Result<String> {
    let dir = expand(root, cwd)?;
    ensure!(dir.is_dir(), "El directorio no existe: {}", dir.display());
    let cmd = cmd.trim();
    ensure!(!cmd.is_empty() && !cmd.contains('\0') && cmd.len() <= 16384, "Comando inválido");
    if ask || !read_only(cmd) || !dir.starts_with(root.canonicalize()?) {
        confirm(events, format!("Ejecutar con tus permisos. Puede modificar o borrar archivos y acceder a la red. Deshacer no cubre los efectos del comando.\nCarpeta: {}\nComando:\n{cmd}", dir.display())).await?;
    }
    execute(&dir, cmd).await
}

pub(crate) async fn execute(dir: &Path, cmd: &str) -> Result<String> {
    #[cfg(windows)]
    let mut process = {
        use std::os::windows::process::CommandExt;
        let mut shell = std::process::Command::new("cmd.exe");
        shell.args(["/D", "/S", "/C"]).raw_arg(format!("\"{cmd}\"")).creation_flags(0x08000000);
        Command::from(shell)
    };
    #[cfg(not(windows))]
    let mut process = {
        let mut shell = Command::new("/bin/sh");
        shell.arg("-c").arg(cmd);
        shell
    };
    process.current_dir(&dir).kill_on_drop(true).stdin(Stdio::null())
        .stdout(Stdio::piped()).stderr(Stdio::piped());
    for name in ["OPENAI_API_KEY","ANTHROPIC_API_KEY","GEMINI_API_KEY","OPENROUTER_API_KEY"] {
        process.env_remove(name);
    }
    let mut child = process.spawn()?;
    #[cfg(windows)]
    let _tree = child.id().map(super::process_tree::ProcessTree::attach).transpose()?;
    let stdout = child.stdout.take().context("Falta stdout")?;
    let stderr = child.stderr.take().context("Falta stderr")?;
    let (status, out, err) = timeout(Duration::from_secs(120), async {
        tokio::try_join!(async { Ok::<_,anyhow::Error>(child.wait().await?) }, drain(stdout), drain(stderr))
    }).await.context("El comando superó los 120 segundos")??;
    Ok(serde_json::json!({"success":status.success(),"exit_code":status.code(),
        "cwd":dir,"stdout":out.chars().take(4000).collect::<String>(),
        "stderr":err.chars().take(2000).collect::<String>()}).to_string())
}

pub(crate) fn risky_write(path: &Path, content: &str) -> bool {
    let path = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or("");
    let ext = name.rsplit('.').next().unwrap_or("");
    let data = content.to_ascii_lowercase();
    path.split('/').any(|p| matches!(p, ".github"|".vscode"|".cargo"|".gitlab"|".husky"|".config"|".ssh"|".git"))
        || name.starts_with(".env") || name.contains("credential") || name.contains("secret")
        || matches!(name, "build.rs"|"makefile"|"cargo.toml"|"package.json"|"dockerfile"|".gitconfig"|"authorized_keys"|"config.toml")
        || matches!(ext, "exe"|"dll"|"cmd"|"bat"|"ps1"|"vbs"|"sh"|"msi"|"pem"|"key"|"reg"|"lnk")
        || ["rm -rf","remove-item ","format c:","powershell -enc","drop table ",
            "git reset --hard","process.env.","document.cookie","private key-----","chmod 777"]
            .iter().any(|needle| data.contains(needle))
}

#[cfg(test)]
mod approval_tests {
    use super::*;
    #[test]
    fn auto_flags_dangerous_changes() {
        assert!(!risky_write(Path::new("web/index.html"), "<h1>Hola</h1>"));
        assert!(risky_write(Path::new(".github/workflows/build.yml"), "jobs:"));
        assert!(risky_write(Path::new("src/start.ts"), "process.env.TOKEN"));
        assert!(!read_only("dir && del demo"));
        assert!(!read_only("curl https://example.com"));
    }

    #[tokio::test]
    async fn strict_blocks_even_a_read_only_command() -> Result<()> {
        let root = tempfile::tempdir_in(std::env::current_dir()?)?;
        let (events, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let cmd = if cfg!(windows) { "dir" } else { "pwd" };
        let request = command_with_mode(root.path(), cmd, ".", &events, true);
        let deny = async {
            let Some(crate::harness::engine::HarnessEvent::Dialog(dialog)) = rx.recv().await else { panic!("Falta el diálogo") };
            let _ = dialog.send.send(crate::ext::Choice::Cancel);
        };
        let (result, _) = tokio::join!(request, deny);
        assert!(result.is_err());
        Ok(())
    }
}
