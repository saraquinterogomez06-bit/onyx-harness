use super::fs_tools::{resolve, LIMIT};
use crate::{git::shadow::Shadow};
use anyhow::{ensure, Context, Result};
use similar::TextDiff;
use std::{fs, path::Path};

fn matches_line(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    if a == b {
        return true;
    }
    if a.len() > 4096 || b.len() > 4096 {
        return false;
    }
    if a.chars()
        .filter(|c| !c.is_whitespace())
        .ne(b.chars().filter(|c| !c.is_whitespace()))
    {
        return false;
    }
    let mut quote = None;
    let mut escaped = false;
    for change in TextDiff::from_chars(a, b).iter_all_changes() {
        for c in change.value().chars() {
            if change.tag() != similar::ChangeTag::Equal {
                if quote.is_some() || !c.is_whitespace() {
                    return false;
                }
            } else if escaped {
                escaped = false
            } else if c == '\\' {
                escaped = true
            } else if quote == Some(c) {
                quote = None
            } else if quote.is_none() && matches!(c, '\'' | '"' | '\u{60}') {
                quote = Some(c)
            }
        }
    }
    true
}

fn indent(s: &str) -> &str {
    &s[..s.len() - s.trim_start().len()]
}

fn edit(lines: &mut Vec<String>, search: &[&str], replacement: &[&str]) -> Result<()> {
    ensure!(
        !search.is_empty() && search.iter().any(|s| !s.trim().is_empty()),
        "SEARCH vacío"
    );

    let mut found = None;
    for (pos, window) in lines.windows(search.len()).enumerate() {
        if window.iter().zip(search).all(|(a, b)| matches_line(a, b)) {
            ensure!(found.is_none(), "SEARCH ambiguo. Incluye más contexto");
            found = Some(pos);
        }
    }
    let pos = found.context("SEARCH sin coincidencia única")?;
    let first = search.iter().position(|l| !l.trim().is_empty()).unwrap();
    let actual = indent(&lines[pos + first]).to_owned();
    let base = indent(search[first]);
    let changed = replacement
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else if let Some(rest) = line.strip_prefix(base) {
                format!("{actual}{rest}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>();
    lines.splice(pos..pos + search.len(), changed);
    Ok(())
}

pub fn apply_patch(root: &Path, shadow: &mut Shadow, path: &Path, patch: &str) -> Result<()> {
    let file = resolve(root, path)?;
    let old = fs::read_to_string(&file)?;
    let new = render_patch(path, &old, patch)?;
    shadow.write(path, old.as_bytes(), new.as_bytes())
}

pub fn render_patch(path: &Path, old: &str, patch: &str) -> Result<String> {
    let mut lines = old.lines().map(String::from).collect::<Vec<_>>();
    let mut input = patch.lines();
    let mut count = 0;
    while let Some(header) = input.next() {
        if header.trim().is_empty() {
            continue;
        }
        ensure!(
            header.trim() == "<<<<<<< SEARCH",
            "Se esperaba <<<<<<< SEARCH"
        );
        let mut take = |marker: &str| -> Result<Vec<&str>> {
            let mut section = vec![];
            for line in input.by_ref() {
                if line.trim() == marker {
                    return Ok(section);
                }
                ensure!(
                    !matches!(
                        line.trim(),
                        "<<<<<<< SEARCH" | "=======" | ">>>>>>> REPLACE"
                    ),
                    "Marcador inesperado"
                );
                section.push(line);
            }
            anyhow::bail!("Falta {marker}")
        };
        let search = take("=======")?;
        let replacement = take(">>>>>>> REPLACE")?;
        edit(&mut lines, &search, &replacement)?;
        count += 1;
    }
    let sep = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = lines.join(sep);
    if old.ends_with('\n') && !lines.is_empty() {
        new.push_str(sep);
    }
    ensure!(
        count > 0 && old != new && new.len() <= LIMIT as usize,
        "Parche vacío o demasiado grande"
    );
    super::static_files::validate(path, &new)?;
    Ok(new)
}
