use crate::tools::fs_tools::{list_files, LIMIT};
use anyhow::{Context, Result};
use std::{fmt::Write, fs, path::Path};
use tree_sitter::{Language, Node, Parser};

pub fn language(path: &Path) -> Option<Language> {
    Some(match path.extension()?.to_str()? {
        "rs" => tree_sitter_rust::LANGUAGE.into(),
        "py" | "pyi" => tree_sitter_python::LANGUAGE.into(),
        "ts" | "mts" | "cts" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "tsx" | "js" | "jsx" => tree_sitter_typescript::LANGUAGE_TSX.into(),
        _ => return None,
    })
}

pub fn syntax(path: &Path, src: &str) -> Result<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser.set_language(&language(path).context("Falta una gramática para esta extensión")?)?;
    parser
        .parse(src, None)
        .context("No se pudo analizar el archivo")
}

#[derive(Default)]
pub struct RepoMap {
    pub text: String,
    pub files: usize,
    pub skipped: usize,
}

impl RepoMap {
    pub fn build(root: &Path) -> Result<Self> {
        static CACHE: std::sync::OnceLock<RepoMapCache> = std::sync::OnceLock::new();
        CACHE.get_or_init(RepoMapCache::default).build(root)
    }
}

// Cache only the symbol outline, never an entire tree or source buffer.
// Keying on bytes and grammar catches same-size edits even with a restored mtime.
type OutlineKey = (std::ffi::OsString, [u8; 32]);
#[derive(Default)]
struct Outlines {
    entries: std::collections::HashMap<OutlineKey, std::sync::Arc<str>>,
    order: std::collections::VecDeque<OutlineKey>,
    bytes: usize,
}

#[derive(Default)]
pub struct RepoMapCache(std::sync::Mutex<Outlines>);

impl RepoMapCache {
    fn outline(&self, path: &Path, source: &str) -> Result<std::sync::Arc<str>> {
        use sha2::{Digest, Sha256};
        let key = (path.extension().unwrap_or_default().to_owned(), Sha256::digest(source.as_bytes()).into());
        if let Some(hit) = self.0.lock().unwrap_or_else(|e| e.into_inner()).entries.get(&key).cloned() {
            return Ok(hit);
        }

        // Parsing and AST traversal run outside the shared lock.
        let tree = syntax(path, source)?;
        let mut text = String::new();
        signatures(tree.root_node(), source, &mut text)?;
        let result: std::sync::Arc<str> = text.into();
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !cache.entries.contains_key(&key) {
            while cache.entries.len() >= 8192 || cache.bytes + result.len() > 32 * 1024 * 1024 {
                let Some(old) = cache.order.pop_front() else { return Ok(result) };
                if let Some(entry) = cache.entries.remove(&old) { cache.bytes -= entry.len(); }
            }
            cache.bytes += result.len();
            cache.order.push_back(key.clone());
            cache.entries.insert(key, result.clone());
        }
        Ok(result)
    }

    pub fn build(&self, root: &Path) -> Result<RepoMap> {
        let files = list_files(root)?
            .into_iter()
            .filter(|p| language(p).is_some() || crate::tools::static_files::is_static(p))
            .collect::<Vec<_>>();
        let workers = std::thread::available_parallelism()
            .map_or(4, usize::from)
            .min(8)
            .min(files.len())
            .max(1);
        let mut map = RepoMap::default();
        std::thread::scope(|scope| -> Result<()> {
            let jobs = files
                .chunks(files.len().div_ceil(workers).max(1))
                .map(|batch| {
                    scope.spawn(move || -> Result<RepoMap> {
                        let mut partial = RepoMap::default();
                        for path in batch {
                            let file = root.join(path);
                            if file.metadata()?.len() > LIMIT {
                                partial.skipped += 1;
                                continue;
                            }
                            let Ok(source) = fs::read_to_string(file) else {
                                partial.skipped += 1;
                                continue;
                            };
                            if crate::tools::static_files::is_static(path) {
                                partial.files += 1;
                                writeln!(partial.text, "{}", path.display())?;
                                continue;
                            }
                            let outline = self.outline(path, &source)?;
                            partial.files += 1;
                            writeln!(partial.text, "{}", path.display())?;
                            partial.text.push_str(&outline);
                        }
                        Ok(partial)
                    })
                })
                .collect::<Vec<_>>();
            for job in jobs {
                let part = job
                    .join()
                    .map_err(|_| anyhow::anyhow!("Error de análisis"))??;
                map.files += part.files;
                map.skipped += part.skipped;
                map.text.push_str(&part.text);
            }
            Ok(())
        })?;
        Ok(map)
    }
}

fn signatures(node: Node, src: &str, out: &mut String) -> Result<()> {
    let kind = node.kind();
    let function = matches!(
        kind,
        "function_item"
            | "function_signature_item"
            | "function_definition"
            | "function_declaration"
            | "method_definition"
            | "method_signature"
            | "function_signature"
            | "arrow_function"
    );
    let import = matches!(
        kind,
        "use_declaration"
            | "import_statement"
            | "import_from_statement"
            | "import_alias"
            | "future_import_statement"
    );
    if function
        || import
        || matches!(
            kind,
            "struct_item"
                | "enum_item"
                | "trait_item"
                | "impl_item"
                | "class_definition"
                | "class_declaration"
                | "interface_declaration"
                | "abstract_class_declaration"
        )
    {
        let start = if kind == "arrow_function" {
            node.parent().unwrap_or(node).start_byte()
        } else {
            node.start_byte()
        };
        let end = node
            .child_by_field_name("body")
            .map_or(node.end_byte(), |body| body.start_byte());
        let sig = src[start..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        writeln!(
            out,
            " {} {}",
            node.start_position().row + 1,
            sig.chars().take(240).collect::<String>()
        )?;
        if function || import {
            return Ok(());
        }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        signatures(child, src, out)?;
    }
    Ok(())
}

#[test]
fn repository_timing() -> Result<()> {
    let start = std::time::Instant::now();
    let map = RepoMap::build(Path::new(env!("CARGO_MANIFEST_DIR")))?;
    println!(
        "{} archivos, {:?}, {} bytes",
        map.files,
        start.elapsed(),
        map.text.len()
    );
    assert!(map.text.contains("struct RepoMap"));
    Ok(())
}
