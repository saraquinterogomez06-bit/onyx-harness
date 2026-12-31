use crate::config::{directory, save, ApiProvider};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use chrono::Utc;
use rand::{rngs::OsRng, RngCore};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    sync::Mutex,
    time::timeout,
};

const RESOURCE: &str = "https://api.openai.com/v1";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
static LOCK: Mutex<()> = Mutex::const_new(());
static LOGIN: Mutex<()> = Mutex::const_new(());

#[derive(Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    host: String,
    #[serde(default)]
    sessions: BTreeMap<String, Session>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct Session {
    client_id: String,
    subject: String,
    access_token: String,
    refresh_token: String,
    expires_at: i64,
    #[serde(default)]
    disconnected: bool,
}

impl Store {
    fn read() -> Result<Self> {
        match fs::read(directory()?.join("auth.json")) {
            Ok(raw) => serde_json::from_slice(&raw).context("Archivo OAuth inválido"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn persist(&self) -> Result<()> {
        save(&directory()?, "auth.json", &serde_json::to_vec(self)?)
    }
}

pub fn provider(name: &str) -> Result<ApiProvider> {
    let (base, format) = match name {
        "ChatGPT" => (RESOURCE, "openai"),
        "Claude" => ("https://api.anthropic.com/v1", "anthropic"),
        _ => bail!("Proveedor OAuth desconocido"),
    };
    Ok(ApiProvider {
        name: name.into(),
        base_url: base.into(),
        format: format.into(),
        api_key: format!("oauth:{name}"),
    })
}

pub fn managed(p: &ApiProvider) -> bool {
    provider(&p.name).is_ok_and(|fixed| {
        fixed.api_key == p.api_key && fixed.base_url == p.base_url && fixed.format == p.format
    })
}

pub fn connected(name: &str) -> bool {
    Store::read()
        .ok()
        .and_then(|mut s| s.sessions.remove(name))
        .is_some_and(|s| {
            !s.disconnected
                && !s.access_token.is_empty()
                && (s.expires_at > Utc::now().timestamp() || !s.refresh_token.is_empty())
        })
}

#[derive(Serialize)]
pub struct Status {
    connected: bool,
    external: bool,
}

// An unverified CLI expiry is only a display hint. It never grants access.
fn external_session(v: &Value, field: &str) -> bool {
    let Some(token) = v
        .pointer(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    if let Some(ms) = v
        .pointer("/claudeAiOauth/expiresAt")
        .and_then(Value::as_i64)
    {
        return ms > Utc::now().timestamp_millis();
    }
    let expires = token
        .split('.')
        .nth(1)
        .and_then(|part| B64.decode(part).ok())
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
        .and_then(|claims| claims["exp"].as_i64());
    expires.map_or(true, |exp| exp > Utc::now().timestamp())
}

pub fn get_auth_status() -> Result<BTreeMap<String, Status>> {
    let home = dirs::home_dir().context("Falta el directorio personal")?;
    let mut result = BTreeMap::new();
    for (name, file, field) in [
        ("ChatGPT", ".codex/auth.json", "/tokens/access_token"),
        (
            "Claude",
            ".claude/.credentials.json",
            "/claudeAiOauth/accessToken",
        ),
    ] {
        // CLI sessions are hints only. Their grants belong to their original clients.
        let external = fs::read(home.join(file))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|v| external_session(&v, field));
        result.insert(
            name.into(),
            Status {
                connected: connected(name),
                external,
            },
        );
    }
    Ok(result)
}

pub async fn disconnect_oauth(name: &str) -> Result<()> {
    provider(name)?;
    let _attempt = LOGIN.try_lock().context("Inicio de sesión pendiente")?;
    let _guard = LOCK.lock().await;
    let mut store = Store::read()?;
    if let Some(session) = store.sessions.get_mut(name) {
        session.access_token.clear();
        session.refresh_token.clear();
        session.disconnected = true;
        store.persist()?;
    }
    Ok(())
}

fn random() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    B64.encode(bytes)
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()?)
}

// Claude linked billing requires a registered operator and confidential client assertion.
// Keep the assertion signer on the operator's server, never in the desktop binary.
fn claude_service(route: &str) -> Result<Url> {
    let base = option_env!("ONYX_CLAUDE_OAUTH_SERVICE").context(
        "Claude requiere configurar el servicio OAuth de facturación vinculada de OnyxHarness.",
    )?;
    let url = Url::parse(base)?;
    ensure!(
        url.scheme() == "https"
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none(),
        "Servicio de Claude inválido"
    );
    Ok(url.join(route)?)
}

async fn callback(
    listener: TcpListener,
    state: &str,
    claude: bool,
) -> Result<(String, Option<String>)> {
    let host = listener.local_addr()?.to_string();
    loop {
        let (mut socket, _) = listener.accept().await?;
        let mut line = String::new();
        let mut input = BufReader::new(tokio::io::AsyncReadExt::take(&mut socket, 8192));
        let Ok(Ok(_)) = timeout(Duration::from_secs(3), input.read_line(&mut line)).await else {
            continue;
        };
        let Some(path) = line
            .strip_prefix("GET ")
            .and_then(|l| l.split_whitespace().next())
            .filter(|p| p.starts_with("/callback?"))
        else {
            continue;
        };
        if !line.ends_with("\r\n") {
            continue;
        }
        let Ok(url) = Url::parse(&format!("http://{host}{path}")) else {
            continue;
        };
        let mut valid_host = false;
        loop {
            let mut header = String::new();
            let Ok(Ok(n)) = timeout(Duration::from_secs(3), input.read_line(&mut header)).await
            else {
                valid_host = false;
                break;
            };
            if n == 0 || header == "\r\n" {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                if name.eq_ignore_ascii_case("Host") {
                    valid_host = value.trim() == host
                }
            }
        }
        if !valid_host {
            continue;
        }
        let query: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        if query.get("state").map(String::as_str) != Some(state) {
            continue;
        }
        if claude {
            ensure!(
                query.get("iss").map(String::as_str)
                    == Some("https://identity.anthropic.com/users"),
                "Emisor inválido"
            );
        }
        let _=socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to OnyxHarness to check the result.").await;
        let code = query
            .get("code")
            .filter(|c| !c.is_empty())
            .context("Autorización cancelada")?;
        return Ok((code.clone(), query.get("client_id").cloned()));
    }
}

async fn validate_identity(http: &Client, token: &str, id: &str, nonce: &str) -> Result<String> {
    use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
    let discovery: Value = http
        .get("https://auth.openai.com/.well-known/openid-configuration")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let uri = Url::parse(
        discovery["jwks_uri"]
            .as_str()
            .context("Faltan las claves públicas")?,
    )?;
    ensure!(
        uri.scheme() == "https" && uri.host_str() == Some("auth.openai.com"),
        "Origen de claves inválido"
    );
    let keys: JwkSet = http
        .get(uri)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let header = decode_header(token)?;
    let key = keys
        .find(&header.kid.context("Falta kid")?)
        .context("Clave de identidad desconocida")?;
    let mut rules = Validation::new(Algorithm::RS256);
    rules.set_issuer(&["https://auth.openai.com"]);
    rules.set_audience(&[id]);
    rules.leeway = 0;
    let claims = decode::<Value>(token, &DecodingKey::from_jwk(key)?, &rules)?.claims;
    ensure!(claims["nonce"] == nonce, "Nonce inválido");
    Ok(required(&claims, "sub")?.into())
}

fn required<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("Falta {k} en OAuth"))
}

