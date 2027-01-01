# Security

## Reporting a vulnerability

Email security@surmount.systems. Do not open a public issue for a problem that is not already public. Say which revision, which package, which algorithm, and what you observed.

## Scope

This file is the security policy for this bindings repository. The crates.io, PyPI, and npm packages named bitcoinpqc are in scope. That includes the Rust crate bitcoinpqc, the Python package bitcoinpqc, and the npm package bitcoinpqc (native Node plus assembled WebAssembly). The unpublished fuzz crate is not a public package.

Key generation, signing, and verification wrappers in these packages for secp256k1 Schnorr, ML-DSA-44, and SLH-DSA-SHA2-128s are in scope. secp256k1 Schnorr follows BIP 340. ML-DSA-44 and SLH-DSA-SHA2-128s follow FIPS 204 and FIPS 205. These packages are not a certified module.

Defects that live only in the C library belong with that library's SECURITY.md. Report them to the same email.

## Supported revisions

Only the latest release (`0.6.0+`) is supported; there is no long-term support series. Report against the revision and package version you built.

## Entropy and deterministic signatures

Callers supply entropy. The README requires caller-provided entropy for key generation. See docs/user_provided_entropy.md. `BITCOIN_PQC_SECP256K1_SCHNORR` requires 32 bytes. ML-DSA-44 and SLH-DSA-SHA2-128s require 128 bytes. Signing does not draw fresh randomness. Do not expect byte-identical signatures from an OpenSSL hedged signer.

## Already public

Issue 32 on the C library (https://github.com/cryptoquick/libbitcoinpqc/issues/32) and that reproduction are public. There is no embargo on that finding.
