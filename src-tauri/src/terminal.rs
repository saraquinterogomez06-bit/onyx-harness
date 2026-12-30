use super::{Desktop, Response};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::hash::BuildHasher;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};
use tauri::{AppHandle, Emitter, State};

static NEXT: AtomicU32 = AtomicU32::new(1);

pub struct Session {
    pub root: PathBuf,
    id: u32,
    input: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    #[cfg(windows)]
    tree: onyx_core::tools::process_tree::ProcessTree,
}

impl Drop for Session {
    fn drop(&mut self) {
        #[cfg(windows)]
        self.tree.terminate();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn dimensions(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(10, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}

// Use the shell's own history and status at the prompt boundary. A fresh marker
// distinguishes this session's frames from ordinary output and prompt text.
fn shell(root: &Path, marker: &str) -> CommandBuilder {
    #[cfg(windows)]
    let mut cmd = {
        let system =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
        let powershell = system.join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let pwsh = PathBuf::from(
            std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into()),
        )
        .join("PowerShell/7/pwsh.exe");
        if pwsh.is_file() || powershell.is_file() {
            let mut cmd = CommandBuilder::new(if pwsh.is_file() { pwsh } else { powershell });
            cmd.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command"]);
            cmd.arg(
                r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$global:onyxId = 0
function global:prompt {
    $ok = $?
    $native = $global:LASTEXITCODE
    $global:LASTEXITCODE = 0
    $h = Get-History -Count 1
    if ($h -and $h.Id -ne $global:onyxId) {
        $global:onyxId = $h.Id
        $code = if ($ok) {0} elseif ($native) {$native} else {1}
        $line = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($h.CommandLine))
        [Console]::WriteLine("$($env:ONYX_FRAME)$code|$line|")
    } elseif (!$h) {
        [Console]::WriteLine("$($env:ONYX_FRAME)0||")
    }
    "PS $($ExecutionContext.SessionState.Path.CurrentLocation)> "
}
"#,
            );
            cmd
        } else {
            // cmd's prompt cannot report ERRORLEVEL. Use an interactive Bash
            // when neither PowerShell executable exists.
            bash()
        }
    };
    #[cfg(not(windows))]
    let mut cmd = bash();
    cmd.cwd(root);
    cmd.env("ONYX_FRAME", marker);
    cmd.env("TERM", "xterm-256color");
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "OPENROUTER_API_KEY",
    ] {
        cmd.env_remove(key);
    }
    cmd
}

fn bash() -> CommandBuilder {
    let mut cmd = CommandBuilder::new("bash");
    cmd.args(["--noprofile", "--norc", "-i"]);
    cmd.env(
        "PROMPT_COMMAND",
        r#"s=$?; printf '%s%s|%s|\n' "$ONYX_FRAME" "$s" "$(fc -ln -1 | base64 | tr -d '\n')""#,
    );
    cmd.env("HISTFILE", "/dev/null");
    cmd
}

fn start(root: PathBuf, size: PtySize) -> Result<(Session, Box<dyn Read + Send>, String), String> {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let marker = format!(
        "__OH{:016x}__",
        std::collections::hash_map::RandomState::new().hash_one(id)
    );
    let pair = native_pty_system()
        .openpty(size)
        .map_err(|e| e.to_string())?;
    let reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let input = pair.master.take_writer().map_err(|e| e.to_string())?;
    let mut child = pair
        .slave
        .spawn_command(shell(&root, &marker))
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let tree = match child
        .process_id()
        .ok_or_else(|| "Falta PID".to_owned())
        .and_then(|pid| {
            onyx_core::tools::process_tree::ProcessTree::attach(pid).map_err(|e| e.to_string())
        }) {
        Ok(tree) => tree,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    Ok((
        Session {
            root,
            id,
            input,
            master: pair.master,
            child,
            #[cfg(windows)]
            tree,
        },
        reader,
        marker,
    ))
}

#[tauri::command]
pub fn open_terminal(
    app: AppHandle,
    state: State<'_, Desktop>,
    workspace: PathBuf,
    cols: u16,
    rows: u16,
    client: String,
) -> Response<(u32, String)> {
    let engine = state.acquire()?;
    if workspace != engine.workspace()
        || !workspace.is_dir()
        || engine.stage() != onyx_core::engine::Stage::Workspace
    {
        return Err("Elige el proyecto activo".into());
    }
    let mut slot = state.tools.terminal.lock().unwrap();
    let (session, mut reader, marker) = start(workspace, dimensions(cols, rows))?;
    let id = session.id;
    *slot = Some(session);
    let tools = state.tools.clone();
    std::thread::spawn(move || {
        let mut buf = [0; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0
                || app
                    .emit_to("main", "pty-data", (&client, id, &buf[..n]))
                    .is_err()
            {
                break;
            }
        }
        let _ = app.emit_to("main", "pty-data", (&client, id, Vec::<u8>::new()));
        let mut slot = tools.terminal.lock().unwrap();
        if slot.as_ref().is_some_and(|p| p.id == id) {
            slot.take();
        }
    });
    Ok((id, marker))
}

#[tauri::command]
pub fn terminal_input(state: State<'_, Desktop>, id: u32, data: String) -> Response<()> {
    let mut slot = state.tools.terminal.lock().unwrap();
    let session = slot
        .as_mut()
        .filter(|s| s.id == id)
        .ok_or("Sesión cerrada")?;
    session
        .input
        .write_all(data.as_bytes())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn resize_terminal(state: State<'_, Desktop>, id: u32, cols: u16, rows: u16) -> Response<()> {
    let slot = state.tools.terminal.lock().unwrap();
    let session = slot
        .as_ref()
        .filter(|s| s.id == id)
        .ok_or("Sesión cerrada")?;
    session
        .master
        .resize(dimensions(cols, rows))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn close_terminal(state: State<'_, Desktop>, id: u32) {
    let mut slot = state.tools.terminal.lock().unwrap();
    if slot.as_ref().is_some_and(|p| p.id == id) {
        slot.take();
    }
}

#[cfg(all(test, windows))]
#[test]
fn interactive_session() {
    use std::{sync::mpsc, time::Duration};
    let temp = tempfile::Builder::new()
        .prefix("project with spaces ")
        .tempdir()
        .unwrap();
    let (mut shell, mut reader, marker) = start(temp.path().into(), dimensions(112, 25)).unwrap();
    // ConPTY asks the terminal for its initial cursor position before it
    // starts the shell. xterm.js sends this reply in the desktop app.
    shell.input.write_all(b"\x1b[1;1R").unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0
                || tx
                    .send(String::from_utf8_lossy(&buf[..n]).to_string())
                    .is_err()
            {
                break;
            }
        }
    });
    let wait = |status: i32| {
        let mut out = String::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(22);
        while !out.contains(&format!("{marker}{status}|")) {
            out.push_str(
                &rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                    .unwrap_or_else(|_| panic!("missing {status}: {out:?}")),
            );
        }
        out
    };
    wait(0);
    for (command, code) in [
        ("Write-Output 'error'", 0),
        ("cmd /c exit 7", 7),
        ("Write-Output 'ok'", 0),
    ] {
        write!(shell.input, "{command}\r").unwrap();
        wait(code);
    }
    shell.master.resize(dimensions(85, 30)).unwrap();
    assert_eq!(shell.master.get_size().unwrap().cols, 85);
    write!(shell.input, "ping -t 127.0.0.1\r").unwrap();
    std::thread::sleep(Duration::from_millis(850));
    shell.input.write_all(&[3]).unwrap();
    write!(shell.input, "Write-Output 'alive'\r").unwrap();
    wait(0);
}
