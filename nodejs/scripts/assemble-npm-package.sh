#!/usr/bin/env bash
# Assemble dual-export npm package: native (this tree) + WASM from ../wasm/dist
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WASM_DIST="$(cd "$ROOT/../wasm" && pwd)/dist"
if [[ ! -d "$WASM_DIST" ]]; then
  echo "Missing $WASM_DIST — run wasm build first (cd ../wasm && npm run build)" >&2
  exit 1
fi
if [[ ! -f "$WASM_DIST/index.mjs" ]]; then
  echo "Missing $WASM_DIST/index.mjs — emit the ESM wrapper before assemble" >&2
  exit 1
fi
mkdir -p "$ROOT/wasm"
cp -a "$WASM_DIST"/. "$ROOT/wasm/"
cp -f "$WASM_DIST/index.mjs" "$ROOT/wasm/index.mjs"
# Strip .git from any secp copy that landed in the npm tree.
rm -rf "$ROOT/wasm/.git" "$ROOT/src/c_sources/secp256k1/.git"
echo "Assembled $ROOT/wasm from $WASM_DIST (index.mjs)"
