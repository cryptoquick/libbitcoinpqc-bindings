//! Benchmarks for every signature algorithm `bitcoinpqc` supports (secp256k1 Schnorr, ML-DSA-44,
//! SLH-DSA-SHA2-128s), a second implementation of the post-quantum ones, and the generator for
//! `benches/REPORT.md`.
//!
//! Two implementations:
//! - `libbitcoinpqc`: this crate, through the public Rust API. Every timing includes what a caller
//!   pays: the FFI call, allocating the returned buffers, and zeroizing secret keys on drop.
//! - `qstate`: qstate's single-algorithm suites, which run RustCrypto `ml-dsa` and `slh-dsa`. It
//!   also covers the parameter sets libbitcoinpqc does not implement: ML-DSA-65 and ML-DSA-87, and
//!   SLH-DSA-SHA2 128f, 192s, 192f, 256s and 256f.
//!
//! What keeps the numbers honest:
//! - Messages are 32-byte sighashes, which is what tapscript signs. `SECP256K1_SCHNORR` signs
//!   exactly 32 bytes.
//! - Signing rotates through distinct messages. ML-DSA signing in libbitcoinpqc is deterministic
//!   (`rnd` = SHAKE256(sk || m)), so one fixed message repeats the same number of rejection rounds
//!   on every call: it measures a single draw from a distribution whose mean is 4.25 rounds for
//!   ML-DSA-44 (FIPS 204, Table 1).
//! - Key generation rotates through entropy made before timing starts.
//! - Verification rotates through distinct valid signatures and starts from the encoded public key
//!   in both implementations: libbitcoinpqc decodes it in every call, and qstate's
//!   `HybridPublicKey::from_bytes` runs inside the timed loop.
//! - Sizes come from the libraries and are checked against real keys and signatures. Where both
//!   implementations run a parameter set, their sizes must agree.
//!
//! `cargo bench --features bench` rewrites `benches/REPORT.md` once every timing was measured in
//! this run. Filtered runs (`-- ml_dsa_44`, `-- qstate`, `-- signing`) print their numbers and leave
//! the report alone. `CI=true` shortens warm-up and measurement.

use std::cell::{Cell, OnceCell};
use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use criterion::{criterion_group, BenchmarkGroup, BenchmarkId, Criterion, SamplingMode};
use qstate::{
    HybridPublicKey, HybridSecretKey, HybridSignature, MasterSeed, MlDsaLevel, SignatureSuite,
    SlhDsaParams,
};
use rand::{rng, RngExt};

use bitcoinpqc::{
    generate_keypair, public_key_size, secret_key_size, sign, signature_size, verify, Algorithm,
    KeyPair, Signature,
};

/// One parameter set, and which implementations run it.
struct Set {
    /// Benchmark id, and the filter name (`cargo bench --features bench -- ml_dsa_44`).
    id: &'static str,
    /// Name in the report.
    label: &'static str,
    libbitcoinpqc: Option<Algorithm>,
    qstate: Option<SignatureSuite>,
    /// Distinct signatures in the verification pool.
    verify_pool: usize,
    /// Keygen and signing take long enough to need flat sampling and 10 samples.
    slow: bool,
}

const fn ml_dsa(
    id: &'static str,
    label: &'static str,
    libbitcoinpqc: Option<Algorithm>,
    level: MlDsaLevel,
) -> Set {
    Set {
        id,
        label,
        libbitcoinpqc,
        qstate: Some(SignatureSuite::MlDsaOnly(level)),
        verify_pool: 1024,
        slow: false,
    }
}

const fn slh_dsa(
    id: &'static str,
    label: &'static str,
    libbitcoinpqc: Option<Algorithm>,
    params: SlhDsaParams,
) -> Set {
    Set {
        id,
        label,
        libbitcoinpqc,
        qstate: Some(SignatureSuite::SlhDsaOnly(params)),
        verify_pool: 16,
        slow: true,
    }
}

