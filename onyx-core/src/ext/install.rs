use super::mcp::{slug, Server};
use anyhow::{bail, ensure, Context, Result};
use reqwest::Url;
use serde_json::Value;

async fn download(url: &str) -> Result<String> {
    let url = Url::parse(url)?;
    ensure!(
        url.scheme() == "https"
            || url
                .host_str()
                .is_some_and(|s| matches!(s, "localhost" | "127.0.0.1" | "[::1]")),
        "Usa HTTPS para la descarga"
    );
    let mut res = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(18))
        .build()?
        .get(url)
        .header("User-Agent", "OnyxHarness")
        .send()
        .await?
        .error_for_status()?;
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        ensure!(
            data.len() + chunk.len() <= 1024 * 1024,
            "Descarga superior a 1 MiB"
        );
        data.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8(data)?)
}

fn github(url: &Url) -> Option<(String, String)> {
    if url.host_str()? != "github.com" {
        return None;
    }
    let mut parts = url.path_segments()?;
    let owner = parts.next()?;
    let repo = parts.next()?.trim_end_matches(".git");
    let mut branch = "HEAD";
    let mut path = String::new();
    if matches!(parts.next(), Some("tree" | "blob" | "raw")) {
        branch = parts.next()?;
        path = parts.collect::<Vec<_>>().join("/");
    }
    Some((
        format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}"),
        path,
    ))
}

pub async fn markdown(url: &str) -> Result<(String, String)> {
    let parsed = Url::parse(url)?;
    let (link, file) = if let Some((base, path)) = github(&parsed) {
        let path = if path.ends_with(".md") {
            path
        } else {
            format!("{}/SKILL.md", path.trim_matches('/'))
        };
        (format!("{base}/{}", path.trim_start_matches('/')), path)
    } else {
        (url.into(), parsed.path().into())
    };
    let text = download(&link).await?;
    ensure!(
        !text.trim_start().starts_with('<'),
        "Usa un enlace al Markdown original"
    );
    let name = file
        .trim_end_matches(".md")
        .rsplit('/')
        .next()
        .unwrap_or("skill");
    Ok((
        text,
        if name.eq_ignore_ascii_case("skill") {
            format!("skill-{}", &hex::encode(sha2::Sha256::digest(url))[..8])
        } else {
            name.into()
        },
    ))
}

use sha2::Digest;

fn split(command: &str) -> Result<Vec<String>> {
    let mut words = vec![];
    let mut current = String::new();
    let mut quote = None;
    for c in command.chars() {
        if quote == Some(c) {
            quote = None
        } else if quote.is_none() && matches!(c, '"' | '\'') {
            quote = Some(c)
        } else if c.is_whitespace() && quote.is_none() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c)
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    ensure!(quote.is_none() && !words.is_empty(), "Comando incompleto");
    Ok(words)
}

fn credential(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.len() > 3
        && upper.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && [
            "_KEY",
            "_TOKEN",
            "_SECRET",
            "_PASSWORD",
            "_CREDENTIALS",
            "_CLIENT_ID",
            "_ACCESS_ID",
        ]
        .iter()
        .any(|suffix| upper.ends_with(suffix))
}

fn config_json(text: &str) -> Option<(String, Server)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let (name, def) = value["mcpServers"].as_object()?.iter().next()?;
    let mut cfg = Server {
        command: def["command"].as_str().unwrap_or_default().into(),
        url: def["url"].as_str().unwrap_or_default().into(),
        args: def["args"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| s.as_str().map(String::from))
            .collect::<Option<_>>()?,
        ..Default::default()
    };
    if let Some(env) = def["env"].as_object() {
        for key in env.keys() {
            cfg.env.insert(key.clone(), format!("env:{key}"));
        }
    }
    if def["headers"].get("Authorization").is_some() {
        cfg.env.insert("MCP_TOKEN".into(), "env:MCP_TOKEN".into());
    }
    Some((slug(name, 48), cfg))
}

