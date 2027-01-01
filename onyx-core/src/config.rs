use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct ApiProvider {
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub format: String,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub catalog: crate::provider_pool::Pools,
    #[serde(skip)]
    pub pool_runtime: std::sync::Arc<crate::provider_pool::Runtime>,
    #[serde(skip)]
    pub pool_pro: bool,
    pub ask_approval: bool,
    pub prices: std::collections::BTreeMap<String, [f64; 3]>,
    pub providers: Vec<ApiProvider>,
    pub explorer_provider: String,
    pub explorer_model: String,
    pub architect_provider: String,
    pub architect_model: String,
    pub pro_bundle: Option<PathBuf>,
    pub pro_sha256: Option<String>,
    pub tour_complete: bool,
}

pub fn save(dir: &Path, name: &str, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(name))
        .context("No se pudo guardar el archivo")?;
    Ok(())
}

pub fn directory() -> Result<PathBuf> {
    let dir = dirs::home_dir()
        .context("No se encontró la carpeta personal")?
        .join(".forge-harness");
    fs::create_dir_all(dir.join("skills"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

impl ApiProvider {
    pub fn available(&self) -> bool {
        if self.api_key.starts_with("oauth:") {
            return crate::oauth_login::managed(self) && crate::oauth_login::connected(&self.name);
        }
        match self.api_key.strip_prefix("env:") {
            Some(var) => env::var(var).is_ok_and(|v| !v.trim().is_empty()),
            None if self.format=="pool"=>true,
            None => !self.api_key.is_empty() || self.format == "ollama",
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        if self.api_key == "oauth:ChatGPT" {
            return ("gpt-5.4-mini", "gpt-5.4");
        }
        match self.format.as_str() {
            "pool" => ("auto","auto"),
            "anthropic" => ("claude-haiku-4-5", "claude-sonnet-4-5"),
            "gemini" => ("gemini-2.5-flash", "gemini-2.5-pro"),
            "ollama" => ("qwen2.5-coder:7b", "qwen2.5-coder:32b"),
            _ if self.name.eq_ignore_ascii_case("openrouter") => {
                ("openai/gpt-4o-mini", "openai/gpt-4o")
            }
            _ => ("gpt-4o-mini", "gpt-4o"),
        }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut cfg: Self = match fs::read_to_string(dir.join("config.toml")) {
            Ok(data) => toml::from_str(&data)
                .map_err(|_| anyhow::anyhow!("Revisa la sintaxis de config.toml"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        cfg.detect(|key| env::var(key).ok());
        Ok(cfg)
    }

    fn detect(&mut self, read: impl Fn(&str) -> Option<String>) {
        for (name, var, url, format) in [
            (
                "OpenAI",
                "OPENAI_API_KEY",
                "https://api.openai.com/v1",
                "openai",
            ),
            (
                "Anthropic",
                "ANTHROPIC_API_KEY",
                "https://api.anthropic.com/v1",
                "anthropic",
            ),
            (
                "OpenRouter",
                "OPENROUTER_API_KEY",
                "https://openrouter.ai/api/v1",
                "openai",
            ),
            (
                "Gemini",
                "GEMINI_API_KEY",
                "https://generativelanguage.googleapis.com/v1beta",
                "gemini",
            ),
            ("Ollama", "OLLAMA_HOST", "", "ollama"),
        ] {
            let Some(value) = read(var).filter(|v| !v.trim().is_empty()) else {
                continue;
            };
            let (base_url, api_key) = if format == "ollama" {
                let host = value.trim();
                let address = if host.contains("://") {
                    host.to_owned()
                } else {
                    format!("http://{host}")
                };
                (address, String::new())
            } else {
                (url.to_owned(), format!("env:{var}"))
            };
            if let Some(p) = self
                .providers
                .iter_mut()
                .find(|p| p.name.eq_ignore_ascii_case(name))
            {
                if format == "ollama" && p.format == "ollama" && p.api_key.is_empty() {
                    p.base_url = base_url;
                }
                continue;
            }
            self.providers.push(ApiProvider {
                name: name.into(),
                base_url,
                api_key,
                format: format.into(),
            });
        }
    }

    pub fn resolve(&self,name:&str)->Result<ApiProvider>{
        if self.pool(name).is_some(){self.virtual_provider(name)}else{self.provider(name).cloned()}
    }

    pub fn provider(&self, name: &str) -> Result<&ApiProvider> {
        self.providers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .context("Elige un proveedor de la lista")
    }

    pub fn add(&mut self, p: ApiProvider) -> Result<()> {
        ensure!(
            !p.name.is_empty() && !self.catalog.pools.iter().any(|pool|pool.name.eq_ignore_ascii_case(&p.name)) && self.provider(&p.name).is_err(),
            "Usa un nombre nuevo"
        );
        let url = reqwest::Url::parse(&p.base_url).context("Revisa la URL")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Usa una URL HTTP o HTTPS sin credenciales ni parámetros"
        );
        ensure!(
            matches!(
                p.format.as_str(),
                "openai" | "anthropic" | "gemini" | "ollama"
            ),
            "Revisa el formato"
        );
        ensure!(
            p.available(),
            "Falta la clave de API o su variable de entorno"
        );
        self.providers.push(p);
        Ok(())
    }

    pub fn assign(
        &mut self,
        explorer: &str,
        architect: &str,
        fast: &str,
        strong: &str,
    ) -> Result<()> {
        let a = self.resolve(explorer)?;
        let b = self.resolve(architect)?;
        ensure!(
            a.available() && b.available(),
            "Falta una clave. Revisa las variables de entorno"
        );
        let (fast, strong) = (fast.trim(), strong.trim());
        ensure!(
            !fast.is_empty() && !strong.is_empty(),
            "Escribe ambos modelos"
        );
        (self.explorer_provider, self.architect_provider) = (a.name.clone(), b.name.clone());
        self.explorer_model = fast.into();
        self.architect_model = strong.into();
        Ok(())
    }

    pub fn select(&mut self, name: &str) -> Result<()> {
        let (fast, strong) = self.resolve(name)?.defaults();
        self.assign(name, name, fast, strong)
    }

    pub fn store(&self, dir: &Path) -> Result<()> {
        save(dir, "config.toml", toml::to_string_pretty(self)?.as_bytes())
    }
}

#[test]
fn detect_all_without_copying_tokens() -> Result<()> {
    let mut cfg = Config::default();
    cfg.detect(|var| {
        Some(
            if var == "OLLAMA_HOST" {
                "localhost:11434"
            } else {
                "secret-example"
            }
            .into(),
        )
    });
    assert_eq!(cfg.providers.len(), 5);
    assert!(!toml::to_string(&cfg)?.contains("secret-example"));
    assert_eq!(cfg.provider("Ollama")?.base_url, "http://localhost:11434");
    Ok(())
}

impl ApiProvider {
    fn catalog_url(&self) -> Result<reqwest::Url> {
        let endpoint = self.base_url.trim_end_matches('/');
        let base = reqwest::Url::parse(endpoint).context("URL del proveedor inválida")?;
        ensure!(base.has_host() && base.username().is_empty() && base.password().is_none()
            && base.query().is_none() && base.fragment().is_none(), "Revisa la URL del proveedor");
        let local = matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(base.scheme() == "https" || (base.scheme() == "http" && (local || self.api_key.is_empty())),
            "Usa HTTPS para consultar modelos con tu clave");
        let suffix = if self.format == "ollama" {
            "/api/tags"
        } else if ["/v1", "/v1beta", "/beta"].iter().any(|v| endpoint.ends_with(v)) {
            "/models"
        } else if self.format == "gemini" { "/v1beta/models" } else { "/v1/models" };
        let prefix = if self.format == "ollama" { endpoint.trim_end_matches("/v1").trim_end_matches("/api") } else { endpoint };
        Ok(reqwest::Url::parse(&format!("{prefix}{suffix}"))?)
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        ensure!(self.available(), "Guarda una clave de API válida");
        let url = self.catalog_url()?;
        let key = if crate::oauth_login::managed(self) {
            crate::oauth_login::bearer(self).await?
        } else {
            match self.api_key.strip_prefix("env:") {
                Some(variable) => std::env::var(variable).context("Falta la variable de API")?,
                None => self.api_key.clone(),
            }
        };
        let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(12)).build()?;
        let mut request = client.get(url);
        request = match self.format.as_str() {
            "anthropic" if crate::oauth_login::managed(self) => request.header("anthropic-version","2023-06-01").bearer_auth(&key),
            "anthropic" => request.header("anthropic-version","2023-06-01").header("x-api-key", &key),
            "gemini" => request.header("x-goog-api-key", &key),
            "openai" | "ollama" if !key.is_empty() => request.bearer_auth(&key),
            "openai" | "ollama" => request,
            _ => anyhow::bail!("Formato de proveedor desconocido"),
        };
        let mut response = request.send().await.map_err(|_| anyhow::anyhow!("No responde la URL del proveedor. Revisa la conexión."))?;
        let status = response.status();
        ensure!(!matches!(status.as_u16(),401|403), "Clave rechazada. Revisa la clave o los permisos para listar modelos.");
        ensure!(status.is_success(), "No se pudo consultar el catálogo (HTTP {}).",status.as_u16());
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.context("Respuesta de modelos incompleta")? {
            ensure!(bytes.len()+chunk.len() <= 8_388_608, "Catálogo demasiado grande");
            bytes.extend_from_slice(&chunk);
        }
        let body: serde_json::Value = serde_json::from_slice(&bytes).context("El proveedor no devolvió un catálogo JSON")?;
        parse_catalog(&body, &self.format)
    }
}

fn parse_catalog(body: &serde_json::Value, format: &str) -> Result<Vec<String>> {
    let list = body["data"].as_array().or_else(|| body["models"].as_array())
        .or_else(|| body.as_array()).context("Este proveedor no anuncia sus modelos")?;
    let mut ids = Vec::new();
    for row in list {
        if format == "gemini" && row["supportedGenerationMethods"].as_array()
            .is_some_and(|methods| !methods.iter().any(|method| method == "generateContent")) { continue; }
        let Some(value) = row.as_str().or_else(|| row["id"].as_str())
            .or_else(|| row["name"].as_str()).or_else(|| row["model"].as_str()) else { continue };
        let id = value.trim().trim_start_matches("models/");
        if !id.is_empty() && id.len() <= 250 && !id.chars().any(|c| c.is_control()) {
            ids.push(id.to_owned());
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ensure!(!ids.is_empty(), "El proveedor no devolvió modelos disponibles para chat");
    Ok(ids)
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn zen_and_compatible_models() -> Result<()> {
        let api = ApiProvider { name:"Zen".into(), base_url:"https://opencode.ai/zen/v1/".into(),
            api_key:"test".into(), format:"openai".into() };
        assert_eq!(api.catalog_url()?.as_str(), "https://opencode.ai/zen/v1/models");
        assert_eq!(parse_catalog(&json!({"data":[{"id":"z"},{"id":"a"},{"id":"a"}]}),"openai")?,vec!["a","z"]);
        assert_eq!(parse_catalog(&json!({"models":[{"name":"local:7b"}]}),"ollama")?,vec!["local:7b"]);
        assert_eq!(parse_catalog(&json!({"models":[{"name":"models/g","supportedGenerationMethods":["generateContent"]},{"name":"models/embedding","supportedGenerationMethods":["embedContent"]}]}),"gemini")?,vec!["g"]);
        assert!(parse_catalog(&json!({"data":[]}),"openai").is_err());
        Ok(())
    }
}
