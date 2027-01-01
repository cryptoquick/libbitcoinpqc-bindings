#!/usr/bin/env bash

# Script to sync C source files from the libbitcoinpqc submodule to src/c_sources
# This should be run before building or publishing the package

set -e

echo "Syncing C source files from libbitcoinpqc submodule..."

# Remove existing c_sources directory. A prior copy from a
# 0444/0555 SECP256K1_SRC (nix-store mode) is not writable.
if [ -d src/c_sources ]; then
    chmod -R u+w src/c_sources
fi
rm -rf src/c_sources

# Create new c_sources directory
mkdir -p src/c_sources

# Copy C source files
echo "Copying main C source file..."
cp ../libbitcoinpqc/src/bitcoinpqc.c src/c_sources/

echo "Copying secp256k1 Schnorr source files..."
cp ../libbitcoinpqc/src/secp256k1_schnorr.c src/c_sources/
cp ../libbitcoinpqc/src/secp256k1_schnorr.h src/c_sources/
echo "Copying secure_zero.h..."
cp ../libbitcoinpqc/src/secure_zero.h src/c_sources/
echo "Copying spx_namespace.h..."
cp ../libbitcoinpqc/src/spx_namespace.h src/c_sources/

echo "Copying ML-DSA source files..."
cp -r ../libbitcoinpqc/src/ml_dsa src/c_sources/

echo "Copying SLH-DSA source files..."
cp -r ../libbitcoinpqc/src/slh_dsa src/c_sources/

echo "Copying Dilithium reference implementation..."
cp -r ../libbitcoinpqc/dilithium/ref src/c_sources/dilithium_ref

echo "Copying SPHINCS+ reference implementation..."
# Copies the full upstream ref tree (SHAKE and SHA2 files). binding.gyp selects
# SHA2 sources only (hash_sha2.c, thash_sha2_simple.c, sha2.c); orphaned SHAKE
# files in sphincsplus_ref/ are intentionally not removed.
cp -r ../libbitcoinpqc/sphincsplus/ref src/c_sources/sphincsplus_ref

echo "Copying include files..."
cp -r ../libbitcoinpqc/include src/c_sources/

# libbitcoinpqc no longer ships src/randombytes_custom.c or
# src/randombytes_custom.h. A missing file must not abort (set -e)
# before the secp256k1 clone. Do not point this copy at another tree.
# binding.gyp defines LIBBITCOINPQC_EXPLICIT_ENTROPY=1 and does not
# compile a randombytes.c.
if [ -f ../libbitcoinpqc/src/randombytes_custom.c ]; then
    echo "Copying custom randombytes source..."
    cp ../libbitcoinpqc/src/randombytes_custom.c src/c_sources/
fi
if [ -f ../libbitcoinpqc/src/randombytes_custom.h ]; then
    echo "Copying custom randombytes header..."
    cp ../libbitcoinpqc/src/randombytes_custom.h src/c_sources/
fi

# Honor SECP256K1_SRC. Prefer on-disk vendor / v0.8.0 as used by the C overlay.
# Do not clone bitcoin-core over that pin. Strip .git from the secp copy.
SECP_DIR=src/c_sources/secp256k1
VENDOR_SECP="$(cd "$(dirname "$0")/../.." && pwd)/wasm/vendor/secp256k1"
rm -rf "$SECP_DIR"
if [ -n "${SECP256K1_SRC:-}" ] && [ -d "$SECP256K1_SRC" ]; then
    echo "Copying libsecp256k1 from SECP256K1_SRC=${SECP256K1_SRC}..."
    cp -r "$SECP256K1_SRC" "$SECP_DIR"
elif [ -f "$VENDOR_SECP/src/secp256k1.c" ]; then
    echo "Copying libsecp256k1 from on-disk vendor ${VENDOR_SECP}..."
    cp -r "$VENDOR_SECP" "$SECP_DIR"
else
    echo "Error: libsecp256k1 pin missing. Set SECP256K1_SRC or vendor wasm/vendor/secp256k1 (v0.8.0 as used by the C overlay)." >&2
    exit 1
fi
chmod -R u+w "$SECP_DIR"
rm -rf "$SECP_DIR/.git"

# Update include paths in C source files
echo "Updating include paths..."
if sed --version >/dev/null 2>&1; then
    SED_INPLACE=(-i)
else
    # BSD sed (macOS) requires an explicit backup suffix for -i.
    SED_INPLACE=(-i '')
fi
find src/c_sources -name "*.c" -exec sed "${SED_INPLACE[@]}" 's|../../dilithium/ref/|../dilithium_ref/|g' {} \;
find src/c_sources -name "*.c" -exec sed "${SED_INPLACE[@]}" 's|../../sphincsplus/ref/|../sphincsplus_ref/|g' {} \;
find src/c_sources -name "*.c" -exec sed "${SED_INPLACE[@]}" 's|../../include/|../include/|g' {} \;

echo "C source files synced successfully!"