async fn exchange(claude: bool, fields: &[(&str, &str)]) -> Result<Value> {
    let http = client()?;
    let request = if claude {
        http.post(claude_service("token")?)
    } else {
        http.post(TOKEN)
    };
    let response = request.form(fields).send().await?;
    ensure!(
        response.status().is_success(),
        "OAuth HTTP {}. Vuelve a conectar la cuenta.",
        response.status().as_u16()
    );
    let data: Value = response.json().await?;
    ensure!(
        required(&data, "token_type")?.eq_ignore_ascii_case("bearer"),
        "Tipo de token inválido"
    );
    if let Some(scope) = data["scope"].as_str() {
        let permission = if claude {
            "workspace:inference"
        } else {
            "chatgpt.tokens.use.direct"
        };
        ensure!(
            scope.split_whitespace().any(|s| s == permission),
            "La cuenta no autorizó el uso del modelo"
        );
    }
    Ok(data)
}

fn expiry(v: &Value) -> Result<i64> {
    let ttl = v["expires_in"]
        .as_i64()
        .filter(|n| *n > 0)
        .context("Falta la duración OAuth")?;
    Utc::now()
        .timestamp()
        .checked_add(ttl)
        .context("Duración OAuth inválida")
}

pub async fn start_oauth_login(
    name: &str,
    open: impl FnOnce(&str) -> Result<()>,
) -> Result<ApiProvider> {
    let profile = provider(name)?;
    let _attempt = LOGIN
        .try_lock()
        .context("Ya hay un inicio de sesión pendiente")?;
    let claude = name == "Claude";
    let (host, previous) = {
        let _guard = LOCK.lock().await;
        let mut store = Store::read()?;
        if store.host.is_empty() {
            store.host = format!("urn:uuid:{}", uuid::Uuid::new_v4());
            store.persist()?;
        }
        (store.host, store.sessions.remove(name))
    };
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let redirect = format!("http://{}/callback", listener.local_addr()?);
    let verifier = random();
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let state = random();
    let nonce = random();
    let mut params: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ];
    let http = client()?;
    let url = if claude {
        params.push(("scope", "billing:attribution offline_access"));
        let par: Value = http
            .post(claude_service("par")?)
            .form(&params)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Url::parse_with_params(
            "https://auth.claude.com/oauth/authorize",
            [
                ("client_id", required(&par, "client_id")?),
                ("request_uri", required(&par, "request_uri")?),
            ],
        )?
    } else {
        params.extend([
            (
                "scope",
                "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
            ),
            ("resource", RESOURCE),
            ("nonce", nonce.as_str()),
            ("ext_agent_host_id", host.as_str()),
        ]);
        if let Some(old) = &previous {
            params.push(("client_id", &old.client_id))
        } else {
            params.extend([
                ("client_id", "dynamic_agent_client"),
                ("agent_name_hint", "OnyxHarness"),
            ])
        }
        Url::parse_with_params("https://auth.openai.com/api/accounts/authorize", params)?
    };
    open(url.as_str())?;
    let (code, issued) = timeout(Duration::from_secs(180), callback(listener, &state, claude))
        .await
        .context("Tiempo de inicio de sesión agotado")??;
    let id = if claude {
        url.query_pairs()
            .find(|(k, _)| k == "client_id")
            .context("Falta el cliente")?
            .1
            .into_owned()
    } else if let Some(old) = &previous {
        ensure!(
            issued.as_ref().map_or(true, |i| i == &old.client_id),
            "Cliente OAuth distinto"
        );
        old.client_id.clone()
    } else {
        issued
            .filter(|s| !s.is_empty() && s != "dynamic_agent_client")
            .context("Registro incompleto")?
    };
    let mut fields: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("client_id", &id),
        ("redirect_uri", &redirect),
        ("code_verifier", &verifier),
    ];
    if !claude {
        fields.push(("resource", RESOURCE))
    }
    let data = exchange(claude, &fields).await?;
    required(&data, "scope")?;
    let subject = if claude {
        required(&data, "connection_id")?.to_owned()
    } else {
        let sub = validate_identity(&http, required(&data, "id_token")?, &id, &nonce).await?;
        ensure!(
            previous.as_ref().map_or(true, |s| s.subject == sub),
            "La identidad de ChatGPT ha cambiado"
        );
        sub
    };
    let session = Session {
        client_id: id,
        subject,
        access_token: required(&data, "access_token")?.into(),
        refresh_token: required(&data, "refresh_token")?.into(),
        expires_at: expiry(&data)?,
        disconnected: false,
    };
    let _guard = LOCK.lock().await;
    let mut store = Store::read()?;
    store.sessions.insert(name.into(), session);
    store.persist()?;
    Ok(profile)
}

