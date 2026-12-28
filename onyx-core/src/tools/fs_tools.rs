use anyhow::{ensure, Context, Result};
use ignore::WalkBuilder;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub const LIMIT: u64 = 2 * 1024 * 1024;

pub(crate) fn allowed_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    !matches!(
            name.as_str(),
            ".git"
                | ".forge-harness"
                | ".OnyxHarness"
                | ".onyx-marks"
                | "memory.db"
                | ".harness"
                | "target"
                | "node_modules"
                | ".venv"
                | "__pycache__"
                | ".ssh"
                | ".aws"
                | "pro.bundle"
                | ".npmrc"
                | ".pypirc"
                | "id_rsa"
                | "id_ed25519"
        ) && !name.starts_with(".env")
            && !name.ends_with(".pem")
            && !name.ends_with(".bundle")
            && !name.ends_with(".key")
}

pub fn list_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| {
            e.depth() == 0 || allowed_name(e.file_name())
        })
        .build();
    for entry in walker {
        let entry = entry?;
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            files.push(entry.path().strip_prefix(root)?.to_owned());
        }
    }
    files.sort();
    Ok(files)
}

pub fn resolve(root: &Path, path: &Path) -> Result<PathBuf> {
    ensure!(
        path.components().all(|c| matches!(c, Component::Normal(_)))
            && !path.to_string_lossy().contains(':')
            && list_files(root)?.binary_search(&path.to_owned()).is_ok(),
        "Ruta excluida o ajena al proyecto"
    );
    let file = root.join(path);
    ensure!(
        file.canonicalize()?.starts_with(root.canonicalize()?) && file.metadata()?.len() <= LIMIT,
        "Archivo fuera del proyecto o mayor de 2 MiB"
    );
    Ok(file)
}

pub fn read_file_lines(root: &Path, path: &Path, start: usize, end: usize) -> Result<String> {
    ensure!(
        start > 0 && end >= start && end - start < 500,
        "Usa un intervalo de 1 a 500 líneas"
    );
    let text = fs::read_to_string(resolve(root, path)?)?;
    ensure!(!text.contains('\0'), "Archivo binario");
    let result = text
        .lines()
        .skip(start - 1)
        .take(end - start + 1)
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(result.len() <= 64000, "Reduce el intervalo");
    Ok(result)
}

pub fn grep_search(root: &Path, query: &str) -> Result<String> {
    ensure!(!query.is_empty(), "Indica el texto que buscas");
    let mut hits = Vec::new();
    for path in list_files(root)? {
        let file = root.join(&path);
        if file.metadata()?.len() > LIMIT {
            continue;
        }
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        if text.contains('\0') {
            continue;
        }
        for (i, line) in text.lines().enumerate().filter(|(_, l)| l.contains(query)) {
            hits.push(format!(
                "{}:{}: {}",
                path.display(),
                i + 1,
                line.chars().take(240).collect::<String>()
            ));
            if hits.len() == 100 {
                return Ok(hits.join("\n"));
            }
        }
    }
    Ok(hits.join("\n"))
}

pub fn replace(file: &Path, expected: &[u8], data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut temp = tempfile::NamedTempFile::new_in(file.parent().context("Ruta inválida")?)?;
    temp.write_all(data)?;
    temp.as_file()
        .set_permissions(file.metadata()?.permissions())?;
    temp.as_file().sync_all()?;
    ensure!(
        fs::read(file)? == expected,
        "El archivo cambió externamente"
    );
    temp.persist(file)?;
    Ok(())
}
