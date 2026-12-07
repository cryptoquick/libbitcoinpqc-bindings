//! Cross-implementation conformance: libbitcoinpqc against a second implementation of FIPS 204 and
//! FIPS 205, qstate's single-algorithm suites (RustCrypto `ml-dsa` and `slh-dsa`).
//!
//! Covers both post-quantum algorithms this crate supports. qstate has no secp256k1; the BIP 340
//! vectors in `algorithm_tests.rs` cover it.
//!
//! qstate signs a framed message, not the raw one (the `qstate::hybrid` module docs give the
//! framing): `"qstate/v1/" || "hybrid-sig" || 0x00 || version || suite code || len(msg) || msg`,
//! with `len(msg)` as 8 bytes little-endian.
//! [`framed`] builds those bytes and libbitcoinpqc signs and verifies them as its message, so both
//! implementations produce and check plain FIPS 204/205 signatures (pure mode, empty context) over
//! the same input:
//!
//! - signatures from libbitcoinpqc verify under qstate, and qstate's verify under libbitcoinpqc;
//! - both report the same key and signature sizes;
//! - both reject the same malformed and edge-length inputs.
//!
//! Native only: qstate is not built for wasm32.
#![cfg(not(target_arch = "wasm32"))]

use bitcoinpqc::{
    generate_keypair, public_key_size, sign, signature_size, verify, Algorithm, PublicKey,
    Signature,
};
use qstate::{
    HybridPublicKey, HybridSecretKey, HybridSignature, MasterSeed, MlDsaLevel, SignatureSuite,
    SlhDsaParams,
};
use rand::{rng, RngExt};

/// One parameter set and its two implementations.
struct Pair {
    algorithm: Algorithm,
    suite: SignatureSuite,
    /// Byte offsets inside the signature, one per encoded component.
    signature_parts: &'static [(&'static str, usize)],
    /// Byte offsets inside the public key, one per encoded component.
    public_key_parts: &'static [(&'static str, usize)],
}

const PAIRS: [Pair; 2] = [
    Pair {
        algorithm: Algorithm::ML_DSA_44,
        suite: SignatureSuite::MlDsaOnly(MlDsaLevel::MlDsa44),
        // FIPS 204 sigEncode: c~ (32 bytes) || z (4 x 576) || h (omega + k = 84).
        signature_parts: &[("c~", 0), ("z", 32 + 1152), ("h", 2336)],
        // pkEncode: rho (32 bytes) || t1 (4 x 320).
        public_key_parts: &[("rho", 0), ("t1", 32 + 640)],
    },
    Pair {
        algorithm: Algorithm::SLH_DSA_SHA2_128S,
        suite: SignatureSuite::SlhDsaOnly(SlhDsaParams::Sha2_128s),
        // FIPS 205: R (16 bytes) || SIG_FORS (14 x 13 x 16) || SIG_HT (7 x 44 x 16).
        signature_parts: &[("R", 0), ("SIG_FORS", 16 + 1456), ("SIG_HT", 2928 + 2464)],
        // PK.seed (16 bytes) || PK.root (16 bytes).
        public_key_parts: &[("PK.seed", 0), ("PK.root", 16)],
    },
];

/// The message bytes qstate hands to FIPS 204/205 for `msg` under `suite`.
fn framed(suite: SignatureSuite, msg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(31 + msg.len());
    out.extend_from_slice(qstate::hash::TAG_PREFIX);
    out.extend_from_slice(b"hybrid-sig");
    out.push(0);
    out.push(qstate::hybrid::SIGNATURE_VERSION);
    out.push(suite.code());
    out.extend_from_slice(&(msg.len() as u64).to_le_bytes());
    out.extend_from_slice(msg);
    out
}

/// A raw FIPS public key in qstate's encoding (version || suite code || key).
fn qstate_public_key(suite: SignatureSuite, public_key: &[u8]) -> qstate::Result<HybridPublicKey> {
    let mut encoded = vec![qstate::keys::PUBLIC_KEY_VERSION, suite.code()];
    encoded.extend_from_slice(public_key);
    HybridPublicKey::from_bytes(&encoded)
}

/// A raw FIPS signature as a qstate signature. Built field by field, so qstate's own length check
/// runs on wrong-length input.
fn qstate_signature(suite: SignatureSuite, signature: &[u8]) -> HybridSignature {
    let (ml_dsa, slh_dsa) = match suite {
        SignatureSuite::MlDsaOnly(_) => (signature.to_vec(), Vec::new()),
        SignatureSuite::SlhDsaOnly(_) => (Vec::new(), signature.to_vec()),
        SignatureSuite::Hybrid { .. } => unreachable!("single-algorithm suites only"),
    };
    HybridSignature {
        suite,
        ml_dsa,
        slh_dsa,
    }
}

