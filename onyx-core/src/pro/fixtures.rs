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


#[test]
#[ignore = "Requires the issuer's local private.key and bundle.key"]
fn issuer_round_trip() -> Result<()> {
    let issuer = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let signer = SigningKey::from_bytes(&std::fs::read(issuer.join("private.key"))?
        .try_into().map_err(|_| anyhow::anyhow!("Formato de clave privada inválido"))?);
    ensure!(signer.verifying_key().to_bytes() == PUBLIC_KEY_BYTES, "Firmante distinto");
    ensure!(std::fs::read(issuer.join("onyx-auto-deliver/src/public.key"))? == PUBLIC_KEY_BYTES,
        "Clave del emisor distinta");
    ensure!(std::fs::read(issuer.join("bundle.key"))? == BUNDLE_KEY, "Perfil distinto");
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("pro.bundle");
    let payload = ProBundlePayload {
        bundle_id: "transient-validation".into(),
        buyer_email: "test@example.org".into(),
        issued_at: Utc::now().to_rfc3339(),
        plan_type: "monthly".into(),
        expires_at: None,
        heuristics_config: serde_json::json!({
            "strategies":["A","B"], "watermark": hex::encode([1;32])
        }).to_string(),
    };
    let issued = DateTime::parse_from_rfc3339(&payload.issued_at)?;
    let payload = ProBundlePayload {
        expires_at: Some((issued + chrono::Duration::days(32)).to_rfc3339()), ..payload
    };
    let mut packet = seal(&payload, &signer, BUNDLE_KEY)?;
    std::fs::write(&path, [b"\xef\xbb\xbf \r\n".as_slice(), &packet, b" \r\n"].concat())?;
    let verified = Bundle::open(&path)?;
    assert!(verified.bytes == packet);
    ensure!(Bundle::verify(&path,&PUBLIC_KEY_BYTES,&[&payload.bundle_id]).is_err(),"Se aceptó un módulo revocado");
    let cfg = Config {
        pro_sha256: Some(verified.hash.clone()),
        pro_bundle: Some(verified.persist(dir.path())?),
        ..Default::default()
    };
    let mut legal = Legal::default();
    legal.accept(dir.path(), None)?;
    legal.accept(dir.path(), Some(crate::legal::PHRASE))?;
    let license = License::load(&cfg, &legal)?.unwrap();
    assert!(license.active() && license.strategies().len() == 2);
    packet[40] ^= 1;
    std::fs::write(&path, packet)?;
    assert!(matches!(Bundle::open(&path),Err(e) if e.to_string().contains("Firma")));
    let expired = Utc::now() - chrono::Duration::days(35);
    let expired = ProBundlePayload {
        issued_at: expired.to_rfc3339(),
        expires_at: Some((expired + chrono::Duration::days(32)).to_rfc3339()),
        ..payload
    };
    assert!(matches!(expired.validate(),Err(e) if e.to_string()==EXPIRED));
    std::fs::write(&path, b"\xef\xbb\xbf \r\n{broken}\r\n")?;
    assert!(matches!(Bundle::open(&path),Err(e) if e.to_string().contains("Formato")));
    if let Some(sample) = std::env::var_os("ONYX_ISSUED_SAMPLE") {
        Bundle::open(Path::new(&sample))?;
    }
    Ok(())
}
