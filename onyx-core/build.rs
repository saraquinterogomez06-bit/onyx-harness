use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=BUNDLE_KEY_HEX");
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bundle.key");
    println!("cargo:rerun-if-changed={}", file.display());
    let bytes = match env::var("BUNDLE_KEY_HEX") {
        Ok(value) => {
            let value = value.trim().trim_start_matches('\u{feff}').trim();
            assert!(value.is_ascii() && value.len() == 64, "Invalid BUNDLE_KEY_HEX");
            (0..64).step_by(2).map(|i| u8::from_str_radix(&value[i..i+2],16)
                .expect("Invalid BUNDLE_KEY_HEX")).collect()
        }
        Err(env::VarError::NotPresent) => match fs::read(file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                println!("cargo:warning=Free build: supply BUNDLE_KEY_HEX to activate Pro licenses");
                Vec::new()
            }
            Err(e) => panic!("Cannot read bundle.key: {e}"),
        },
        Err(_) => panic!("Invalid BUNDLE_KEY_HEX"),
    };
    assert!(bytes.is_empty() || bytes.len()==32, "Expected 32 bytes for bundle.key");
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("profile.bin"),bytes)
        .expect("Cannot embed Pro profile");
}
