use anyhow::{ensure, Context, Result};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload}, ChaCha20Poly1305, Nonce,
};
use ed25519_dalek::{Signature, VerifyingKey};
#[cfg(test)]
use ed25519_dalek::{Signer, SigningKey};
use chrono::{DateTime, Utc};
#[cfg(test)]
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};
use serde::{Deserialize, Serialize};
use std::path::Path;


const MAGIC: &[u8] = b"ONYX-PRO\x02";
const NONCE_SIZE: usize = 12;
const SIGNATURE_SIZE: usize = 64;
const TAG_SIZE: usize = 16;
pub const EXPIRED: &str = "Suscripción mensual expirada — renueva tu licencia";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProBundlePayload {
    pub bundle_id: String,
    pub buyer_email: String,
    pub issued_at: String,
    pub plan_type: String,
    pub expires_at: Option<String>,
    pub heuristics_config: String,
}

impl ProBundlePayload {
    pub fn check_at(&self, now: DateTime<Utc>) -> Result<()> {
        let issued = DateTime::parse_from_rfc3339(&self.issued_at)?.with_timezone(&Utc);
        ensure!(issued <= now, "La licencia aún no es válida");
        match (self.plan_type.as_str(), self.expires_at.as_deref()) {
            ("lifetime", None) => Ok(()),
            ("monthly", Some(raw)) => {
                let end = DateTime::parse_from_rfc3339(raw)?.with_timezone(&Utc);
                ensure!(issued.checked_add_signed(chrono::Duration::days(32)) == Some(end),
                    "Periodo mensual inválido");
                ensure!(now < end, "{}", EXPIRED);
                Ok(())
            }
            _ => anyhow::bail!("Plan o vencimiento inválido"),
        }
    }

    pub fn validate(&self) -> Result<()> {
        ensure!((1..=128).contains(&self.bundle_id.len())
            && self.bundle_id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b)),
            "ID de compra no válido");
        let (local, domain) = self.buyer_email.split_once('@').context("Correo no válido")?;
        ensure!(!local.is_empty() && !domain.is_empty() && !domain.contains('@')
            && self.buyer_email.len() <= 254
            && self.buyer_email.bytes().all(|c| c.is_ascii_graphic()), "Correo no válido");
        self.check_at(Utc::now())
    }
}

pub fn read_bundle(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).context("No se pudo leer pro.bundle")?;
    ensure!(file.metadata()?.is_file(), "Se requiere un archivo regular");
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 65536, "Módulo demasiado grande");
    Ok(bytes)
}

// v2: versioned header | 96-bit nonce | ciphertext and tag | Ed25519 signature.
// Derive a separate AEAD key per nonce. The signing secret never enters the app.
fn cipher(secret: &[u8], nonce: &[u8]) -> Result<ChaCha20Poly1305> {
    ensure!(secret.len() == 32, "Falta la clave de cifrado Pro en esta distribución");
    let key = Sha256::new().chain_update(b"onyx/pro.bundle/v2/key\0")
        .chain_update(secret).chain_update(nonce).finalize();
    Ok(ChaCha20Poly1305::new(&key))
}

#[cfg(test)]
fn seal(payload: &ProBundlePayload, signer: &SigningKey, secret: &[u8]) -> Result<Vec<u8>> {
    payload.validate()?;
    let mut nonce = [0u8; NONCE_SIZE];
    OsRng.try_fill_bytes(&mut nonce).map_err(|_| anyhow::anyhow!("No se pudo generar el nonce"))?;
    let mut packet = MAGIC.to_vec();
    packet.extend_from_slice(&nonce);
    let plain = serde_json::to_vec(payload)?;
    let encrypted = cipher(secret, &nonce)?.encrypt(Nonce::from_slice(&nonce),
        Payload { msg: &plain, aad: &packet }).map_err(|_| anyhow::anyhow!("Error de cifrado Pro"))?;
    packet.extend_from_slice(&encrypted);
    let signature = signer.sign(&packet);
    packet.extend_from_slice(&signature.to_bytes());
    ensure!(packet.len() <= 65536, "Módulo demasiado grande");
    Ok(packet)
}

pub fn authenticate(bytes: &[u8], public: &[u8; 32], secret: &[u8]) -> Result<ProBundlePayload> {
    let header = MAGIC.len() + NONCE_SIZE;
    ensure!((header + TAG_SIZE + SIGNATURE_SIZE..=65536).contains(&bytes.len())
        && bytes.starts_with(MAGIC), "Formato Pro inválido");
    let (packet, signature) = bytes.split_at(bytes.len() - SIGNATURE_SIZE);
    VerifyingKey::from_bytes(public)?.verify_strict(packet, &Signature::from_slice(signature)?)
        .context("Firma de pro.bundle no válida")?;
    let (prefix, ciphertext) = packet.split_at(header);
    let nonce = &prefix[MAGIC.len()..];
    let clear = cipher(secret, nonce)?.decrypt(Nonce::from_slice(nonce),
        Payload { msg: ciphertext, aad: prefix }).map_err(|_| anyhow::anyhow!("No se pudo descifrar pro.bundle"))?;
    let payload: ProBundlePayload = serde_json::from_slice(&clear).context("Formato Pro inválido")?;
    payload.validate()?;
    Ok(payload)
}
