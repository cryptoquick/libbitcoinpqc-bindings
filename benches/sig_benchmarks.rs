//! Benchmarks for every signature algorithm `bitcoinpqc` supports (secp256k1 Schnorr, ML-DSA-44,
//! SLH-DSA-SHA2-128s), and the generator for `benches/REPORT.md`.
//!
//! Every timing goes through the public Rust API, so it includes what a caller of this crate pays:
//! the FFI call, allocating the returned buffers, and zeroizing secret keys on drop.
//!
//! What keeps the numbers honest:
//! - Messages are 32-byte sighashes, which is what tapscript signs. `SECP256K1_SCHNORR` signs
//!   exactly 32 bytes.
//! - Signing rotates through distinct messages. ML-DSA signing here is deterministic
//!   (`rnd` = SHAKE256(sk || m)), so one fixed message repeats the same number of rejection rounds
//!   on every call: it measures a single draw from a distribution whose mean is 4.25 rounds for
//!   ML-DSA-44 (FIPS 204, Table 1).
//! - Key generation rotates through entropy made before timing starts.
//! - Verification rotates through distinct valid signatures.
//! - Sizes come from the library and are checked against real keys and signatures.
//!
//! `cargo bench --features bench` rewrites `benches/REPORT.md` once all nine timings were measured
//! in this run. Filtered runs (`-- ml_dsa_44`, `-- signing`) print their numbers and leave the
//! report alone. `CI=true` shortens warm-up and measurement.

use std::cell::{Cell, OnceCell};
use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use criterion::{criterion_group, BenchmarkGroup, Criterion, SamplingMode};
use rand::{rng, RngExt};

use bitcoinpqc::{
    generate_keypair, public_key_size, secret_key_size, sign, signature_size, verify, Algorithm,
    KeyPair, Signature,
};

/// One algorithm under test.
struct Alg {
    algorithm: Algorithm,
    /// Benchmark id, and the filter name (`cargo bench --features bench -- ml_dsa_44`).
    id: &'static str,
    /// Name in the report.
    label: &'static str,
    /// Bytes of keygen entropy: the amount the library requires.
    entropy: usize,
    /// Distinct signatures in the verification pool.
    verify_pool: usize,
    /// Keygen and signing take long enough to need flat sampling and 10 samples.
    slow: bool,
}

const ALGS: [Alg; 3] = [
    Alg {
        algorithm: Algorithm::SECP256K1_SCHNORR,
        id: "secp256k1",
        label: "secp256k1 (BIP 340)",
        entropy: 32,
        verify_pool: 1024,
        slow: false,
    },
    Alg {
        algorithm: Algorithm::ML_DSA_44,
        id: "ml_dsa_44",
        label: "ML-DSA-44",
        entropy: 128,
        verify_pool: 1024,
        slow: false,
    },
    Alg {
        algorithm: Algorithm::SLH_DSA_SHA2_128S,
        id: "slh_dsa_sha2_128s",
        label: "SLH-DSA-SHA2-128s",
        entropy: 128,
        verify_pool: 16,
        slow: true,
    },
];

/// Benchmark groups, in report column order.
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

/// Keygen input the library accepts. For secp256k1 the entropy is the secret key itself, so a
/// draw outside the curve order (probability about 2^-128) is redrawn. PQC keygen accepts any
/// 128 bytes.
fn valid_entropy(alg: &Alg) -> Vec<u8> {
    loop {
        let entropy = random_bytes(alg.entropy);
        if alg.algorithm != Algorithm::SECP256K1_SCHNORR
            || generate_keypair(alg.algorithm, &entropy).is_ok()
        {
            return entropy;
        }
    }
}

fn entropy_pool(alg: &Alg) -> Vec<Vec<u8>> {
    (0..POOL).map(|_| valid_entropy(alg)).collect()
}

