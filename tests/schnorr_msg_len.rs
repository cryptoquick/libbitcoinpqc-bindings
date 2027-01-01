mod common;

use bitcoinpqc::{generate_keypair, sign, verify, Algorithm, KeyPair, PqcError};

fn schnorr_keypair() -> KeyPair {
    let mut secret = [0u8; 32];
    secret[31] = 1;
    generate_keypair(Algorithm::SECP256K1_SCHNORR, &secret)
        .expect("generate SECP256K1_SCHNORR keypair")
}

fn signed_32() -> (KeyPair, [u8; 32], bitcoinpqc::Signature) {
    let keypair = schnorr_keypair();
    let message = [0x42u8; 32];
    let signature = sign(&keypair.secret_key, &message).expect("sign 32-byte message");
    (keypair, message, signature)
}

integration_test! {
fn schnorr_sign_rejects_0_byte_message() {
    let keypair = schnorr_keypair();
    let message: [u8; 0] = [];
    assert_eq!(
        sign(&keypair.secret_key, &message),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_sign_rejects_31_byte_message() {
    let keypair = schnorr_keypair();
    let message = [0x42u8; 31];
    assert_eq!(
        sign(&keypair.secret_key, &message),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_sign_rejects_33_byte_message() {
    let keypair = schnorr_keypair();
    let message = [0x42u8; 33];
    assert_eq!(
        sign(&keypair.secret_key, &message),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_sign_rejects_64_byte_message() {
    let keypair = schnorr_keypair();
    let message = [0x42u8; 64];
    assert_eq!(
        sign(&keypair.secret_key, &message),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_verify_rejects_0_byte_message() {
    let (keypair, _, signature) = signed_32();
    let message: [u8; 0] = [];
    assert_eq!(
        verify(&keypair.public_key, &message, &signature),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_verify_rejects_31_byte_prefix_of_signed_message() {
    let (keypair, message, signature) = signed_32();
    let message_31 = &message[..31];
    assert_eq!(message_31.len(), 31);
    assert_eq!(
        verify(&keypair.public_key, message_31, &signature),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_verify_rejects_33_byte_extension_of_signed_message() {
    let (keypair, message, signature) = signed_32();
    let mut message_33 = message.to_vec();
    message_33.push(0x00);
    assert_eq!(message_33.len(), 33);
    assert_eq!(
        verify(&keypair.public_key, &message_33, &signature),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_verify_rejects_64_byte_extension_of_signed_message() {
    let (keypair, message, signature) = signed_32();
    let mut message_64 = message.to_vec();
    message_64.extend_from_slice(&[0x01u8; 32]);
    assert_eq!(message_64.len(), 64);
    assert_eq!(
        verify(&keypair.public_key, &message_64, &signature),
        Err(PqcError::BadArgument)
    );
}
}

integration_test! {
fn schnorr_sign_verify_exact_32_byte_message() {
    let (keypair, message, signature) = signed_32();
    assert_eq!(message.len(), 32);
    verify(&keypair.public_key, &message, &signature)
        .expect("32-byte Schnorr sign/verify must succeed");
}
}