/// Report row order. SLH-DSA covers the SHA2 sets: libbitcoinpqc implements SHA2-128s.
const SETS: [Set; 10] = [
    Set {
        id: "secp256k1",
        label: "secp256k1 (BIP 340)",
        libbitcoinpqc: Some(Algorithm::SECP256K1_SCHNORR),
        qstate: None,
        verify_pool: 1024,
        slow: false,
    },
    ml_dsa(
        "ml_dsa_44",
        "ML-DSA-44",
        Some(Algorithm::ML_DSA_44),
        MlDsaLevel::MlDsa44,
    ),
    ml_dsa("ml_dsa_65", "ML-DSA-65", None, MlDsaLevel::MlDsa65),
    ml_dsa("ml_dsa_87", "ML-DSA-87", None, MlDsaLevel::MlDsa87),
    slh_dsa(
        "slh_dsa_sha2_128s",
        "SLH-DSA-SHA2-128s",
        Some(Algorithm::SLH_DSA_SHA2_128S),
        SlhDsaParams::Sha2_128s,
    ),
    slh_dsa(
        "slh_dsa_sha2_128f",
        "SLH-DSA-SHA2-128f",
        None,
        SlhDsaParams::Sha2_128f,
    ),
    slh_dsa(
        "slh_dsa_sha2_192s",
        "SLH-DSA-SHA2-192s",
        None,
        SlhDsaParams::Sha2_192s,
    ),
    slh_dsa(
        "slh_dsa_sha2_192f",
        "SLH-DSA-SHA2-192f",
        None,
        SlhDsaParams::Sha2_192f,
    ),
    slh_dsa(
        "slh_dsa_sha2_256s",
        "SLH-DSA-SHA2-256s",
        None,
        SlhDsaParams::Sha2_256s,
    ),
    slh_dsa(
        "slh_dsa_sha2_256f",
        "SLH-DSA-SHA2-256f",
        None,
        SlhDsaParams::Sha2_256f,
    ),
];

/// The two implementations, in report column order.
#[derive(Clone, Copy)]
enum Imp {
    Libbitcoinpqc,
    Qstate,
}

const IMPS: [Imp; 2] = [Imp::Libbitcoinpqc, Imp::Qstate];

impl Imp {
    /// Benchmark id, and the filter name (`cargo bench --features bench -- qstate`).
    fn id(self) -> &'static str {
        match self {
            Imp::Libbitcoinpqc => "libbitcoinpqc",
            Imp::Qstate => "qstate",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Imp::Libbitcoinpqc => "libbitcoinpqc",
            Imp::Qstate => "qstate (RustCrypto)",
        }
    }
}

impl Set {
    fn runs(&self, imp: Imp) -> bool {
        match imp {
            Imp::Libbitcoinpqc => self.libbitcoinpqc.is_some(),
            Imp::Qstate => self.qstate.is_some(),
        }
    }
}

/// Benchmark groups, in report order.
const OPS: [(&str, &str); 3] = [
    ("keygen", "Key generation"),
    ("signing", "Signing"),
    ("verification", "Verification"),
];

/// Distinct messages for signing, and entropy buffers for keygen.
const POOL: usize = 1024;

const SAMPLES: usize = 100;
/// Criterion's minimum.
const SLOW_SAMPLES: usize = 10;

fn is_ci() -> bool {
    matches!(std::env::var("CI").as_deref(), Ok(v) if !v.is_empty() && v != "false" && v != "0")
}

/// (warm-up, measurement) per benchmark.
fn durations() -> (Duration, Duration) {
    if is_ci() {
        (Duration::from_secs(1), Duration::from_secs(3))
    } else {
        (Duration::from_secs(3), Duration::from_secs(10))
    }
}

fn configure(group: &mut BenchmarkGroup<'_, criterion::measurement::WallTime>, slow: bool) {
    let (warm_up, measurement) = durations();
    group.warm_up_time(warm_up).measurement_time(measurement);
    if slow {
        group
            .sample_size(SLOW_SAMPLES)
            .sampling_mode(SamplingMode::Flat);
    } else {
        group.sample_size(SAMPLES).sampling_mode(SamplingMode::Auto);
    }
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    rng().fill(&mut bytes[..]);
    bytes
}

// LIBBITCOINPQC INPUTS

/// Bytes of keygen entropy: the amount the library requires.
fn entropy_len(algorithm: Algorithm) -> usize {
    if algorithm == Algorithm::SECP256K1_SCHNORR {
        32
    } else {
        128
    }
}

/// Keygen input the library accepts. For secp256k1 the entropy is the secret key itself, so a
/// draw outside the curve order (probability about 2^-128) is redrawn. PQC keygen accepts any
/// 128 bytes.
fn valid_entropy(algorithm: Algorithm) -> Vec<u8> {
    loop {
        let entropy = random_bytes(entropy_len(algorithm));
        if algorithm != Algorithm::SECP256K1_SCHNORR
            || generate_keypair(algorithm, &entropy).is_ok()
        {
            return entropy;
        }
    }
}