fn keypair(alg: &Alg) -> KeyPair {
    generate_keypair(alg.algorithm, &valid_entropy(alg)).expect("keygen")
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

fn bench_keygen(c: &mut Criterion) {
    let mut group = c.benchmark_group("keygen");
    for alg in &ALGS {
        configure(&mut group, alg.slow);
        let pool = OnceCell::new();
        let counter = Cell::new(0);
        group.bench_function(alg.id, |b| {
            let pool = pool.get_or_init(|| entropy_pool(alg));
            b.iter(|| {
                let entropy = &pool[next(&counter, pool.len())];
                generate_keypair(alg.algorithm, black_box(entropy)).expect("keygen")
            });
        });
    }
    group.finish();
}

fn bench_signing(c: &mut Criterion) {
    let mut group = c.benchmark_group("signing");
    for alg in &ALGS {
        configure(&mut group, alg.slow);
        let state = OnceCell::new();
        let counter = Cell::new(0);
        group.bench_function(alg.id, |b| {
            let (keypair, messages) = state.get_or_init(|| (keypair(alg), sighashes(POOL)));
            b.iter(|| {
                let message = &messages[next(&counter, messages.len())];
                sign(&keypair.secret_key, black_box(message)).expect("sign")
            });
        });
    }
    group.finish();
}

fn bench_verification(c: &mut Criterion) {
    let mut group = c.benchmark_group("verification");
    for alg in &ALGS {
        // Verification is fast for every algorithm, including SLH-DSA.
        configure(&mut group, false);
        let state = OnceCell::new();
        let counter = Cell::new(0);
        group.bench_function(alg.id, |b| {
            let (keypair, signed) = state.get_or_init(|| {
                let keypair = keypair(alg);
                let signed: Vec<([u8; 32], Signature)> = sighashes(alg.verify_pool)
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
    group.finish();
}

criterion_group!(benches, bench_keygen, bench_signing, bench_verification);

fn main() {
    // Results written before this instant are from an earlier run and stay out of the report.
    let started = SystemTime::now();
    let sizes: Vec<Sizes> = ALGS.iter().map(sizes).collect();

    benches();
    Criterion::default().configure_from_args().final_summary();

    let results = read_results(started);
    println!("\n{}", performance_table(&results));
    println!("{}", size_table(&sizes));

    let measured = results.iter().flatten().filter(|r| r.is_some()).count();
    let report = Path::new(env!("CARGO_MANIFEST_DIR")).join("benches/REPORT.md");
    if measured == OPS.len() * ALGS.len() {
        let text = report_markdown(&results, &sizes);
        std::fs::write(&report, text).expect("write benches/REPORT.md");
        println!("Report written: {}", report.display());
    } else {
        println!(
            "{measured} of {} timings measured in this run, so {} was not rewritten. \
             Run `cargo bench --features bench` without a filter to regenerate it.",
            OPS.len() * ALGS.len(),
            report.display()
        );
    }
}

// SIZES

struct Sizes {
    secret_key: usize,
    public_key: usize,
    signature: usize,
}

/// Sizes the library reports, checked against a real key pair and signature.
fn sizes(alg: &Alg) -> Sizes {
    let keypair = keypair(alg);
    let message = [0x5a; 32];
    let signature = sign(&keypair.secret_key, &message).expect("sign");
    verify(&keypair.public_key, &message, &signature).expect("verify");

    let sizes = Sizes {
        secret_key: secret_key_size(alg.algorithm),
        public_key: public_key_size(alg.algorithm),
        signature: signature_size(alg.algorithm),
    };
    assert_eq!(
        keypair.secret_key.bytes.len(),
        sizes.secret_key,
        "{} secret key",
        alg.label
    );
    assert_eq!(
        keypair.public_key.bytes.len(),
        sizes.public_key,
        "{} public key",
        alg.label
    );
    assert_eq!(
        signature.bytes.len(),
        sizes.signature,
        "{} signature",
        alg.label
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

/// results[op][alg]: `None` unless criterion wrote the estimate during this run.
fn read_results(started: SystemTime) -> Vec<Vec<Option<Estimate>>> {
    let dir = criterion_dir();
    OPS.iter()
        .map(|(op, _)| {
            ALGS.iter()
                .map(|alg| {
                    read_estimate(
                        &dir.join(op).join(alg.id).join("new/estimates.json"),
                        started,
                    )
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

fn performance_table(results: &[Vec<Option<Estimate>>]) -> String {
    let mut out = String::new();
    out.push_str("| Algorithm | Key generation | Signing | Verification |\n");
    out.push_str("|-----------|----------------|---------|--------------|\n");
    for (a, alg) in ALGS.iter().enumerate() {
        let _ = write!(out, "| {} |", alg.label);
        for row in results {
            let cell = match (row[a], row[0]) {
                (Some(e), Some(base)) => {
                    format!(
                        "{} ({})",
                        fmt_time(e.median),
                        fmt_ratio(e.median / base.median)
                    )
                }
                (Some(e), None) => fmt_time(e.median),
                (None, _) => "not measured".to_string(),
            };
            let _ = write!(out, " {cell} |");
        }
        out.push('\n');
    }
    out
}

fn detail_table(results: &[Vec<Option<Estimate>>]) -> String {
    let mut out = String::new();
    out.push_str("| Operation | Algorithm | Median | 95% CI of median | Mean | Operations/s |\n");
    out.push_str("|-----------|-----------|--------|------------------|------|--------------|\n");
    for ((_, op_label), row) in OPS.iter().zip(results) {
        for (alg, estimate) in ALGS.iter().zip(row) {
            if let Some(e) = estimate {
                let _ = writeln!(
                    out,
                    "| {op_label} | {} | {} | {} to {} | {} | {} |",
                    alg.label,
                    fmt_time(e.median),
                    fmt_time(e.median_low),
                    fmt_time(e.median_high),
                    fmt_time(e.mean),
                    fmt_rate(1e9 / e.median),
                );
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
    out.push_str("| Algorithm | Secret Key | Public Key | Signature | Public Key + Signature |\n");
    out.push_str("|-----------|------------|------------|-----------|------------------------|\n");
    for (alg, s) in ALGS.iter().zip(sizes) {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            alg.label,
            cell(s.secret_key, base.secret_key),
            cell(s.public_key, base.public_key),
            cell(s.signature, base.signature),
            cell(s.public_key + s.signature, base.public_key + base.signature),
        );
    }
    out
}

fn report_markdown(results: &[Vec<Option<Estimate>>], sizes: &[Sizes]) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (warm_up, measurement) = durations();
    let ci = if is_ci() { " (`CI=true`)" } else { "" };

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
    let _ = writeln!(out, "| CPU | {} |", cpu_name());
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
        "Median time per operation through the Rust API. In parentheses: relative to secp256k1 \
         (lower is better).\n\n",
    );
    out.push_str(&performance_table(results));
    out.push('\n');
    out.push_str(&detail_table(results));
    out.push('\n');

    out.push_str("## Sizes\n\n");
    out.push_str(
        "Bytes as the library encodes them, relative to secp256k1. Checked against generated keys \
         and signatures on every run.\n\n",
    );
    out.push_str(&size_table(sizes));
    out.push('\n');

    out.push_str("## Method\n\n");
    for line in [
        "Every operation goes through the public Rust API: FFI call, buffer allocation, and zeroizing secret keys on drop.",
        "Messages are random 32-byte sighashes, the input tapscript signs.",
        "Signing rotates through 1,024 distinct messages. ML-DSA-44 signing is deterministic here, so a single message would repeat one rejection-loop count (mean 4.25 rounds, FIPS 204 Table 1) on every call.",
        "Key generation rotates through 1,024 entropy buffers made before timing starts.",
        "Verification rotates through distinct valid signatures (1,024; 16 for SLH-DSA).",
        "The median is the headline number: it resists scheduler and frequency noise on a shared machine. The mean and the 95% confidence interval are in the detail table.",
        "The confidence interval covers noise within this run only. Separate runs can differ by more (frequency scaling, other load), so compare algorithms within one report.",
        "Single thread. CPU frequency scaling and core placement are not controlled.",
    ] {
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
