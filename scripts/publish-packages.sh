#!/usr/bin/env bash
# Publish the three public packages from this machine.
# crates.io bitcoinpqc, PyPI bitcoinpqc, and npm bitcoinpqc
# (native Node plus assembled ./wasm). Not a CI job.
# Does not publish the private Emscripten package, @jbride/bitcoinpqc,
# @jbride/bitcoinpqc-wasm, or fuzz.
#
# Default path uploads. --no-upload builds the same 0.5.0 artifacts and stops.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

NO_UPLOAD=0
if [[ "${1:-}" == "--no-upload" ]]; then
  NO_UPLOAD=1
elif [[ -n "${1:-}" ]]; then
  echo "usage: $0 [--no-upload]" >&2
  exit 2
fi

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}"
export MAKEFLAGS="${MAKEFLAGS:--j8}"
export CMAKE_BUILD_PARALLEL_LEVEL="${CMAKE_BUILD_PARALLEL_LEVEL:-8}"

EXPECTED="0.5.0"

package_version() {
  awk '
    $0 ~ /^\[package\]/ { in_pkg = 1; next }
    in_pkg && $0 ~ /^\[/ { exit }
    in_pkg && $0 ~ /^version = "/ {
      gsub(/"/, "", $3)
      print $3
      exit
    }
  ' "$1"
}

rust_version="$(package_version Cargo.toml)"
fuzz_version="$(package_version fuzz/Cargo.toml)"
python_setup="$(awk -F'"' '/^[[:space:]]*version=/{ print $2; exit }' python/setup.py)"
python_attr="$(awk -F'"' '/^__version__/{ print $2; exit }' python/bitcoinpqc/__init__.py)"
node_version="$(jq -r .version nodejs/package.json)"
node_name="$(jq -r .name nodejs/package.json)"
wasm_version="$(jq -r .version wasm/package.json)"
wasm_name="$(jq -r .name wasm/package.json)"
wasm_private="$(jq -r .private wasm/package.json)"

if [[ "$rust_version" != "$EXPECTED" || "$python_setup" != "$EXPECTED" || "$python_attr" != "$EXPECTED" || "$node_version" != "$EXPECTED" || "$wasm_version" != "$EXPECTED" ]]; then
  echo "refusing to publish: shipping versions must be ${EXPECTED}" >&2
  echo "rust=${rust_version} python_setup=${python_setup} python_attr=${python_attr} node=${node_version} wasm=${wasm_version}" >&2
  exit 1
fi
if [[ "$node_name" != "bitcoinpqc" || "$wasm_name" != "bitcoinpqc" ]]; then
  echo "refusing to publish a scoped name (got node=${node_name} wasm=${wasm_name})" >&2
  exit 1
fi
if [[ "$node_name" == @jbride/* || "$wasm_name" == @jbride/* ]]; then
  echo "refusing @jbride package" >&2
  exit 1
fi
if [[ "$wasm_private" != "true" ]]; then
  echo "refusing to continue: Emscripten wasm package is not private" >&2
  exit 1
fi
if [[ "$fuzz_version" == "$EXPECTED" ]]; then
  echo "refusing to publish fuzz" >&2
  exit 1
fi

# Host Python is externally managed and may not have the build frontend.
# A private venv supplies `python3 -m build` and `twine` without a system install.
if ! python3 -c 'import build' >/dev/null 2>&1 || ! command -v twine >/dev/null 2>&1; then
  tools="${PUBLISH_TOOLS:-${XDG_CACHE_HOME:-$HOME/.cache}/bitcoinpqc-publish-tools}"
  if [[ ! -x "$tools/bin/twine" ]] || ! "$tools/bin/python3" -c 'import build' >/dev/null 2>&1; then
    python3 -m venv "$tools"
    "$tools/bin/pip" install build twine
  fi
  export PATH="$tools/bin:$PATH"
fi

echo "Building fresh ${EXPECTED} artifacts (dropping leftover 0.4.1 dists)"
rm -rf python/dist
mkdir -p python/dist
(
  cd python
  python3 -m build
)
if ls python/dist | grep -q '0\.4\.1'; then
  echo "python/dist still contains 0.4.1 artifacts" >&2
  exit 1
fi
if ! ls python/dist | grep -q "${EXPECTED}"; then
  echo "python/dist has no ${EXPECTED} artifact" >&2
  exit 1
fi

(
  cd nodejs
  if [[ -d "$ROOT/wasm/vendor/secp256k1/src" ]]; then
    SECP256K1_SRC="$ROOT/wasm/vendor/secp256k1" bash scripts/sync-c-sources.sh
  else
    bash scripts/sync-c-sources.sh
  fi
)
(
  cd wasm
  npm run build
)
bash nodejs/scripts/assemble-npm-package.sh

echo "crates.io bitcoinpqc ${EXPECTED}"
echo "PyPI bitcoinpqc ${EXPECTED}"
echo "npm bitcoinpqc ${EXPECTED}"
echo "not publishing private Emscripten wasm package"
echo "not publishing @jbride/bitcoinpqc"
echo "not publishing @jbride/bitcoinpqc-wasm"
echo "not publishing fuzz"

if [[ "$NO_UPLOAD" -eq 1 ]]; then
  echo "no-upload: skipped cargo publish, twine upload, and npm publish"
  exit 0
fi

cargo publish
(
  cd python
  twine upload dist/*
)
(
  cd nodejs
  npm publish --access public
)
