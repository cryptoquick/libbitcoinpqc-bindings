# Post-Quantum Cryptography Benchmarks

Benchmarks for every algorithm the library supports: secp256k1 Schnorr (BIP 340), ML-DSA-44 and SLH-DSA-SHA2-128s. Each one gets key generation, signing and verification.

Next to libbitcoinpqc, the report has a second implementation of the post-quantum algorithms: [qstate](https://crates.io/crates/qstate)'s single-algorithm suites, which run RustCrypto `ml-dsa` and `slh-dsa`. qstate also covers the parameter sets libbitcoinpqc does not implement (ML-DSA-65 and ML-DSA-87; SLH-DSA-SHA2 128f, 192s, 192f, 256s and 256f), so the report covers every ML-DSA and every SLH-DSA-SHA2 parameter set.

The benchmark target needs the `bench` feature. Without it, `cargo bench` skips it.

## Running All Benchmarks

```
cargo bench --features bench
```

A full run rewrites [REPORT.md](REPORT.md): timings, sizes, and the machine they came from.

## Running Algorithm-Specific Benchmarks

Pass a filter after `--`. Filtered runs print their results and leave REPORT.md alone.

### secp256k1 (BIP 340 Schnorr)

```
cargo bench --features bench -- secp256k1
```

### ML-DSA-44 (CRYSTALS-Dilithium)

```
cargo bench --features bench -- ml_dsa_44
```

### SLH-DSA-SHA2-128s (SPHINCS+)

```
cargo bench --features bench -- slh_dsa_sha2_128s
```

### One implementation

```
cargo bench --features bench -- libbitcoinpqc
cargo bench --features bench -- qstate
```

## Running Operation-Specific Benchmarks

```
# Key generation
cargo bench --features bench -- keygen

# Signing
cargo bench --features bench -- signing

# Verification
cargo bench --features bench -- verification
```

Key and signature sizes are checked against the library and printed on every run.

## How the numbers are kept accurate

- Messages are 32-byte sighashes, the input tapscript signs.
- Signing rotates through 1,024 distinct messages. ML-DSA signing is deterministic here, so one fixed message repeats one rejection-loop count on every call.
- Key generation entropy is made before timing starts.
- Verification rotates through distinct valid signatures and starts from the encoded public key in both implementations.
- The report shows the median, its 95% confidence interval, and the mean.

## CI / faster runs

With `CI=true` (as in `just ci-benchmark`), warm-up is 1 second and measurement 3 seconds per benchmark. Local runs use 3 and 10.

SLH-DSA key generation and signing use 10 samples with flat sampling (10 is criterion's minimum) because each call takes tens to hundreds of milliseconds.

Criterion options such as `--noplot` need `--bench sig_benchmarks`, because the library's own test harness rejects them:

```
CI=true cargo bench --features bench --bench sig_benchmarks -- --noplot
```

## Troubleshooting

If you encounter any issues with a specific algorithm, run only that algorithm's benchmarks:

```
cargo bench --features bench -- ml_dsa_44
```

This can help identify any issues with the algorithm implementation.
