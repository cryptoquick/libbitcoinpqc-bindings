#!/usr/bin/env bash
# Publish the three public packages from this machine.
# crates.io bitcoinpqc, PyPI bitcoinpqc, and npm bitcoinpqc
# (native Node plus assembled ./wasm). Not a CI job.
# Does not publish the private Emscripten package, @jbride/bitcoinpqc,
# @jbride/bitcoinpqc-wasm, or fuzz.
#
# cargo publish / --dry-run runs before mutating tracked nodejs/wasm trees.
# Default path uploads. --no-upload still builds Node (tsc + node-gyp) and
# the same 0.6.0 artifacts, then stops.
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

EXPECTED="0.6.0"
# Superproject gitlink pin. Print and check. Do not hop the submodule.
EXPECTED_GITLINK="b092a8cc9412f4c542d814f01ef7d637705e2aac"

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

gitlink="$(git ls-files --stage -- libbitcoinpqc | awk '{ print $2 }')"
echo "libbitcoinpqc gitlink ${gitlink}"
if [[ -z "$gitlink" ]]; then
  echo "refusing to publish: libbitcoinpqc gitlink is not recorded" >&2
  exit 1
fi
if [[ "$gitlink" != "$EXPECTED_GITLINK" ]]; then
  echo "refusing to publish: libbitcoinpqc gitlink is ${gitlink}, expected ${EXPECTED_GITLINK}" >&2
  echo "not changing the gitlink" >&2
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

echo "Building fresh ${EXPECTED} artifacts (python/dist must contain only ${EXPECTED})"
rm -rf python/dist
mkdir -p python/dist
(
  cd python
  python3 -m build
)
shopt -s nullglob
dist_files=(python/dist/*)
if [[ ${#dist_files[@]} -eq 0 ]]; then
  echo "python/dist has no ${EXPECTED} artifact" >&2
  exit 1
fi
for f in "${dist_files[@]}"; do
  [[ -f "$f" ]] || continue
  base="${f##*/}"
  if [[ "$base" != *"${EXPECTED}"* ]]; then
    echo "python/dist contains non-${EXPECTED} artifact: ${base}" >&2
    exit 1
  fi
done
shopt -u nullglob

echo "crates.io bitcoinpqc ${EXPECTED}"
echo "PyPI bitcoinpqc ${EXPECTED}"
echo "npm bitcoinpqc ${EXPECTED}"
echo "not publishing private Emscripten wasm package"
echo "not publishing @jbride/bitcoinpqc"
echo "not publishing @jbride/bitcoinpqc-wasm"
echo "not publishing fuzz"

# crates.io before mutating tracked nodejs/wasm (assemble overwrites nodejs/wasm/).
if [[ "$NO_UPLOAD" -eq 1 ]]; then
  cargo publish --dry-run
else
  cargo publish
fi

# npm prepare runs "npm run build" -> sync-c-sources.sh. Export a copy with
# no .git so prepare does not clone bitcoin-core and does not nest a git repo.
if [[ ! -d "$ROOT/wasm/vendor/secp256k1/src" ]]; then
  echo "refusing to continue: missing ${ROOT}/wasm/vendor/secp256k1 (needed so npm does not clone bitcoin-core)" >&2
  exit 1
fi
secp_src="$(mktemp -d)"
cleanup_secp() {
  rm -rf "$secp_src"
}
trap cleanup_secp EXIT
cp -a "$ROOT/wasm/vendor/secp256k1/." "$secp_src/"
rm -rf "$secp_src/.git"
export SECP256K1_SRC="$secp_src"

# --no-upload still compiles TypeScript and the native addon.
(
  cd nodejs
  npm run build
)
rm -rf "$ROOT/nodejs/src/c_sources/secp256k1/.git"
(
  cd wasm
  npm run build
)
bash nodejs/scripts/assemble-npm-package.sh

if [[ "$NO_UPLOAD" -eq 1 ]]; then
  echo "no-upload: cargo publish --dry-run done; skipped cargo publish, twine upload, and npm publish"
  exit 0
fi

(
  cd python
  twine upload dist/*
)
(
  cd nodejs
  npm publish --access public
)