fn entropy_pool(algorithm: Algorithm) -> Vec<Vec<u8>> {
    (0..POOL).map(|_| valid_entropy(algorithm)).collect()
}

fn keypair(algorithm: Algorithm) -> KeyPair {
    generate_keypair(algorithm, &valid_entropy(algorithm)).expect("keygen")
}

// QSTATE INPUTS

fn master_seed() -> MasterSeed {
    MasterSeed::from_slice(&random_bytes(32)).expect("32-byte seed")
}

fn seed_pool() -> Vec<MasterSeed> {
    (0..POOL).map(|_| master_seed()).collect()
}

fn qstate_key(suite: SignatureSuite) -> HybridSecretKey {
    HybridSecretKey::from_seed(&master_seed(), suite)
}

/// The FIPS 204/205 public key inside a single-algorithm qstate key.
fn fips_public_key(public_key: &HybridPublicKey) -> &[u8] {
    match public_key.suite() {
        SignatureSuite::MlDsaOnly(_) => public_key.ml_dsa_bytes(),
        _ => public_key.slh_dsa_bytes(),
    }
}

/// The FIPS 204/205 signature inside a single-algorithm qstate signature.
fn fips_signature(signature: &HybridSignature) -> &[u8] {
    match signature.suite {
        SignatureSuite::MlDsaOnly(_) => &signature.ml_dsa,
        _ => &signature.slh_dsa,
    }
}

fn sighashes(n: usize) -> Vec<[u8; 32]> {
    (0..n)
        .map(|_| random_bytes(32).try_into().expect("32 bytes"))
        .collect()
}

/// Next index into a pool. The counter lives outside the timed closure, so every sample continues
/// through the pool instead of restarting at entry 0.
fn next(counter: &Cell<usize>, len: usize) -> usize {
    let i = counter.get();
    counter.set(i + 1);
    i % len
}

// BENCHMARKS

fn bench_keygen(c: &mut Criterion) {
    let mut group = c.benchmark_group("keygen");
    for set in &SETS {
        configure(&mut group, set.slow);
        if let Some(algorithm) = set.libbitcoinpqc {
            let pool = OnceCell::new();
            let counter = Cell::new(0);
            group.bench_function(BenchmarkId::new(Imp::Libbitcoinpqc.id(), set.id), |b| {
                let pool = pool.get_or_init(|| entropy_pool(algorithm));
                b.iter(|| {
                    let entropy = &pool[next(&counter, pool.len())];
                    generate_keypair(algorithm, black_box(entropy)).expect("keygen")
                });
            });
        }
        if let Some(suite) = set.qstate {
            let pool = OnceCell::new();
            let counter = Cell::new(0);
            group.bench_function(BenchmarkId::new(Imp::Qstate.id(), set.id), |b| {
                let pool = pool.get_or_init(seed_pool);
                b.iter(|| {
                    let seed = &pool[next(&counter, pool.len())];
                    HybridSecretKey::from_seed(black_box(seed), suite)
                });
            });
        }
    }
    group.finish();
}

fn bench_signing(c: &mut Criterion) {
    let mut group = c.benchmark_group("signing");
    for set in &SETS {
        configure(&mut group, set.slow);
        if let Some(algorithm) = set.libbitcoinpqc {
            let state = OnceCell::new();
            let counter = Cell::new(0);
            group.bench_function(BenchmarkId::new(Imp::Libbitcoinpqc.id(), set.id), |b| {
                let (keypair, messages) =
                    state.get_or_init(|| (keypair(algorithm), sighashes(POOL)));
                b.iter(|| {
                    let message = &messages[next(&counter, messages.len())];
                    sign(&keypair.secret_key, black_box(message)).expect("sign")
                });
            });
        }
        if let Some(suite) = set.qstate {
            let state = OnceCell::new();
            let counter = Cell::new(0);
            group.bench_function(BenchmarkId::new(Imp::Qstate.id(), set.id), |b| {
                let (secret_key, messages) =
                    state.get_or_init(|| (qstate_key(suite), sighashes(POOL)));
                b.iter(|| {
                    let message = &messages[next(&counter, messages.len())];
                    qstate::sign(secret_key, black_box(message), b"").expect("sign")
                });
            });
        }
    }
    group.finish();
}

