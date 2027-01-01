#!/bin/bash

# Build script to compile Bitcoin PQC C libraries to WebAssembly using Emscripten
# Prerequisites: Emscripten SDK must be installed and activated

set -e

echo "Building Bitcoin PQC libraries for WebAssembly..."

# Require emcc on PATH (system package / nix / whatever). No emsdk version pin.
if ! command -v emcc &> /dev/null; then
    echo "Error: Emscripten (emcc) not found on PATH."
    echo "Install Emscripten so emcc is available, e.g.:"
    echo "  pacman -S emscripten"
    echo "  nix-shell -p emscripten"
    echo "  apt install emscripten"
    exit 1
fi
echo "Using $(command -v emcc)"
emcc --version | head -1

# Get the project root directory (assuming script is in wasm/bin)
PROJECT_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$PROJECT_ROOT"

# Output directory
OUTPUT_DIR="wasm/dist"
OBJ_DIR="wasm/obj"
mkdir -p "$OUTPUT_DIR" "$OBJ_DIR"

# Overlay C (schnorr-exact-32). Never hop the libbitcoinpqc gitlink.
# Never use nix-store libbitcoinpqc-0.1.0 as the C source of truth.
C_ROOT="${LIBBITCOINPQC_SRC:-$PROJECT_ROOT/libbitcoinpqc}"
if [ ! -f "$C_ROOT/src/bitcoinpqc.c" ] || [ ! -f "$C_ROOT/src/secp256k1_schnorr.c" ]; then
    echo "Error: C sources missing under $C_ROOT. Set LIBBITCOINPQC_SRC to the overlay tree." >&2
    exit 1
fi
# CMake on overlay 9cf8b316 force-includes this header on SPHINCS+ TUs and
# src/slh_dsa wrappers. Gitlink C without it is not a valid overlay.
if [ ! -f "$C_ROOT/src/spx_namespace.h" ]; then
    echo "Error: missing $C_ROOT/src/spx_namespace.h. Set LIBBITCOINPQC_SRC to overlay C 9cf8b316+." >&2
    exit 1
fi
echo "Using C sources from $C_ROOT"

# Honor SECP256K1_SRC. Prefer on-disk vendor / v0.8.0 as used by the C overlay.
# Do not git-archive bitcoin-core over that pin.
# Copy secp to a distinct dest (wasm/obj/secp256k1-src), never into the source
# tree. When dest was wasm/vendor/secp256k1 and SECP256K1_SRC pointed at that
# same directory, `cp -a src/. dest/` recursed into itself and never reached emcc.
SECP_VENDOR="$PROJECT_ROOT/wasm/vendor/secp256k1"
SECP_DIR="$PROJECT_ROOT/wasm/obj/secp256k1-src"
mkdir -p "$OBJ_DIR"

if [ -n "${SECP256K1_SRC:-}" ] && [ -d "$SECP256K1_SRC" ]; then
    secp_src="$(cd "$SECP256K1_SRC" && pwd)"
    echo "Copying libsecp256k1 from SECP256K1_SRC=${SECP256K1_SRC} (canonical $secp_src) to distinct dest $SECP_DIR..."
elif [ -f "$SECP_VENDOR/src/secp256k1.c" ] \
    && [ -f "$SECP_VENDOR/src/precomputed_ecmult.c" ] \
    && [ -f "$SECP_VENDOR/src/precomputed_ecmult_gen.c" ]; then
    secp_src="$(cd "$SECP_VENDOR" && pwd)"
    echo "Copying on-disk vendor $secp_src to distinct dest $SECP_DIR..."
else
    echo "Error: libsecp256k1 pin missing. Set SECP256K1_SRC or vendor wasm/vendor/secp256k1 (v0.8.0 as used by the C overlay)." >&2
    exit 1
fi

secp_dest_parent="$(cd "$OBJ_DIR" && pwd)"
if [ "$secp_src" = "$secp_dest_parent" ] || [ "$secp_src" = "$secp_dest_parent/secp256k1-src" ]; then
    echo "Error: secp source $secp_src collides with dest under $secp_dest_parent" >&2
    exit 1
