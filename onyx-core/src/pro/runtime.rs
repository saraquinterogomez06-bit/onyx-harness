include!("format.rs");

use crate::{config::Config, legal::Legal};
use std::path::PathBuf;

pub const PUBLIC_KEY_BYTES: [u8; 32] = [225,252,135,165,16,236,220,171,149,182,209,143,19,145,79,102,246,149,21,51,175,197,66,157,236,237,152,232,139,6,84,48];

pub const REVOKED_BUNDLE_IDS: &[&str] = &[];

#[derive(Deserialize)]
struct Heuristics {
    strategies: Vec<String>,
    watermark: String,
}

pub struct Bundle {
    pub path: PathBuf,
    pub hash: String,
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
        ensure!(path.file_name().is_some_and(|s| s == "pro.bundle") && path.is_file(),
            "Elige un archivo pro.bundle existente");
        #[cfg(not(test))]
        let public = PUBLIC_KEY_BYTES;
        #[cfg(test)]
        let public = testing_key().verifying_key().to_bytes();
        Self::verify(path, &public, REVOKED_BUNDLE_IDS)
    }

    fn verify(path: &Path, public: &[u8; 32], revoked: &[&str]) -> Result<Self> {
        let path = path.canonicalize()?;
        let bytes = read_bundle(&path)?;
        // Only the previous issuer can validate pre-plan JSON licenses.
        let payload = if bytes.first() == Some(&b'{') {
            authenticate_legacy(&bytes)?
        } else {
            #[cfg(test)]
            let profile: &[u8] = test_profile();
            #[cfg(not(test))]
            let profile: &[u8] = &[];
            authenticate(&bytes, public, profile)?
        };
        ensure!(!revoked.contains(&payload.bundle_id.as_str()),
            "Licencia revocada por distribución no autorizada");
        let config: Heuristics = serde_json::from_str(&payload.heuristics_config)?;
        ensure!((2..=3).contains(&config.strategies.len())
            && config.strategies.iter().all(|s| !s.trim().is_empty() && s.len() <= 512)
            && hex::decode(&config.watermark)?.len() == 32, "Configuración Pro inválida");
        Ok(Self { path, hash: hex::encode(Sha256::digest(bytes)), payload, config })
    }
}

include!("legacy.rs");

#[cfg(test)]
include!("fixtures.rs");