fn bench_verification(c: &mut Criterion) {
    let mut group = c.benchmark_group("verification");
    for set in &SETS {
        // Verification is fast for every algorithm, including SLH-DSA.
        configure(&mut group, false);
        if let Some(algorithm) = set.libbitcoinpqc {
            let state = OnceCell::new();
            let counter = Cell::new(0);
            group.bench_function(BenchmarkId::new(Imp::Libbitcoinpqc.id(), set.id), |b| {
                let (keypair, signed) = state.get_or_init(|| {
                    let keypair = keypair(algorithm);
                    let signed: Vec<([u8; 32], Signature)> = sighashes(set.verify_pool)
                        .into_iter()
                        .map(|m| {
                            let sig = sign(&keypair.secret_key, &m).expect("sign");
                            (m, sig)
                        })
                        .collect();
                    (keypair, signed)
                });
                b.iter(|| {
                    let (message, signature) = &signed[next(&counter, signed.len())];
                    verify(
                        &keypair.public_key,
                        black_box(message),
                        black_box(signature),
                    )
                    .expect("verify")
                });
            });
        }
        if let Some(suite) = set.qstate {
            let state = OnceCell::new();
            let counter = Cell::new(0);
            group.bench_function(BenchmarkId::new(Imp::Qstate.id(), set.id), |b| {
                let (public_key, signed) = state.get_or_init(|| {
                    let secret_key = qstate_key(suite);
                    let signed: Vec<([u8; 32], HybridSignature)> = sighashes(set.verify_pool)
                        .into_iter()
                        .map(|m| (m, qstate::sign(&secret_key, &m, b"").expect("sign")))
                        .collect();
                    (secret_key.public_key().to_bytes(), signed)
                });
                b.iter(|| {
                    let (message, signature) = &signed[next(&counter, signed.len())];
                    let public_key =
                        HybridPublicKey::from_bytes(black_box(public_key)).expect("public key");
                    assert!(qstate::verify(
                        &public_key,
                        black_box(message),
                        b"",
                        black_box(signature)
                    ));
                });
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench_keygen, bench_signing, bench_verification);

fn main() {
    // Results written before this instant are from an earlier run and stay out of the report.
    let started = SystemTime::now();
    let sizes: Vec<Sizes> = SETS.iter().map(sizes).collect();

    benches();
    Criterion::default().configure_from_args().final_summary();

    let results = read_results(started);
    for ((_, op_label), op) in OPS.iter().zip(&results) {
        println!("\n{op_label}\n\n{}", performance_table(op));
    }
    println!("{}", size_table(&sizes));

    let expected = OPS.len()
        * SETS
            .iter()
            .map(|s| IMPS.iter().filter(|i| s.runs(**i)).count())
            .sum::<usize>();
    let measured = results
        .iter()
        .flatten()
        .flatten()
        .filter(|r| r.is_some())
        .count();
    let report = Path::new(env!("CARGO_MANIFEST_DIR")).join("benches/REPORT.md");
    if measured == expected {
        let text = report_markdown(&results, &sizes);
        std::fs::write(&report, text).expect("write benches/REPORT.md");
        println!("Report written: {}", report.display());
    } else {
        println!(
            "{measured} of {expected} timings measured in this run, so {} was not rewritten. \
             Run `cargo bench --features bench` without a filter to regenerate it.",
            report.display()
        );
    }
}

// SIZES

struct Sizes {
    /// `None` where only qstate runs the set: qstate keeps a 32-byte seed, not an encoded key.
    secret_key: Option<usize>,
    public_key: usize,
    signature: usize,
}

/// Sizes of one parameter set, checked against real keys and signatures. Where both
/// implementations run the set, they must agree.
fn sizes(set: &Set) -> Sizes {
    let ours = set
        .libbitcoinpqc
        .map(|algorithm| libbitcoinpqc_sizes(set, algorithm));
    let theirs = set.qstate.map(|suite| qstate_sizes(set, suite));
    if let (Some(ours), Some(theirs)) = (&ours, &theirs) {
        assert_eq!(
            (ours.public_key, ours.signature),
            (theirs.public_key, theirs.signature),
            "{}: libbitcoinpqc and qstate sizes differ",
            set.label
        );
    }
    ours.or(theirs).expect("every set has an implementation")
}

/// Sizes the library reports, checked against a real key pair and signature.
fn libbitcoinpqc_sizes(set: &Set, algorithm: Algorithm) -> Sizes {
    let keypair = keypair(algorithm);
    let message = [0x5a; 32];
    let signature = sign(&keypair.secret_key, &message).expect("sign");
    verify(&keypair.public_key, &message, &signature).expect("verify");

    let sizes = Sizes {
        secret_key: Some(secret_key_size(algorithm)),
        public_key: public_key_size(algorithm),
        signature: signature_size(algorithm),
    };
    assert_eq!(
        Some(keypair.secret_key.bytes.len()),
        sizes.secret_key,
        "{} secret key",
        set.label
    );
    assert_eq!(
        keypair.public_key.bytes.len(),
        sizes.public_key,
        "{} public key",
        set.label
    );
    assert_eq!(
        signature.bytes.len(),
        sizes.signature,
        "{} signature",
        set.label
    );
    sizes
}

/// FIPS sizes qstate reports for a suite, checked against a real key and signature.
fn qstate_sizes(set: &Set, suite: SignatureSuite) -> Sizes {
    let secret_key = qstate_key(suite);
    let message = [0x5a; 32];
    let signature = qstate::sign(&secret_key, &message, b"").expect("sign");
    assert!(qstate::verify(
        secret_key.public_key(),
        &message,
        b"",
        &signature
    ));

    let sizes = Sizes {
        secret_key: None,
        public_key: suite.ml_dsa_verifying_key_len() + suite.slh_dsa_verifying_key_len(),
        signature: suite.ml_dsa_signature_len() + suite.slh_dsa_signature_len(),
    };
    assert_eq!(
        fips_public_key(secret_key.public_key()).len(),
        sizes.public_key,
        "{} public key",
        set.label
    );
    assert_eq!(
        fips_signature(&signature).len(),
        sizes.signature,
        "{} signature",
        set.label
    );
    sizes
}

// CRITERION RESULTS

/// Criterion's estimates for one benchmark, in nanoseconds.
#[derive(Clone, Copy)]
struct Estimate {
    median: f64,
    median_low: f64,
    median_high: f64,
    mean: f64,
}

/// results[op][set][imp]: `None` unless criterion wrote the estimate during this run.
type Results = Vec<Vec<[Option<Estimate>; 2]>>;

/// Where criterion writes, resolved the way criterion 0.8 resolves it.
fn criterion_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("CRITERION_HOME") {
        return PathBuf::from(home);
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            let output = Command::new(std::env::var_os("CARGO")?)
                .args(["metadata", "--format-version", "1", "--no-deps"])
                .output()
                .ok()?;
            let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
            Some(PathBuf::from(metadata["target_directory"].as_str()?))
        });
    match target {
        Some(target) => target.join("criterion"),
        None => PathBuf::from("target/criterion"),
    }
}

fn read_results(started: SystemTime) -> Results {
    let dir = criterion_dir();
    OPS.iter()
        .map(|(op, _)| {
            SETS.iter()
                .map(|set| {
                    IMPS.map(|imp| {
                        let path = dir
                            .join(op)
                            .join(imp.id())
                            .join(set.id)
                            .join("new/estimates.json");
                        set.runs(imp)
                            .then(|| read_estimate(&path, started))
                            .flatten()
                    })
                })
                .collect()
        })
        .collect()
}

fn read_estimate(path: &Path, started: SystemTime) -> Option<Estimate> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    if modified < started {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let median = &json["median"];
    Some(Estimate {
        median: median["point_estimate"].as_f64()?,
        median_low: median["confidence_interval"]["lower_bound"].as_f64()?,
        median_high: median["confidence_interval"]["upper_bound"].as_f64()?,
        mean: json["mean"]["point_estimate"].as_f64()?,
    })
}

// REPORT

/// One operation: a row per parameter set, a column per implementation.
fn performance_table(op: &[[Option<Estimate>; 2]]) -> String {
    // secp256k1 through libbitcoinpqc.
    let base = op[0][0];
    let mut out = String::new();
    out.push_str("| Parameter set |");
    for imp in IMPS {
        let _ = write!(out, " {} |", imp.label());
    }
    out.push_str("\n|---------------|");
    for imp in IMPS {
        let _ = write!(out, "{}|", "-".repeat(imp.label().len() + 2));
    }
    out.push('\n');
    for (set, row) in SETS.iter().zip(op) {
        let _ = write!(out, "| {} |", set.label);
        for (imp, estimate) in IMPS.iter().zip(row) {
            let cell = match (set.runs(*imp), estimate, base) {
                (false, _, _) => "–".to_string(),
                (true, Some(e), Some(base)) => {
                    format!(
                        "{} ({})",
                        fmt_time(e.median),
                        fmt_ratio(e.median / base.median)
                    )
                }
                (true, Some(e), None) => fmt_time(e.median),
                (true, None, _) => "not measured".to_string(),
            };
            let _ = write!(out, " {cell} |");
        }
        out.push('\n');
    }
    out
}

fn detail_table(results: &Results) -> String {
    let mut out = String::new();
    out.push_str(
        "| Operation | Parameter set | Implementation | Median | 95% CI of median | Mean | Operations/s |\n",
    );
    out.push_str(
        "|-----------|---------------|----------------|--------|------------------|------|--------------|\n",
    );
    for ((_, op_label), op) in OPS.iter().zip(results) {
        for (set, row) in SETS.iter().zip(op) {
            for (imp, estimate) in IMPS.iter().zip(row) {
                if let Some(e) = estimate {
                    let _ = writeln!(
                        out,
                        "| {op_label} | {} | {} | {} | {} to {} | {} | {} |",
                        set.label,
                        imp.label(),
                        fmt_time(e.median),
                        fmt_time(e.median_low),
                        fmt_time(e.median_high),
                        fmt_time(e.mean),
                        fmt_rate(1e9 / e.median),
                    );
                }
            }
        }
    }
    out
}

fn size_table(sizes: &[Sizes]) -> String {
    let base = &sizes[0];
    let cell = |bytes: usize, base: usize| {
        format!(
            "{} bytes ({})",
            fmt_int(bytes as u64),
            fmt_ratio(bytes as f64 / base as f64)
        )
    };
    let mut out = String::new();
    out.push_str(
        "| Parameter set | Secret Key | Public Key | Signature | Public Key + Signature |\n",
    );
    out.push_str(
        "|---------------|------------|------------|-----------|------------------------|\n",
    );
    for (set, s) in SETS.iter().zip(sizes) {
        let secret_key = match (s.secret_key, base.secret_key) {
            (Some(bytes), Some(base)) => cell(bytes, base),
            _ => "–".to_string(),
        };
        let _ = writeln!(
            out,
            "| {} | {secret_key} | {} | {} | {} |",
            set.label,
            cell(s.public_key, base.public_key),
            cell(s.signature, base.signature),
            cell(s.public_key + s.signature, base.public_key + base.signature),
        );
    }
    out
}

fn report_markdown(results: &Results, sizes: &[Sizes]) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (warm_up, measurement) = durations();
    let ci = if is_ci() { " (`CI=true`)" } else { "" };
    let qstate = locked_version(root, "qstate");
    let ml_dsa = locked_version(root, "ml-dsa");
    let slh_dsa = locked_version(root, "slh-dsa");
    let sha2 = locked_version(root, "sha2");

    let mut out = String::new();
    out.push_str("# Benchmark Report: Post-Quantum Signatures vs secp256k1\n\n");
    out.push_str(
        "Generated by `cargo bench --features bench` from `benches/sig_benchmarks.rs`. \
         Regenerate it instead of editing it.\n\n",
    );

    out.push_str("## Run\n\n");
    out.push_str("| | |\n|---|---|\n");
    let _ = writeln!(out, "| Date (UTC) | {} |", utc_date());
    let _ = writeln!(
        out,
        "| bitcoinpqc | {} at {} |",
        env!("CARGO_PKG_VERSION"),
        git_state(root)
    );
    let _ = writeln!(out, "| libbitcoinpqc | {} |", submodule_commit(root));
    let _ = writeln!(
        out,
        "| qstate | {qstate} (ml-dsa {ml_dsa}, slh-dsa {slh_dsa}, sha2 {sha2}) |"
    );
    let _ = writeln!(out, "| CPU | {} |", cpu_name());
    let _ = writeln!(out, "| CPU features | {} |", cpu_features());
    let _ = writeln!(out, "| OS | {} |", os_name());
    let _ = writeln!(out, "| Rust | {} |", command_line(root, "rustc", &["-V"]));
    let _ = writeln!(
        out,
        "| Criterion | {SAMPLES} samples per benchmark ({SLOW_SAMPLES} with flat sampling for SLH-DSA \
         keygen and signing), {} s warm-up, {} s measurement{ci} |",
        warm_up.as_secs(),
        measurement.as_secs()
    );
    out.push_str("| Threads | 1 |\n\n");

    out.push_str("## Performance\n\n");
    out.push_str(
        "Median time per operation. In parentheses: relative to secp256k1 through libbitcoinpqc \
         (lower is better). – : the implementation does not offer the parameter set.\n\n",
    );
    for ((_, op_label), op) in OPS.iter().zip(results) {
        let _ = writeln!(out, "### {op_label}\n");
        out.push_str(&performance_table(op));
        out.push('\n');
    }
    out.push_str("### All estimates\n\n");
    out.push_str(&detail_table(results));
    out.push('\n');

    out.push_str("## Sizes\n\n");
    out.push_str(
        "Bytes as FIPS 204, FIPS 205 and BIP 340 encode them, relative to secp256k1. Checked against \
         generated keys and signatures on every run; where both implementations run a parameter \
         set, their sizes must agree. – : qstate keeps a 32-byte seed, not an encoded secret \
         key.\n\n",
    );
    out.push_str(&size_table(sizes));
    out.push('\n');

    out.push_str("## Method\n\n");
    let lines = [
        "libbitcoinpqc: this crate, the libbitcoinpqc C code through the public Rust API. Every timing includes the FFI call, buffer allocation, and zeroizing secret keys on drop.".to_string(),
        format!("qstate (RustCrypto): qstate {qstate}'s single-algorithm suites, which run RustCrypto ml-dsa {ml_dsa} and slh-dsa {slh_dsa}. It is a second implementation of FIPS 204 and FIPS 205, and it also runs the parameter sets libbitcoinpqc does not implement. SLH-DSA rows cover the SHA2 sets, the family libbitcoinpqc uses."),
        "Messages are random 32-byte sighashes, the input tapscript signs. qstate signs them inside a 31-byte domain-separation frame (see `tests/cross_implementation.rs`).".to_string(),
        "Signing rotates through 1,024 distinct messages. libbitcoinpqc derives ML-DSA's rnd from the key and the message, so a single message would repeat one rejection-loop count (mean 4.25 rounds for ML-DSA-44, FIPS 204 Table 1) on every call. qstate draws rnd from the OS (hedged signing).".to_string(),
        "libbitcoinpqc decodes and expands the encoded secret key in every signing call. qstate signs with a decoded key held in memory, in which RustCrypto keeps ML-DSA's expanded matrix.".to_string(),
        "Key generation rotates through 1,024 inputs made before timing starts: entropy buffers for libbitcoinpqc, 32-byte seeds for qstate. qstate also derives the FIPS seeds with SHAKE256 and fingerprints the public key with SHA3-256.".to_string(),
        "Verification rotates through distinct valid signatures (1,024; 16 for SLH-DSA) and starts from the encoded public key: libbitcoinpqc decodes it in every call, and qstate's `HybridPublicKey::from_bytes` (decoding plus a SHA3-256 fingerprint) runs inside the timed loop.".to_string(),
        "Hash code differs. libbitcoinpqc compiles the portable C SHA-256 and SHAKE of the SPHINCS+ and Dilithium reference code. RustCrypto's sha2 uses SHA-NI for SHA-256 and AVX2 for SHA-512 when the CPU has them (CPU features above); its SHAKE is portable.".to_string(),
        "The median is the headline number: it resists scheduler and frequency noise on a shared machine. The mean and the 95% confidence interval are in the full table.".to_string(),
        "The confidence interval covers noise within this run only. Separate runs can differ by more (frequency scaling, other load), so compare algorithms within one report.".to_string(),
        "Single thread. CPU frequency scaling and core placement are not controlled.".to_string(),
    ];
    for line in lines {
        let _ = writeln!(out, "- {line}");
    }
    out
}

// FORMATTING

/// Three significant digits with a unit.
fn fmt_time(ns: f64) -> String {
    let (value, unit) = if ns < 1e3 {
        (ns, "ns")
    } else if ns < 1e6 {
        (ns / 1e3, "µs")
    } else if ns < 1e9 {
        (ns / 1e6, "ms")
    } else {
        (ns / 1e9, "s")
    };
    format!("{} {unit}", sig3(value))
}

fn fmt_ratio(x: f64) -> String {
    format!("{}x", sig3(x))
}

fn fmt_rate(per_second: f64) -> String {
    sig3(per_second)
}

/// Three significant digits: 4.44, 16.8, 236, 4,210, 16,800.
fn sig3(value: f64) -> String {
    if value >= 1000.0 {
        let scale = 10f64.powi(value.log10().floor() as i32 - 2);
        fmt_int(((value / scale).round() * scale) as u64)
    } else if value >= 100.0 {
        format!("{value:.0}")
    } else if value >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

fn fmt_int(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

// RUN METADATA

fn command_line(dir: &Path, program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Files whose changes alter what is measured.
const MEASURED_CODE: [&str; 5] = [
    "src",
    "build.rs",
    "Cargo.toml",
    "Cargo.lock",
    "libbitcoinpqc",
];

/// Commit, and whether the measured code differs from it.
fn git_state(root: &Path) -> String {
    let commit = command_line(root, "git", &["rev-parse", "--short", "HEAD"]);
    if commit == "unknown" {
        return "unknown commit".to_string();
    }
    let changes = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no", "--"])
        .args(MEASURED_CODE)
        .current_dir(root)
        .output();
    match changes {
        Ok(o) if o.status.success() && o.stdout.is_empty() => {
            format!("`{commit}`, measured code unmodified")
        }
        Ok(o) if o.status.success() => {
            format!("`{commit}` plus uncommitted changes to the measured code")
        }
        _ => format!("`{commit}`"),
    }
}

fn submodule_commit(root: &Path) -> String {
    match command_line(
        &root.join("libbitcoinpqc"),
        "git",
        &["rev-parse", "--short", "HEAD"],
    ) {
        c if c == "unknown" => c,
        c => format!("`{c}`"),
    }
}

fn cpu_name() -> String {
    if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
        if let Some(name) = cpuinfo
            .lines()
            .find(|l| l.starts_with("model name"))
            .and_then(|l| l.split(':').nth(1))
        {
            return name.trim().to_string();
        }
    }
    if cfg!(target_os = "macos") {
        return command_line(
            Path::new("."),
            "sysctl",
            &["-n", "machdep.cpu.brand_string"],
        );
    }
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| std::env::consts::ARCH.to_string())
}

fn os_name() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "linux" => {
            let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let wsl = if kernel.contains("microsoft") && !kernel.contains("WSL") {
                " (WSL2)"
            } else {
                ""
            };
            format!("Linux {kernel} {arch}{wsl}")
        }
        "macos" => format!(
            "macOS {} {arch}",
            command_line(Path::new("."), "sw_vers", &["-productVersion"])
        ),
        os => format!("{os} {arch}"),
    }
}

