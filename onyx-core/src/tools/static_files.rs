use anyhow::{bail, ensure, Context, Result};
use std::path::Path;
use super::fs_tools::{list_files, resolve};

fn extension(path: &Path) -> String {
    path.extension().and_then(|v| v.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub fn is_static(path: &Path) -> bool {
    matches!(extension(path).as_str(), "html" | "htm" | "css" | "md" | "markdown" | "json")
}

pub fn validate(path: &Path, text: &str) -> Result<()> {
    ensure!(!text.trim_start_matches('\u{feff}').trim().is_empty() && !text.contains('\0'),
        "{}: archivo vacío o binario", path.display());
    match extension(path).as_str() {
        "html" | "htm" => html(text)?,
        "css" => css(text)?,
        "json" => { serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
            .context("JSON inválido")?; }
        _ if crate::context::repo_map::language(path).is_some() => {
            ensure!(!crate::context::repo_map::syntax(path, text)?.root_node().has_error(),
                "Sintaxis inválida en {}", path.display());
        }
        _ => {}
    }
    Ok(())
}

pub fn check_files<'a>(root: &Path, files: impl IntoIterator<Item = &'a Path>) -> Result<String> {
    let mut count = 0;
    for path in files {
        let data = std::fs::read_to_string(resolve(root, path)?)?;
        validate(path, &data).with_context(|| format!("Error en {}", path.display()))?;
        count += 1;
    }
    ensure!(count > 0, "No hay archivos estáticos que validar");
    Ok(format!("OK · Validación básica de {count} archivo(s)"))
}

pub fn check_site(root: &Path) -> Result<String> {
    let paths = list_files(root)?;
    check_files(root, paths.iter().filter(|p| is_static(p)).map(|p| p.as_path()))
}

fn css(text: &str) -> Result<()> {
    let mut input = text.chars().peekable();
    let mut stack = Vec::new();
    let mut quote = None;
    let mut rule = false;
    while let Some(c) = input.next() {
        if c == '\\' {
            ensure!(input.next().is_some(), "Escape CSS incompleto");
        } else if let Some(q) = quote {
            if c == q { quote = None; }
        } else if c == '/' && input.peek() == Some(&'*') {
            input.next();
            loop {
                let current = input.next().context("Comentario CSS sin cerrar")?;
                if current == '*' && input.peek() == Some(&'/') { input.next(); break; }
            }
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '{' => { rule = true; stack.push('}'); }
                '(' => stack.push(')'),
                '[' => stack.push(']'),
                '}' | ']' | ')' => ensure!(stack.pop() == Some(c), "Cierre CSS incorrecto: {c}"),
                '@' => rule = true,
                _ => {}
            }
        }
    }
    ensure!(quote.is_none() && stack.is_empty() && rule, "Regla CSS incompleta o inexistente");
    Ok(())
}

// Basic structure only. Scripts and inline styles are raw text, never executed.
fn html(text: &str) -> Result<()> {
    const VOID: &[&str] = &["area","base","br","col","embed","hr","img","input","link",
        "meta","param","source","track","wbr"];
    const OPTIONAL: &[&str] = &["html","head","body","li","p","dt","dd","option","tr","td","th","tbody"];
    let lower = text.to_ascii_lowercase();
    let mut rest = lower.as_str();
    let mut stack: Vec<&str> = Vec::new();
    let mut found = false;
    while !rest.is_empty() {
        if let Some(&raw) = stack.last().filter(|tag| matches!(**tag, "script"|"style"|"textarea"|"title")) {
            let close = format!("</{raw}");
            let end = rest.find(&close).with_context(|| format!("Falta </{raw}>"))?;
            rest = &rest[end..];
        }
        let Some(open) = rest.find('<') else { break };
        rest = &rest[open+1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.split_once("-->").context("Comentario HTML abierto")?.1;
            continue;
        }
        let mut quote = None;
        let end = rest.find(|c| {
            if let Some(q) = quote {
                if c == q { quote = None; }
            } else if matches!(c, '\'' | '"') {
                quote = Some(c);
            } else if matches!(c, '<' | '>') {
                return true;
            }
            false
        }).context("Etiqueta HTML sin terminar")?;
        ensure!(rest.as_bytes()[end] == b'>', "Falta > en una etiqueta HTML");
        let tag = rest[..end].trim_end();
        rest = &rest[end+1..];
        if tag.starts_with("!doctype ") { continue }
        let closing = tag.starts_with('/');
        let body = tag.strip_prefix('/').unwrap_or(tag);
        let name = body.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        ensure!(name.starts_with(|c: char| c.is_ascii_alphabetic()) &&
            name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | ':' | '_' | '.')),
            "Nombre de etiqueta inválido: <{tag}>");
        found = true;
        if closing {
            ensure!(body == name, "Cierre inválido: </{body}>");
            while stack.last().is_some_and(|t| *t != name && OPTIONAL.contains(t)) { stack.pop(); }
            ensure!(stack.pop() == Some(name), "Etiqueta de cierre inesperada: </{name}>");
        } else if !VOID.contains(&name) && !tag.ends_with('/') {
            if stack.last() == Some(&"head") && name == "body" { stack.pop(); }
            if OPTIONAL.contains(&name) && stack.last() == Some(&name) { stack.pop(); }
            stack.push(name);
        }
    }
    ensure!(found, "El HTML debe contener etiquetas");
    if let Some(tag) = stack.iter().rev().find(|t| !OPTIONAL.contains(t)) {
        bail!("Falta </{tag}>");
    }
    Ok(())
}
