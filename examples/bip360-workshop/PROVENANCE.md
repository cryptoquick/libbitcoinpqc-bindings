# BIP-360 ref-impl snapshot

Preserved from [bitcoin/bips#2202](https://github.com/bitcoin/bips/pull/2202) (`notmike-5` and collaborators).

- **PR:** https://github.com/bitcoin/bips/pull/2202
- **Commit:** `3e3e4347e2777abdb0cc131b7f8b4f5a37ec49ba`
- **Imported:** 2026-07-16

Construction JSON under `common/tests/data/` was later synced to bitcoin/bips
[PR 2376](https://github.com/bitcoin/bips/pull/2376), merge commit
`13283d7a644ba8e98efe41b937e921aa25328352` (`p2mr_construction.json` and
`p2mr_pqc_construction.json`). The rest of this tree remains the 2202 snapshot.

This tree is an archival snapshot (including workshop/spend material and
registry-specific Cargo configs). Hermetic CI uses the living construction
vectors under `tests/vectors/p2mr/` and the extended binding tests under
`python/`, `tests/p2mr/`, and `nodejs/`.