/// Verdicts (libbitcoinpqc, qstate) for raw FIPS key and signature bytes over `msg`.
fn verdicts(pair: &Pair, public_key: &[u8], msg: &[u8], signature: &[u8]) -> (bool, bool) {
    // Built directly so wrong-length input reaches the library's own checks.
    let ours = verify(
        &PublicKey {
            algorithm: pair.algorithm,
            bytes: public_key.to_vec(),
        },
        &framed(pair.suite, msg),
        &Signature {
            algorithm: pair.algorithm,
            bytes: signature.to_vec(),
        },
    )
    .is_ok();
    let theirs = qstate_public_key(pair.suite, public_key)
        .is_ok_and(|pk| qstate::verify(&pk, msg, b"", &qstate_signature(pair.suite, signature)));
    (ours, theirs)
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    rng().fill(&mut bytes[..]);
    bytes
}

/// Message lengths around the 32-byte sighash, plus empty and long.
const MESSAGE_LENGTHS: [usize; 7] = [0, 1, 31, 32, 33, 1000, 65_536];

/// libbitcoinpqc key pair and signature over the framed `msg`: (public key, signature).
fn libbitcoinpqc_signed(pair: &Pair, msg: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let keypair = generate_keypair(pair.algorithm, &random_bytes(128)).expect("keygen");
    let signature = sign(&keypair.secret_key, &framed(pair.suite, msg)).expect("sign");
    (keypair.public_key.bytes.clone(), signature.bytes)
}

#[test]
fn sizes_agree() {
    for pair in &PAIRS {
        let (pk_len, sig_len) = match pair.suite {
            SignatureSuite::MlDsaOnly(level) => (level.verifying_key_len(), level.signature_len()),
            SignatureSuite::SlhDsaOnly(params) => {
                (params.verifying_key_len(), params.signature_len())
            }
            SignatureSuite::Hybrid { .. } => unreachable!(),
        };
        assert_eq!(public_key_size(pair.algorithm), pk_len, "{}", pair.suite);
        assert_eq!(signature_size(pair.algorithm), sig_len, "{}", pair.suite);
    }
}

#[test]
fn libbitcoinpqc_signatures_verify_under_qstate() {
    for pair in &PAIRS {
        // SLH-DSA signing is slow in debug builds: three lengths instead of all.
        let lengths: &[usize] = match pair.suite {
            SignatureSuite::SlhDsaOnly(_) => &[0, 32, 1000],
            _ => &MESSAGE_LENGTHS,
        };
        for &len in lengths {
            let msg = random_bytes(len);
            let (pk, sig) = libbitcoinpqc_signed(pair, &msg);
            assert_eq!(
                verdicts(pair, &pk, &msg, &sig),
                (true, true),
                "{} libbitcoinpqc signature, {len}-byte message",
                pair.suite
            );
        }
    }
}

#[test]
fn qstate_signatures_verify_under_libbitcoinpqc() {
    for pair in &PAIRS {
        // SLH-DSA through qstate takes seconds per signature in debug builds: one key, one message.
        let lengths: &[usize] = match pair.suite {
            SignatureSuite::SlhDsaOnly(_) => &[32],
            _ => &MESSAGE_LENGTHS,
        };
        for &len in lengths {
            let seed = MasterSeed::from_slice(&random_bytes(32)).expect("seed");
            let secret_key = HybridSecretKey::from_seed(&seed, pair.suite);
            let public_key = secret_key.public_key();
            let msg = random_bytes(len);
            let signature = secret_key.sign(&msg, b"").expect("qstate sign");

            let (pk, sig) = match pair.suite {
                SignatureSuite::MlDsaOnly(_) => (public_key.ml_dsa_bytes(), &signature.ml_dsa),
                _ => (public_key.slh_dsa_bytes(), &signature.slh_dsa),
            };
            assert_eq!(pk.len(), public_key_size(pair.algorithm), "{}", pair.suite);
            assert_eq!(sig.len(), signature_size(pair.algorithm), "{}", pair.suite);
            assert_eq!(
                verdicts(pair, pk, &msg, sig),
                (true, true),
                "{} qstate signature, {len}-byte message",
                pair.suite
            );
        }
    }
}

/// One way to break a valid (public key, message, signature) triple.
struct Mutation {
    name: String,
    public_key: Vec<u8>,
    msg: Vec<u8>,
    signature: Vec<u8>,
}

fn flip(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] ^= 0x01;
    out
}