/// Today's date (UTC) from the system clock, without a date crate.
fn utc_date() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Versions of a package in Cargo.lock, comma-separated.
fn locked_version(root: &Path, name: &str) -> String {
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap_or_default();
    let entry = format!("name = \"{name}\"");
    let mut versions = Vec::new();
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == entry {
            if let Some(version) = lines
                .next()
                .and_then(|l| l.strip_prefix("version = \""))
                .and_then(|l| l.strip_suffix('"'))
            {
                versions.push(version);
            }
        }
    }
    if versions.is_empty() {
        "unknown".to_string()
    } else {
        versions.join(", ")
    }
}

/// The hash extensions RustCrypto's sha2 selects at runtime. libbitcoinpqc's C code uses none.
fn cpu_features() -> String {
    let yes = |present: bool| if present { "yes" } else { "no" };
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::is_x86_feature_detected as has;
        format!(
            "SHA-NI (SHA-256) {}, AVX2 (SHA-512) {}",
            yes(has!("sha") && has!("sse4.1")),
            yes(has!("avx2") && has!("bmi1") && has!("bmi2")),
        )
    }
    #[cfg(target_arch = "aarch64")]
    {
        use std::arch::is_aarch64_feature_detected as has;
        format!(
            "SHA2 extensions (SHA-256) {}, SHA3 extensions (SHA-512) {}",
            yes(has!("sha2")),
            yes(has!("sha3")),
        )
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let _ = yes;
        format!("not checked on {}", std::env::consts::ARCH)
    }
}