fn discover(readme: &str, package: &str) -> Result<(String, Server)> {
    let mut selected = config_json(readme);
    for block in readme.split("\x60\x60\x60").skip(1).step_by(2) {
        if let Some((_, body)) = block.split_once('\n') {
            if let Some(item) = config_json(body.trim()) {
                selected = Some(item);
                break;
            }
        }
    }
    let pkg = serde_json::from_str::<Value>(package).unwrap_or_default();
    if selected.is_none() {
        let cleaned = readme.replace("\\\r\n", " ").replace("\\\n", " ");
        if let Some(command) = cleaned
            .lines()
            .map(|l| {
                l.trim()
                    .trim_start_matches(['$', ' ', '\u{60}'])
                    .trim_end_matches('\u{60}')
            })
            .find(|s| s.starts_with("npx ") || s.starts_with("uvx ") || s.starts_with("uvx.exe "))
        {
            selected = Some(from_command(command)?);
        } else if let Some(name) = pkg["name"].as_str().filter(|_| !pkg["bin"].is_null()) {
            let server = Server {
                command: "npx".into(),
                args: vec!["-y".into(), name.to_owned()],
                ..Default::default()
            };
            selected = Some((slug(name.rsplit('/').next().unwrap_or(name), 48), server));
        } else if let Some(script) = pkg["scripts"]["start"]
            .as_str()
            .filter(|s| s.starts_with("npx ") || s.starts_with("uvx "))
        {
            selected = Some(from_command(script)?);
        }
    }
    let (name, mut cfg) =
        selected.context("Falta un comando de arranque. Pega el comando npx, uvx o el binario")?;
    for line in readme.lines().chain(package.lines()) {
        let lower = line.to_lowercase();
        if lower.contains("optional") || lower.contains("opcional") {
            continue;
        }
        for word in line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if word == word.to_ascii_uppercase() && credential(word) {
                cfg.env.insert(word.into(), format!("env:{word}"));
            }
        }
    }
    Ok((name, cfg))
}

pub fn from_command(command: &str) -> Result<(String, Server)> {
    let mut args = split(command)?;
    let mut cfg = Server::default();
    while let Some((name, _)) = args.first().and_then(|s| s.split_once('=')) {
        ensure!(
            name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "Variable inválida"
        );
        cfg.env.insert(name.to_owned(), format!("env:{name}"));
        args.remove(0);
    }
    ensure!(!args.is_empty(), "Falta el comando");
    cfg.command = args.remove(0);
    let name = args
        .iter()
        .find(|s| !s.starts_with('-'))
        .unwrap_or(&cfg.command)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("mcp");
    let name = slug(name, 48);
    cfg.args = args;
    Ok((name, cfg))
}

pub async fn install_mcp_from_url(input: &str) -> Result<(String, Server)> {
    if input.starts_with('{') {
        return config_json(input).context("Configuración MCP inválida");
    }
    if !input.starts_with("http://") && !input.starts_with("https://") {
        return from_command(input);
    }
    let url = Url::parse(input)?;
    if let Some((base, path)) = github(&url) {
        let folder = if path.ends_with(".md") || path.ends_with("package.json") {
            path.rsplit_once('/').map_or("", |p| p.0)
        } else {
            path.as_str()
        };
        let base = format!("{base}/{}", folder.trim_matches('/'));
        let base = base.trim_end_matches('/');
        let readme_path = format!("{base}/README.md");
        let manifest_path = format!("{base}/package.json");
        let (readme, package) = tokio::join!(download(&readme_path), download(&manifest_path));
        ensure!(
            readme.is_ok() || package.is_ok(),
            "No se pudo leer README.md ni package.json"
        );
        return discover(&readme.unwrap_or_default(), &package.unwrap_or_default());
    }
    if url.path().ends_with(".md") || url.path().ends_with(".json") {
        let doc = download(input).await?;
        return discover(&doc, &doc);
    }
    if !matches!(url.scheme(), "http" | "https") {
        bail!("Protocolo no compatible")
    }
    let name = slug(
        &format!("{}_{}", url.host_str().unwrap_or("server"), url.path()),
        48,
    );
    Ok((
        name,
        Server {
            url: input.into(),
            ..Default::default()
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readme_and_package() -> Result<()> {
        let (_, server) = discover(
            "npx -y @demo/mcp\nDEMO_API_KEY required\nOPTIONAL_TOKEN optional",
            "",
        )?;
        assert_eq!(server.command, "npx");
        assert_eq!(server.env.len(), 1);
        assert_eq!(
            discover("", r#"{"name":"@demo/mcp","bin":"cli.js"}"#)?
                .1
                .args
                .last()
                .unwrap(),
            "@demo/mcp"
        );
        assert_eq!(from_command(r#"uvx demo "a b""#)?.1.args[1], "a b");
        Ok(())
    }
}
