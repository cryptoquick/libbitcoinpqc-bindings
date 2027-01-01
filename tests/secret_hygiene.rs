mod common;

use bitcoinpqc::{Algorithm, KeyPair, PublicKey, SecretKey};
use hex::encode as hex_encode;

fn lib_rs_source() -> &'static str {
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
}

fn distinctive_secret_bytes() -> Vec<u8> {
    (0u8..32).collect()
}

fn distinctive_secret_key() -> SecretKey {
    SecretKey {
        algorithm: Algorithm::SECP256K1_SCHNORR,
        bytes: distinctive_secret_bytes(),
    }
}

fn distinctive_keypair() -> KeyPair {
    KeyPair {
        public_key: PublicKey {
            algorithm: Algorithm::SECP256K1_SCHNORR,
            bytes: vec![0xCDu8; 32],
        },
        secret_key: distinctive_secret_key(),
    }
}

fn assert_debug_redacts_secret(debug: &str, secret_bytes: &[u8]) {
    let leaked_vec = format!("{secret_bytes:?}");
    assert!(
        !debug.contains(&leaked_vec),
        "Debug must not contain secret bytes {leaked_vec}, got {debug}"
    );
    let leaked_hex = hex_encode(secret_bytes);
    assert!(
        !debug.to_ascii_lowercase().contains(&leaked_hex),
        "Debug must not contain secret hex {leaked_hex}, got {debug}"
    );
    assert!(
        debug.contains("REDACTED"),
        "Debug must redact secret bytes, got {debug}"
    );
}

integration_test! {
fn secret_key_debug_redacts_bytes() {
    let secret = distinctive_secret_key();
    let secret_bytes = secret.bytes.clone();
    let debug = format!("{:?}", secret);
    assert_debug_redacts_secret(&debug, &secret_bytes);
}
}

integration_test! {
fn keypair_debug_redacts_secret_bytes() {
    let keypair = distinctive_keypair();
    let secret_bytes = keypair.secret_key.bytes.clone();
    let debug = format!("{:?}", keypair);
    assert_debug_redacts_secret(&debug, &secret_bytes);
}
}

integration_test! {
fn secret_key_and_keypair_keep_clone() {
    let secret = distinctive_secret_key();
    let cloned_secret = secret.clone();
    assert_eq!(cloned_secret.algorithm, secret.algorithm);

    let keypair = distinctive_keypair();
    let cloned_keypair = keypair.clone();
    assert_eq!(cloned_keypair.public_key, keypair.public_key);
}
}

integration_test! {
fn secret_key_drop_calls_zeroize_not_fill() {
    let src = lib_rs_source();
    assert!(
        src.contains("zeroize::Zeroize::zeroize(&mut self.bytes)"),
        "SecretKey Drop must call zeroize::Zeroize::zeroize(&mut self.bytes)"
    );
    assert!(
        !src.contains("self.bytes.fill(0)"),
        "SecretKey Drop must not zero with fill(0)"
    );
    assert!(
        !src.contains("Consider using crates like `zeroize`"),
        "SecretKey Drop must not keep the comment that considers zeroize"
    );
}
}

integration_test! {
fn keypair_has_no_fighting_drop_impl() {
    let src = lib_rs_source();
    assert!(
        src.contains("pub secret_key: SecretKey"),
        "KeyPair must contain a SecretKey so dropping the pair zeros the secret"
    );
    assert!(
        !src.contains("impl Drop for KeyPair"),
        "KeyPair must not implement Drop that fights SecretKey Drop"
    );
}
}

integration_test! {
fn secret_key_and_keypair_do_not_derive_leaky_traits() {
    let src = lib_rs_source();
    let leaky = "#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]";
    assert!(
        !src.contains(&format!(
            "{leaky}\n#[cfg_attr(feature = \"serde\", derive(Serialize, Deserialize))]\npub struct SecretKey"
        )),
        "SecretKey must not derive Debug, PartialEq, Eq, PartialOrd, Ord, or Hash"
    );
    assert!(
        !src.contains(&format!(
            "{leaky}\n#[cfg_attr(feature = \"serde\", derive(Serialize, Deserialize))]\npub struct KeyPair"
        )),
        "KeyPair must not derive Debug, PartialEq, Eq, PartialOrd, Ord, or Hash"
    );
    assert!(
        src.contains(
            "#[derive(Clone)]\n#[cfg_attr(feature = \"serde\", derive(Serialize, Deserialize))]\npub struct SecretKey"
        ),
        "SecretKey must keep Clone"
    );
    assert!(
        src.contains(
            "#[derive(Clone)]\n#[cfg_attr(feature = \"serde\", derive(Serialize, Deserialize))]\npub struct KeyPair"
        ),
        "KeyPair must keep Clone"
    );
    assert!(
        src.contains(&format!(
            "{leaky}\n#[cfg_attr(feature = \"serde\", derive(Serialize, Deserialize))]\npub struct PublicKey"
        )),
        "PublicKey must keep its current derives"
    );
    assert!(
        src.contains(&format!(
            "{leaky}\n#[cfg_attr(feature = \"serde\", derive(Serialize, Deserialize))]\npub struct Signature"
        )),
        "Signature must keep its current derives"
    );
}
}
