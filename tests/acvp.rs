//! NIST ACVP vectors for ML-DSA-44 (FIPS 204) and SLH-DSA-SHA2-128s (FIPS 205), run through the
//! public Rust API.
//!
//! `tests/vectors/acvp/` is a subset of usnistgov/ACVP-Server v1.1.0.44, written by
//! `scripts/acvp-vectors.py` (the script pins the commit and checks the SHA-256 of every source
//! file). Per parameter set:
//!
//! - keyGen: every case. The ACVP seed goes at the start of the 128-byte keygen entropy (ML-DSA:
//!   the 32-byte seed; SLH-DSA: SK.seed || SK.prf || PK.seed) and the rest is zero. Both keys
//!   must match byte for byte.
//! - sigGen and sigVer in pure external mode with an empty context, the mode this crate signs and
//!   verifies in: an expected signature must verify, a sigVer verdict must match, and a signature
//!   this crate makes with the ACVP secret key must verify under the ACVP public key.
//! - One valid signature from every other mode (non-empty context, pre-hash, internal interface).
//!   None may verify here: FIPS 204 and FIPS 205 put the mode and the context in front of the
//!   message, so a signature made in another mode signs different bytes.

mod common;

use bitcoinpqc::{generate_keypair, sign, verify, Algorithm, PublicKey, SecretKey, Signature};
use serde::Deserialize;

const ML_DSA_44: &str = include_str!("vectors/acvp/ml_dsa_44.json");
const SLH_DSA_SHA2_128S: &str = include_str!("vectors/acvp/slh_dsa_sha2_128s.json");

