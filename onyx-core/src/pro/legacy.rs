// The v1 verifier is read-only and pinned to the original public key.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyPayload {
    pub bundle_id: String,
    pub buyer_email: String,
    pub issued_at: String,
    pub heuristics_config: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyBundle {
    pub payload: LegacyPayload,
    pub signature_hex: String,
}

impl LegacyPayload {
    pub fn message(&self) -> Result<Vec<u8>> {
        let mut bytes = b"OnyxHarness/pro.bundle/v1\0".to_vec();
        serde_json::to_writer(&mut bytes, self)?;
        Ok(bytes)
    }
}

fn authenticate_legacy(bytes: &[u8]) -> Result<ProBundlePayload> {
    let public: &[u8; 32] = &include!("public_key.rs");
    ensure!(public != &[0; 32], "Falta incrustar la clave pública del creador");
    let key = VerifyingKey::from_bytes(public)?;
    let bundle: LegacyBundle = serde_json::from_slice(bytes).context("Formato Pro inválido")?;
    // The issuer signs the canonical payload, independent of JSON indentation.
    let raw = hex::decode(&bundle.signature_hex).context("Formato de firma inválido")?;
    ensure!(hex::encode(&raw) == bundle.signature_hex, "Firma no canónica");
    let signature = Signature::from_slice(&raw)?;
    key.verify_strict(&bundle.payload.message()?, &signature)
        .context("Firma de pro.bundle no válida")?;
    let old = bundle.payload;
    let payload = ProBundlePayload {
        bundle_id: old.bundle_id,
        buyer_email: old.buyer_email,
        issued_at: old.issued_at,
        heuristics_config: old.heuristics_config,
        plan_type: "lifetime".into(),
        expires_at: None,
    };
    payload.validate()?;
    Ok(payload)
}
