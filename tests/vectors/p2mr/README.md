# BIP 360 P2MR vectors

JSON fixtures for Pay-to-Merkle-Root construction and script-path spending
(BIP 360). Copied from bitcoin/bips `bip-0360/ref-impl/common/tests/data/`.
These are not the Schnorr, ML-DSA, or SLH-DSA signature goldens under
[`tests/vectors/fixtures/`](../fixtures/).

Everyone loads from `tests/vectors/p2mr/fixtures/`.

| File | Source |
|------|--------|
| `fixtures/p2mr_construction.json` | [bitcoin/bips#2387](https://github.com/bitcoin/bips/pull/2387) merge `01b72c1d9261c9c8fef2708387824180c217ee4f` |
| `fixtures/p2mr_pqc_construction.json` | [bitcoin/bips#2376](https://github.com/bitcoin/bips/pull/2376) merge `13283d7a644ba8e98efe41b937e921aa25328352` |
| `fixtures/p2mr_spending.json` | [bitcoin/bips#2388](https://github.com/bitcoin/bips/pull/2388) merge `c1adae92e056679a24d0849d46a9909e5f3cbf93` (BIP 360 0.13.0) |

Construction first arrived via [bitcoin/bips#2202](https://github.com/bitcoin/bips/pull/2202) at `3e3e4347e2777abdb0cc131b7f8b4f5a37ec49ba`.

When official vectors change, replace the files in `fixtures/`. Do not use
`scripts/sync-golden-vectors.py` for these.