/// Keygen entropy the library requires for the post-quantum algorithms.
const KEYGEN_ENTROPY: usize = 128;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Vectors {
    parameter_set: String,
    key_gen: Vec<KeyGenCase>,
    sig_gen: Vec<SignatureCase>,
    sig_ver: Vec<SignatureCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyGenCase {
    tc_id: u32,
    /// ML-DSA: the 32-byte seed.
    seed: Option<String>,
    /// SLH-DSA: the three n-byte seeds.
    sk_seed: Option<String>,
    sk_prf: Option<String>,
    pk_seed: Option<String>,
    pk: String,
    sk: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignatureCase {
    tg_id: u32,
    tc_id: u32,
    /// `external/pure`, `external/preHash` or `internal`.
    mode: String,
    /// `None` for the internal interface, which has no context.
    context: Option<String>,
    message: String,
    pk: String,
    signature: String,
    /// sigGen: always true. sigVer: the expected result in the case's own mode.
    valid: bool,
    reason: Option<String>,
    /// Present for the sigGen cases this crate can sign.
    sk: Option<String>,
}

impl SignatureCase {
    /// Pure external mode with an empty context: what `sign` and `verify` implement.
    fn direct(&self) -> bool {
        self.mode == "external/pure" && self.context.as_deref() == Some("")
    }

    fn describe(&self, set: &str, parameter_set: &str) -> String {
        format!(
            "{parameter_set} {set} tgId {} tcId {} ({}, context {}, {})",
            self.tg_id,
            self.tc_id,
            self.mode,
            match self.context.as_deref() {
                None => "none".to_string(),
                Some("") => "empty".to_string(),
                Some(c) => format!("{} bytes", c.len() / 2),
            },
            self.reason.as_deref().unwrap_or("valid"),
        )
    }
}

fn load(json: &str, algorithm: Algorithm, parameter_set: &str) -> Vectors {
    let vectors: Vectors = serde_json::from_str(json).expect("parse ACVP vectors");
    assert_eq!(
        vectors.parameter_set, parameter_set,
        "{algorithm:?} vector file"
    );
    vectors
}

fn bytes(hex: &str) -> Vec<u8> {
    hex::decode(hex).expect("ACVP hex")
}

fn check_key_gen(algorithm: Algorithm, vectors: &Vectors) {
    assert!(!vectors.key_gen.is_empty());
    for case in &vectors.key_gen {
        let seed = match (&case.seed, &case.sk_seed, &case.sk_prf, &case.pk_seed) {
            (Some(seed), None, None, None) => bytes(seed),
            (None, Some(sk_seed), Some(sk_prf), Some(pk_seed)) => {
                [bytes(sk_seed), bytes(sk_prf), bytes(pk_seed)].concat()
            }
            _ => panic!("keyGen tcId {}: unexpected seed fields", case.tc_id),
        };
        let mut entropy = vec![0u8; KEYGEN_ENTROPY];
        entropy[..seed.len()].copy_from_slice(&seed);

        let keypair = generate_keypair(algorithm, &entropy)
            .unwrap_or_else(|e| panic!("keyGen tcId {}: {e:?}", case.tc_id));
        assert!(
            keypair.public_key.bytes == bytes(&case.pk),
            "{} keyGen tcId {}: public key",
            vectors.parameter_set,
            case.tc_id
        );
        assert!(
            keypair.secret_key.bytes == bytes(&case.sk),
            "{} keyGen tcId {}: secret key",
            vectors.parameter_set,
            case.tc_id
        );
    }
}

/// Runs every case of one sigGen or sigVer list.
fn check_signatures(algorithm: Algorithm, set: &str, vectors: &Vectors) {
    let cases = if set == "sigGen" {
        &vectors.sig_gen
    } else {
        &vectors.sig_ver
    };
    let (mut direct, mut other) = (0, 0);
    for case in cases {
        let name = case.describe(set, &vectors.parameter_set);
        let public_key = PublicKey::try_from_slice(algorithm, &bytes(&case.pk))
            .unwrap_or_else(|e| panic!("{name}: public key {e:?}"));
        let message = bytes(&case.message);
        // Built directly so a wrong-length signature reaches the library.
        let signature = Signature {
            algorithm,
            bytes: bytes(&case.signature),
        };

        let expected = case.direct() && case.valid;
        let verdict = verify(&public_key, &message, &signature);
        assert_eq!(
            verdict.is_ok(),
            expected,
            "{name}: verify returned {verdict:?}"
        );

        if case.direct() {
            direct += 1;
        } else {
            assert!(case.valid, "{name}: other modes keep valid signatures only");
            other += 1;
        }

        if let Some(sk) = &case.sk {
            assert!(case.direct(), "{name}: secret key outside the direct cases");
            let secret_key = SecretKey::try_from_slice(algorithm, &bytes(sk))
                .unwrap_or_else(|e| panic!("{name}: secret key {e:?}"));
            let ours = sign(&secret_key, &message).unwrap_or_else(|e| panic!("{name}: sign {e:?}"));
            assert_eq!(
                ours.bytes.len(),
                signature.bytes.len(),
                "{name}: signature length"
            );
            verify(&public_key, &message, &ours)
                .unwrap_or_else(|e| panic!("{name}: our signature with the ACVP key: {e:?}"));
        }
    }
    assert!(
        direct > 0,
        "{} {set}: no direct cases",
        vectors.parameter_set
    );
    assert!(
        other > 0,
        "{} {set}: no cases from other modes",
        vectors.parameter_set
    );
}

integration_test! {
fn acvp_ml_dsa_44_key_gen() {
    let vectors = load(ML_DSA_44, Algorithm::ML_DSA_44, "ML-DSA-44");
    check_key_gen(Algorithm::ML_DSA_44, &vectors);
}
}

integration_test! {
fn acvp_ml_dsa_44_sig_gen() {
    let vectors = load(ML_DSA_44, Algorithm::ML_DSA_44, "ML-DSA-44");
    check_signatures(Algorithm::ML_DSA_44, "sigGen", &vectors);
}
}

integration_test! {
fn acvp_ml_dsa_44_sig_ver() {
    let vectors = load(ML_DSA_44, Algorithm::ML_DSA_44, "ML-DSA-44");
    check_signatures(Algorithm::ML_DSA_44, "sigVer", &vectors);
}
}

integration_test! {
fn acvp_slh_dsa_sha2_128s_key_gen() {
    let vectors = load(SLH_DSA_SHA2_128S, Algorithm::SLH_DSA_SHA2_128S, "SLH-DSA-SHA2-128s");
    check_key_gen(Algorithm::SLH_DSA_SHA2_128S, &vectors);
}
}

integration_test! {
fn acvp_slh_dsa_sha2_128s_sig_gen() {
    let vectors = load(SLH_DSA_SHA2_128S, Algorithm::SLH_DSA_SHA2_128S, "SLH-DSA-SHA2-128s");
    check_signatures(Algorithm::SLH_DSA_SHA2_128S, "sigGen", &vectors);
}
}

integration_test! {
fn acvp_slh_dsa_sha2_128s_sig_ver() {
    let vectors = load(SLH_DSA_SHA2_128S, Algorithm::SLH_DSA_SHA2_128S, "SLH-DSA-SHA2-128s");
    check_signatures(Algorithm::SLH_DSA_SHA2_128S, "sigVer", &vectors);
}
}