// Serialize rotation across concurrent model roles. Never return tokens to the webview.
pub async fn bearer(p: &ApiProvider) -> Result<String> {
    ensure!(managed(p), "Destino OAuth inválido");
    let _guard = LOCK.lock().await;
    let mut store = Store::read()?;
    let s = store
        .sessions
        .get_mut(&p.name)
        .filter(|s| !s.disconnected)
        .context("Conecta la cuenta")?;
    if s.expires_at <= Utc::now().timestamp() + 60 {
        let claude = p.name == "Claude";
        let mut fields: Vec<(&str, &str)> = vec![
            ("grant_type", "refresh_token"),
            ("client_id", &s.client_id),
            ("refresh_token", &s.refresh_token),
        ];
        if !claude {
            fields.push(("resource", RESOURCE))
        }
        let data = exchange(claude, &fields).await?;
        if claude {
            required(&data, "refresh_token")?;
        }
        s.access_token = required(&data, "access_token")?.into();
        s.expires_at = expiry(&data)?;
        if let Some(refresh) = data["refresh_token"].as_str() {
            s.refresh_token = refresh.into()
        }
        store.persist()?;
    }
    Ok(store.sessions[&p.name].access_token.clone())
}

/// Remote MCP servers with OAuth discovery, dynamic native clients and S256.
pub(crate) async fn mcp_login(resource:&str, open:impl FnOnce(&str)->Result<()>) -> Result<String>{
    let http=Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(15)).build()?;
    let endpoint=Url::parse(resource)?;
    ensure!(endpoint.scheme()=="https","OAuth requiere HTTPS");
    let origin=endpoint.origin().ascii_serialization();
    let mut issuer=origin.clone();
    for suffix in [endpoint.path().trim_end_matches('/'),""]{
        let r=http.get(format!("{origin}/.well-known/oauth-protected-resource{suffix}")).send().await?;
        if r.status().is_success(){
            let v:Value=r.json().await?;
            issuer=v["authorization_servers"][0].as_str().context("Falta el emisor OAuth")?.trim_end_matches('/').into();
            break;
        }
    }
    let base=Url::parse(&issuer)?;
    ensure!(base.scheme()=="https" && base.query().is_none() && base.fragment().is_none(),"Emisor OAuth inválido");
    let meta:Value=http.get(format!("{}/.well-known/oauth-authorization-server{}",base.origin().ascii_serialization(),base.path().trim_end_matches('/'))).send().await?.error_for_status()?.json().await?;
    ensure!(meta["issuer"].as_str().is_some_and(|s|s.trim_end_matches('/')==issuer),"Emisor OAuth inválido");
    let route=|key:&str|->Result<Url>{
        let u=Url::parse(meta[key].as_str().context("Este proveedor necesita registro de cliente OAuth. Usa un token compatible.")?)?;
        ensure!(u.scheme()=="https" && u.username().is_empty() && u.password().is_none(),"Ruta OAuth inválida");
        Ok(u)
    };
    let token=route("token_endpoint")?;
    let mut auth=route("authorization_endpoint")?;
    let listener=TcpListener::bind("127.0.0.1:0").await?;
    let redirect=format!("http://{}/callback",listener.local_addr()?);
    let registration:Value=http.post(route("registration_endpoint")?).json(&serde_json::json!({
        "client_name":"OnyxHarness","redirect_uris":[redirect],"grant_types":["authorization_code"],
        "token_endpoint_auth_method":"none","response_types":["code"],"application_type":"native"
    })).send().await?.error_for_status()?.json().await?;
    let id=registration["client_id"].as_str().context("Falta client_id")?;
    let verifier=random();
    let state=random();
    let challenge=B64.encode(Sha256::digest(verifier.as_bytes()));
    auth.query_pairs_mut().extend_pairs([("response_type","code"),("client_id",id),("redirect_uri",&redirect),("code_challenge",&challenge),("code_challenge_method","S256"),("state",&state),("resource",resource)]);
    open(auth.as_str())?;
    let (code,_)=timeout(Duration::from_secs(180),callback(listener,&state,false)).await.context("OAuth caducado")??;
    let v:Value=http.post(token).form(&[("grant_type","authorization_code"),("code",&code),("code_verifier",&verifier),("redirect_uri",&redirect),("client_id",id),("resource",resource)]).send().await?.error_for_status()?.json().await?;
    ensure!(v["expires_in"].as_i64().is_none_or(|n|n>0),"OAuth caducado");
    Ok(v["access_token"].as_str().filter(|s|!s.is_empty()).context("Falta el token OAuth")?.into())
}
