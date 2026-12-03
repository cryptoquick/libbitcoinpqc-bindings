# BIP-360 ref-impl snapshot

Preserved from [bitcoin/bips#2202](https://github.com/bitcoin/bips/pull/2202) (`notmike-5` and collaborators).

- **PR:** https://github.com/bitcoin/bips/pull/2202
- **Commit:** `3e3e4347e2777abdb0cc131b7f8b4f5a37ec49ba`
- **Imported:** 2026-07-16

This tree is an archival snapshot of workshop/spend material and
registry-specific Cargo configs. It does **not** keep its own copies of the
P2MR construction JSON fixtures.

Living construction JSON under `tests/vectors/p2mr/fixtures/` was synced to
bitcoin/bips [PR 2376](https://github.com/bitcoin/bips/pull/2376), merge commit
`13283d7a644ba8e98efe41b937e921aa25328352` (`p2mr_construction.json` and
`p2mr_pqc_construction.json`, including `scriptTree` null and the PQC
lightning leaf trailing `7f`). The rest of this tree remains the 2202 snapshot.

**Living construction fixtures (single load path):**
`tests/vectors/p2mr/fixtures/` (`p2mr_construction.json`,
`p2mr_pqc_construction.json`). Workshop Rust and Python tests load from that
directory. Hermetic multi-language CI also uses those files plus binding tests
under `python/`, `tests/p2mr_construction.rs`, and `nodejs/`.
