include!("format.rs");

use crate::{config::Config, legal::Legal};
use std::path::PathBuf;

pub const PUBLIC_KEY_BYTES: [u8; 32] = [225,252,135,165,16,236,220,171,149,182,209,143,19,145,79,102,246,149,21,51,175,197,66,157,236,237,152,232,139,6,84,48];

const BUNDLE_KEY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/profile.bin"));

pub const REVOKED_BUNDLE_IDS: &[&str] = &[];

#[derive(Deserialize)]
struct Heuristics {
    strategies: Vec<String>,
    watermark: String,
}

pub struct Bundle {
    pub path: PathBuf,
    pub hash: String,
    bytes: Vec<u8>,
    payload: ProBundlePayload,
    config: Heuristics,
}

pub struct License(Bundle);

impl License {
    pub fn active(&self) -> bool {
        self.0.payload.check_at(Utc::now()).is_ok()
    }

    pub fn check(&self) -> Result<()> {
        self.0.payload.check_at(Utc::now())
    }

    pub fn expires_at(&self) -> Option<&str> {
        self.0.payload.expires_at.as_deref()
    }

    pub fn label(&self) -> String {
        let p = &self.0.payload;
        let plan = p.expires_at.as_deref().unwrap_or("Lifetime");
        format!("OnyxHarness Pro · {} | ID: {} | {}", p.buyer_email, p.bundle_id, plan)
    }

    pub fn strategies(&self) -> &[String] {
        if self.active() { &self.0.config.strategies } else { &[] }
    }

    pub fn load(cfg: &Config, legal: &Legal) -> Result<Option<Self>> {
        let Some(path) = cfg.pro_bundle.as_deref() else { return Ok(None) };
        let bundle = Bundle::open(path)?;
        ensure!(legal.pro_nda_accepted && legal.accepted(true) && legal.accepted(false),
            "Acepta el NDA vigente desde /settings");
        ensure!(cfg.pro_sha256.as_ref() == Some(&bundle.hash),
            "El módulo cambió. Vuelve a registrarlo en /settings");
        Ok(Some(Self(bundle)))
    }
}

impl Bundle {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(path.is_file(),
            "Elige un archivo pro.bundle existente");
        Self::verify(path, &PUBLIC_KEY_BYTES, REVOKED_BUNDLE_IDS)
    }

    pub(crate) fn persist(&self, dir: &Path) -> Result<PathBuf> {
        let folder = dir.join("licenses").join(&self.hash);
        std::fs::create_dir_all(&folder)?;
        crate::config::save(&folder, "pro.bundle", &self.bytes)?;
        Ok(folder.join("pro.bundle"))
    }

    fn verify(path: &Path, public: &[u8; 32], revoked: &[&str]) -> Result<Self> {
        let path = path.canonicalize()?;
        let raw = read_bundle(&path)?;
        let bytes = normalized(&raw);
        // Only the previous issuer can validate pre-plan JSON licenses.
        let payload = if bytes.first() == Some(&b'{') {
            authenticate_legacy(bytes)?
        } else {
            #[cfg(test)]
            if public == testing_key().verifying_key().as_bytes() {
                return Self::decode(path, bytes, public, test_profile(), revoked);
            }
            #[cfg(test)]
            if let Ok(bundle) = Self::decode(path.clone(), bytes, testing_key().verifying_key().as_bytes(), test_profile(), revoked) {
                return Ok(bundle);
            }
            return Self::decode(path, bytes, public, BUNDLE_KEY, revoked);
        };
        Self::validated(path, bytes, payload, revoked)
    }

    fn decode(path: PathBuf, bytes: &[u8], public: &[u8;32], secret: &[u8], revoked: &[&str]) -> Result<Self> {
        // A signature can itself end in ASCII whitespace. Always try the intact packet first.
        let mut candidate = bytes;
        // Bound retries even on a file consisting entirely of padding.
        let mut padding = 64;
        let payload = loop {
            match authenticate(candidate, public, secret) {
                Ok(value) => break value,
                Err(_) if padding > 0 && candidate.last().is_some_and(u8::is_ascii_whitespace) => {
                    padding -= 1;
                    candidate = &candidate[..candidate.len()-1];
                }
                Err(error) => return Err(error),
            }
        };
        Self::validated(path, candidate, payload, revoked)
    }

    fn validated(path: PathBuf, bytes: &[u8], payload: ProBundlePayload, revoked: &[&str]) -> Result<Self> {
        ensure!(!revoked.contains(&payload.bundle_id.as_str()),
            "Licencia revocada por distribución no autorizada");
        let config: Heuristics = serde_json::from_str(&payload.heuristics_config).context("Configuración Pro inválida")?;
        ensure!((2..=3).contains(&config.strategies.len())
            && config.strategies.iter().all(|s| !s.trim().is_empty() && s.len() <= 512)
            && hex::decode(&config.watermark)?.len() == 32, "Configuración Pro inválida");
        Ok(Self { path, bytes: bytes.to_vec(), hash: hex::encode(Sha256::digest(bytes)), payload, config })
    }
}

fn normalized(raw: &[u8]) -> &[u8] {
    let bytes = raw.trim_ascii_start();
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes).trim_ascii_start();
    if bytes.starts_with(b"{") { bytes.trim_ascii_end() } else { bytes }
}

include!("legacy.rs");

#[cfg(test)]
include!("fixtures.rs");
