use super::fs_tools::{allowed_name, LIMIT};
use anyhow::{ensure, Result};
use ignore::{WalkBuilder, WalkState};
use serde::Serialize;
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

const CAP: usize = 150;

#[derive(Default, Serialize)]
pub struct Results {
    hits: Vec<Hit>,
    more: bool,
    errors: usize,
}

#[derive(Serialize)]
struct Hit {
    path: String,
    line: usize,
    preview: String,
    context: String,
    start: usize,
}

fn permitted(name: &std::ffi::OsStr) -> bool {
    let lower = name.to_string_lossy().to_ascii_lowercase();
    allowed_name(name)
        && lower != ".onyxharness"
        && !lower.contains("credential")
        && !lower.contains("secret")
        && !lower.ends_with(".pfx")
        && !lower.ends_with(".p12")
        && !matches!(
            lower.as_str(),
            ".netrc" | ".git-credentials" | "id_dsa" | "id_ecdsa"
        )
}

pub fn search(root: &Path, query: &str, generation: &AtomicU64, id: u64) -> Result<Results> {
    ensure!(
        !query.trim().is_empty() && query.len() <= 512,
        "Consulta inválida"
    );
    let root = root.canonicalize()?;
    let results = Mutex::new(Results::default());
    let cancelled = || generation.load(Ordering::Relaxed) != id;
    WalkBuilder::new(&root)
        .hidden(false)
        .require_git(false)
        .follow_links(false)
        .threads(4)
        .filter_entry(|e| e.depth() == 0 || permitted(e.file_name()))
        .build_parallel()
        .run(|| {
            Box::new(|entry| {
                if cancelled() {
                    return WalkState::Quit;
                }
                let unreadable = || {
                    results.lock().unwrap().errors += 1;
                    WalkState::Continue
                };
                let Ok(entry) = entry else {
                    return unreadable();
                };
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if entry
                        .metadata()
                        .is_ok_and(|m| m.file_attributes() & 0x400 != 0)
                    {
                        return WalkState::Skip;
                    }
                }
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    return WalkState::Continue;
                }
                let file = entry.path();
                let Ok(meta) = file.metadata() else {
                    return unreadable();
                };
                if meta.len() > LIMIT || !file.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
                    return WalkState::Continue;
                }
                let Ok(bytes) = fs::read(file) else {
                    return unreadable();
                };
                let Ok(text) = std::str::from_utf8(&bytes) else {
                    return WalkState::Continue;
                };
                if text.contains('\0') {
                    return WalkState::Continue;
                }
                let lines: Vec<_> = text.lines().collect();
                for (i, line) in lines.iter().enumerate() {
                    if cancelled() {
                        return WalkState::Quit;
                    }
                    let Some(offset) = line.find(query) else {
                        continue;
                    };
                    let mut out = results.lock().unwrap();
                    if out.hits.len() == CAP {
                        out.more = true;
                        return WalkState::Quit;
                    }
                    let start = i.saturating_sub(2);
                    let preview = line[..offset]
                        .chars()
                        .rev()
                        .take(72)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .chain(line[offset..].chars().take(query.chars().count() + 120))
                        .collect::<String>();
                    let context = lines[start..(i + 3).min(lines.len())]
                        .iter()
                        .enumerate()
                        .map(|(n, l)| {
                            format!(
                                "{} | {}",
                                start + n + 1,
                                if n + start == i {
                                    preview.clone()
                                } else {
                                    l.chars().take(300).collect()
                                }
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    out.hits.push(Hit {
                        path: file.strip_prefix(&root).unwrap().to_string_lossy().into(),
                        line: i + 1,
                        preview,
                        context,
                        start: start + 1,
                    });
                }
                WalkState::Continue
            })
        });
    let mut out = results.into_inner().unwrap();
    out.hits
        .sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    Ok(out)
}

#[test]
fn filters_limits_and_cancels() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for dir in ["one two", ".git", "node_modules", "target", ".ssh"] {
        fs::create_dir(root.join(dir))?;
        fs::write(root.join(dir).join("a b.txt"), "a\nfind me\nb")?;
    }
    fs::write(root.join(".env.local"), "find me")?;
    fs::write(root.join("binary"), "find me\0")?;
    let epoch = AtomicU64::new(3);
    assert!(search(root, "find me", &epoch, 2)?.hits.is_empty());
    let result = search(root, "find me", &epoch, 3)?;
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].line, 2);
    assert_eq!(result.hits[0].context, "1 | a\n2 | find me\n3 | b");
    fs::write(root.join("lots"), "find me\n".repeat(200))?;
    let result = search(root, "find me", &epoch, 3)?;
    assert!(result.more && result.hits.len() == CAP);
    Ok(())
}