fn mutations(pair: &Pair, pk: &[u8], msg: &[u8], sig: &[u8]) -> Vec<Mutation> {
    let mut out = Vec::new();
    let mut add = |name: String, public_key: Vec<u8>, msg: Vec<u8>, signature: Vec<u8>| {
        out.push(Mutation {
            name,
            public_key,
            msg,
            signature,
        })
    };
    let same = |s: &[u8]| s.to_vec();

    // Signature: every encoded component, both ends, lengths, constant fills.
    for &(part, at) in pair.signature_parts {
        add(
            format!("signature bit flip in {part}"),
            same(pk),
            same(msg),
            flip(sig, at),
        );
    }
    let last = sig.len() - 1;
    add(
        "signature last bit flip".into(),
        same(pk),
        same(msg),
        flip(sig, last),
    );
    add(
        "signature one byte short".into(),
        same(pk),
        same(msg),
        sig[..last].to_vec(),
    );
    add(
        "signature one byte long".into(),
        same(pk),
        same(msg),
        [sig, &[0]].concat(),
    );
    add(
        "signature doubled".into(),
        same(pk),
        same(msg),
        [sig, sig].concat(),
    );
    add("empty signature".into(), same(pk), same(msg), Vec::new());
    add(
        "all-zero signature".into(),
        same(pk),
        same(msg),
        vec![0; sig.len()],
    );
    add(
        "all-0xff signature".into(),
        same(pk),
        same(msg),
        vec![0xff; sig.len()],
    );

    if let SignatureSuite::MlDsaOnly(_) = pair.suite {
        // FIPS 204 HintBitUnpack must reject a malformed hint, and z must stay in range.
        let hint = 2336;
        let (omega, k) = (80, 4);
        let mut counts_too_high = sig.to_vec();
        counts_too_high[hint + omega + k - 1] = (omega + 1) as u8;
        add(
            "hint count above omega".into(),
            same(pk),
            same(msg),
            counts_too_high,
        );

        let mut counts_decreasing = sig.to_vec();
        counts_decreasing[hint + omega] = omega as u8;
        counts_decreasing[hint + omega + 1] = 0;
        add(
            "hint counts decreasing".into(),
            same(pk),
            same(msg),
            counts_decreasing,
        );

        let mut unused_index_set = sig.to_vec();
        let used = sig[hint + omega + k - 1] as usize;
        if used < omega {
            unused_index_set[hint + omega - 1] ^= 0x01;
            add(
                "nonzero unused hint index".into(),
                same(pk),
                same(msg),
                unused_index_set,
            );
        }

        let mut z_zero = sig.to_vec();
        z_zero[32..2336].fill(0);
        add(
            "z all zero (out of range)".into(),
            same(pk),
            same(msg),
            z_zero,
        );
    }

    // Public key: every component, lengths.
    for &(part, at) in pair.public_key_parts {
        add(
            format!("public key bit flip in {part}"),
            flip(pk, at),
            same(msg),
            same(sig),
        );
    }
    add(
        "public key one byte short".into(),
        pk[..pk.len() - 1].to_vec(),
        same(msg),
        same(sig),
    );
    add(
        "public key one byte long".into(),
        [pk, &[0]].concat(),
        same(msg),
        same(sig),
    );
    add("empty public key".into(), Vec::new(), same(msg), same(sig));

    // Message.
    add(
        "message one byte long".into(),
        same(pk),
        [msg, &[0]].concat(),
        same(sig),
    );
    if !msg.is_empty() {
        add(
            "message bit flip".into(),
            same(pk),
            flip(msg, msg.len() / 2),
            same(sig),
        );
        add(
            "message one byte short".into(),
            same(pk),
            msg[..msg.len() - 1].to_vec(),
            same(sig),
        );
        add("empty message".into(), same(pk), Vec::new(), same(sig));
    }
    out
}

#[test]
fn malformed_inputs_rejected_by_both() {
    let mut mismatches = Vec::new();
    for pair in &PAIRS {
        for len in [0, 32] {
            let msg = random_bytes(len);
            let (pk, sig) = libbitcoinpqc_signed(pair, &msg);
            assert_eq!(
                verdicts(pair, &pk, &msg, &sig),
                (true, true),
                "{} unmodified, {len}-byte message",
                pair.suite
            );
            for m in mutations(pair, &pk, &msg, &sig) {
                let got = verdicts(pair, &m.public_key, &m.msg, &m.signature);
                if got != (false, false) {
                    mismatches.push(format!(
                        "{}, {len}-byte message, {}: libbitcoinpqc accepted {}, qstate accepted {}",
                        pair.suite, m.name, got.0, got.1
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn signatures_do_not_cross_parameter_sets() {
    let (ml, slh) = (&PAIRS[0], &PAIRS[1]);
    let msg = random_bytes(32);
    let (ml_pk, ml_sig) = libbitcoinpqc_signed(ml, &msg);
    let (slh_pk, slh_sig) = libbitcoinpqc_signed(slh, &msg);
    for (pair, pk, sig) in [(ml, &ml_pk, &slh_sig), (slh, &slh_pk, &ml_sig)] {
        assert_eq!(
            verdicts(pair, pk, &msg, sig),
            (false, false),
            "{} key with the other algorithm's signature",
            pair.suite
        );
    }
}
