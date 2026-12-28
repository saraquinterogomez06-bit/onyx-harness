fn test_profile() -> &'static [u8; 32] {
    static PROFILE: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    PROFILE.get_or_init(rand::random)
}

#[cfg(test)]
fn testing_key() -> &'static ed25519_dalek::SigningKey {
    static KEY: std::sync::OnceLock<ed25519_dalek::SigningKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng))
}

#[cfg(test)]
pub fn fixture() -> Result<Vec<u8>> {
    let payload = ProBundlePayload {
        bundle_id: "fixture-bundle".into(),
        buyer_email: "buyer@example.org".into(),
        issued_at: chrono::Utc::now().to_rfc3339(),
        plan_type: "lifetime".into(),
        expires_at: None,
        heuristics_config: serde_json::json!({
            "strategies":["A","B"], "watermark": hex::encode(rand::random::<[u8;32]>())
        }).to_string(),
    };
    seal(&payload, testing_key(), test_profile())
}

#[test]
fn offline_revocation_and_nda() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("pro.bundle");
    let bytes = fixture()?;
    std::fs::write(&path, &bytes)?;
    assert!(authenticate(&bytes, &PUBLIC_KEY_BYTES, test_profile()).is_err());
    let key = testing_key().verifying_key().to_bytes();
    assert!(matches!(Bundle::verify(&path, &key, &["fixture-bundle"]), Err(e) if e.to_string().contains("revocada")));
    let cfg = Config {
        pro_sha256: Some(Bundle::open(&path)?.hash),
        pro_bundle: Some(path),
        ..Default::default()
    };
    let mut legal = Legal::default();
    legal.accept(dir.path(), None)?;
    assert!(License::load(&cfg, &legal).is_err());
    legal.accept(dir.path(), Some(crate::legal::PHRASE))?;
    assert!(License::load(&cfg, &legal)?.unwrap().label().contains("fixture-bundle"));
    legal.pro_nda_accepted = false;
    assert!(License::load(&cfg, &legal).is_err());
    Ok(())
}