fi
case "$secp_dest_parent" in
    "$secp_src"|"$secp_src"/*)
        echo "Error: secp dest parent $secp_dest_parent is inside source $secp_src" >&2
        exit 1
        ;;
esac

rm -rf "$SECP_DIR"
mkdir -p "$SECP_DIR"
cp -a "$secp_src"/. "$SECP_DIR"/
rm -rf "$SECP_DIR/.git"

if [ ! -f "$SECP_DIR/src/secp256k1.c" ] \
    || [ ! -f "$SECP_DIR/src/precomputed_ecmult.c" ] \
    || [ ! -f "$SECP_DIR/src/precomputed_ecmult_gen.c" ]; then
    echo "Error: secp copy missing required sources under $SECP_DIR" >&2
    exit 1
fi

# Common compiler flags (shared between compile and link steps)
COMMON_FLAGS=(
    -O2                              # Use O2 instead of O3 (O3 can break VLAs in WASM)
    -DDILITHIUM_MODE=2
    -DPARAMS=sphincs-sha2-128s
    -DCUSTOM_RANDOMBYTES=1
    -DLIBBITCOINPQC_EXPLICIT_ENTROPY=1
)

# libsecp256k1 compile flags.
# This commit's headers (src/field.h, src/scalar.h, src/util.h) select the
# field and scalar from SECP256K1_WIDEMUL_*, which util.h sets by itself.
# They do not read USE_FIELD_10X26, USE_SCALAR_8X32, USE_NUM_NONE,
# USE_FIELD_INV_BUILTIN, USE_SCALAR_INV_BUILTIN, USE_ENDOMORPHISM, or
# ECMULT_GEN_PREC_BITS. Signing tables use COMB_BLOCKS and COMB_TEETH.
# Left unset, ecmult_gen.h defaults to 11 and 6 (the 22 KiB table).
# ECMULT_WINDOW_SIZE 15 matches the guard in src/precomputed_ecmult.c.
# schnorrsig requires extrakeys (src/CMakeLists.txt).
SECP_DEFINES=(
    -DECMULT_WINDOW_SIZE=15
    -DENABLE_MODULE_SCHNORRSIG=1
    -DENABLE_MODULE_EXTRAKEYS=1
)

# Linker flags (only for the final link step)
# Single-threaded default; Emscripten pthread stubs satisfy pthread_once in secp256k1_schnorr.c
LINK_FLAGS=(
    -s WASM=1                        # Output WebAssembly
    -s EXPORTED_RUNTIME_METHODS='["ccall","cwrap","UTF8ToString","stringToUTF8","HEAP8","HEAP32","HEAPU8"]'
    -s EXPORTED_FUNCTIONS='["_bitcoin_pqc_keygen","_bitcoin_pqc_public_key_size","_bitcoin_pqc_secret_key_size","_bitcoin_pqc_signature_size","_bitcoin_pqc_keypair_free","_bitcoin_pqc_sign","_bitcoin_pqc_signature_free","_bitcoin_pqc_verify","_malloc","_free"]'
    -s ALLOW_MEMORY_GROWTH=1         # Allow memory to grow
    -s INITIAL_MEMORY=33554432       # 32MB initial memory
    -s MAXIMUM_MEMORY=134217728      # 128MB max memory
    -s STACK_SIZE=10485760           # 10MB stack (SPHINCS+ needs significant stack space)
    -s TOTAL_STACK=10485760          # Total stack size
    -s MODULARIZE=1                  # Use module pattern
    -s EXPORT_NAME="Module"          # Module name
    -s STANDALONE_WASM=0             # Enable JS glue code
    --no-entry                       # No main function
)

# Include directories
INCLUDE_DIRS=(
    -I"$C_ROOT/include"
    -I"$C_ROOT/src"
    -I"$C_ROOT/dilithium/ref"
    -I"$C_ROOT/sphincsplus/ref"
    -I"$SECP_DIR/include"
)

# secp256k1 Schnorr wrapper (compiled with SECP_DEFINES, separate from other API sources)
SECP_SCHNORR_SOURCE="$C_ROOT/src/secp256k1_schnorr.c"

# Source files for bitcoinpqc main API
BITCOINPQC_SOURCES=(
    "$C_ROOT/src/bitcoinpqc.c"
    "$C_ROOT/src/ml_dsa/keygen.c"
    "$C_ROOT/src/ml_dsa/sign.c"
    "$C_ROOT/src/ml_dsa/verify.c"
    "$C_ROOT/src/ml_dsa/utils.c"
    "$C_ROOT/src/slh_dsa/keygen.c"
    "$C_ROOT/src/slh_dsa/sign.c"
    "$C_ROOT/src/slh_dsa/verify.c"
    "$C_ROOT/src/slh_dsa/utils.c"
    "$C_ROOT/src/slh_dsa/external_message.c"
)

# libsecp256k1 sources. src/CMakeLists.txt still compiles these three files.
# Module bodies are #include "modules/.../main_impl.h" from src/secp256k1.c.
SECP_SOURCES=(
    "$SECP_DIR/src/secp256k1.c"
    "$SECP_DIR/src/precomputed_ecmult.c"
    "$SECP_DIR/src/precomputed_ecmult_gen.c"
)

# Dilithium reference implementation sources
# NOTE: Compiled separately with -Drandombytes=dilithium_randombytes to avoid
# ABI conflict with SPHINCS+ on WASM32 (size_t=i32 vs unsigned long long=i64)
DILITHIUM_SOURCES=(
    "$C_ROOT/dilithium/ref/sign.c"
    "$C_ROOT/dilithium/ref/packing.c"
    "$C_ROOT/dilithium/ref/polyvec.c"
    "$C_ROOT/dilithium/ref/poly.c"
    "$C_ROOT/dilithium/ref/ntt.c"
    "$C_ROOT/dilithium/ref/reduce.c"
    "$C_ROOT/dilithium/ref/rounding.c"
    "$C_ROOT/dilithium/ref/fips202.c"
    "$C_ROOT/dilithium/ref/symmetric-shake.c"
)

# SPHINCS+ reference implementation sources
SPHINCSPLUS_SOURCES=(
    "$C_ROOT/sphincsplus/ref/address.c"
    "$C_ROOT/sphincsplus/ref/fors.c"
    "$C_ROOT/sphincsplus/ref/hash_sha2.c"
    "$C_ROOT/sphincsplus/ref/merkle.c"
    "$C_ROOT/sphincsplus/ref/sign.c"
    "$C_ROOT/sphincsplus/ref/thash_sha2_simple.c"
    "$C_ROOT/sphincsplus/ref/utils.c"
    "$C_ROOT/sphincsplus/ref/utilsx1.c"
    "$C_ROOT/sphincsplus/ref/wots.c"
    "$C_ROOT/sphincsplus/ref/wotsx1.c"
    "$C_ROOT/sphincsplus/ref/sha2.c"
)

# WASM-specific randombytes implementation
# Provides both randombytes() (SPHINCS+ signature: unsigned long long) and
# dilithium_randombytes() (Dilithium signature: size_t), both backed by
# the same entropy buffer managed via pqc_randombytes_init/cleanup.
WRAPPER_SOURCES=(
    "$PROJECT_ROOT/wasm/src/randombytes_wrapper.c"
)

# Non-Dilithium sources (compiled normally)
OTHER_SOURCES=(
    "${BITCOINPQC_SOURCES[@]}"
    "${SPHINCSPLUS_SOURCES[@]}"
    "${WRAPPER_SOURCES[@]}"
)

echo "Compiling C sources to WebAssembly..."
echo "Note: This may take a few minutes due to large codebase..."

# Helper: derive a unique object filename from a source path
# e.g. .../dilithium/ref/sign.c -> dilithium_ref_sign.o
unique_objname() {
    local src="$1"
    local rel="${src#$PROJECT_ROOT/}"
    rel="${rel#$C_ROOT/}"
    # Replace path separators with underscores, strip .c extension
    echo "$OBJ_DIR/$(echo "${rel%.c}" | tr '/' '_').o"
}

# Step 1: Compile libsecp256k1 sources
echo "  Compiling libsecp256k1..."
SECP_OBJS=()
for src in "${SECP_SOURCES[@]}"; do
    objname="$(unique_objname "$src")"
    emcc -c "${COMMON_FLAGS[@]}" "${SECP_DEFINES[@]}" \
        -I"$SECP_DIR" -I"$SECP_DIR/include" -I"$SECP_DIR/src" \
        -Wno-unused-function \
        "$src" -o "$objname"
    SECP_OBJS+=("$objname")
done

# Step 1b: Compile secp256k1_schnorr.c with same SECP_DEFINES as libsecp256k1
echo "  Compiling secp256k1_schnorr..."
SECP_SCHNORR_OBJ="$(unique_objname "$SECP_SCHNORR_SOURCE")"
emcc -c "${COMMON_FLAGS[@]}" "${SECP_DEFINES[@]}" "${INCLUDE_DIRS[@]}" \
    -Wno-unused-function \
    "$SECP_SCHNORR_SOURCE" -o "$SECP_SCHNORR_OBJ"
SECP_OBJS+=("$SECP_SCHNORR_OBJ")

# Step 2: Compile Dilithium sources to object files with renamed randombytes.
# On WASM32, Dilithium's randombytes(uint8_t*, size_t) and SPHINCS+'s
# randombytes(unsigned char*, unsigned long long) have incompatible ABIs.
# The -D renames all Dilithium randombytes references to dilithium_randombytes,
# which is provided by randombytes_wrapper.c with the correct (size_t) signature.
echo "  Compiling Dilithium sources (with renamed randombytes)..."
DILITHIUM_OBJS=()
for src in "${DILITHIUM_SOURCES[@]}"; do
    objname="$(unique_objname "$src")"
    emcc -c "${COMMON_FLAGS[@]}" "${INCLUDE_DIRS[@]}" \
        -Drandombytes=dilithium_randombytes \
        "$src" -o "$objname"
    DILITHIUM_OBJS+=("$objname")
done

# Step 3: Compile all other sources to object files (normal randombytes)
# Match CMake COMPILE_OPTIONS "-include" src/spx_namespace.h on SPHINCS+
# reference TUs and src/slh_dsa/*.c. Do not rewrite sphincsplus/ref.
# Do not apply to secp, Dilithium, bitcoinpqc.c, ml_dsa, or the WASM wrapper.
echo "  Compiling SPHINCS+, wrapper, and API sources..."
OTHER_OBJS=()
for src in "${OTHER_SOURCES[@]}"; do
    objname="$(unique_objname "$src")"
    extra_flags=()
    case "$src" in
        */sphincsplus/*|*/slh_dsa/*)
            extra_flags=(-include "$C_ROOT/src/spx_namespace.h")
            ;;
    esac
    emcc -c "${COMMON_FLAGS[@]}" "${INCLUDE_DIRS[@]}" "${extra_flags[@]}" \
        "$src" -o "$objname"
    OTHER_OBJS+=("$objname")
done

# Step 4: Link all object files into the final WASM module
echo "  Linking..."
emcc "${COMMON_FLAGS[@]}" "${LINK_FLAGS[@]}" \
    "${SECP_OBJS[@]}" "${DILITHIUM_OBJS[@]}" "${OTHER_OBJS[@]}" \
    -o "$OUTPUT_DIR/bitcoinpqc.js"

# Clean up object files
rm -rf "$OBJ_DIR"

if [ -f "$OUTPUT_DIR/index.js" ]; then
    cp -f "$OUTPUT_DIR/index.js" "$OUTPUT_DIR/index.mjs"
fi

echo "Build complete!"
echo ""
echo "Output files:"
echo "  - $OUTPUT_DIR/bitcoinpqc.js"
echo "  - $OUTPUT_DIR/bitcoinpqc.wasm"
if [ -f "$OUTPUT_DIR/index.mjs" ]; then
    echo "  - $OUTPUT_DIR/index.mjs"
fi