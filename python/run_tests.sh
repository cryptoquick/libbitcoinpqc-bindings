#!/bin/bash

# Run the Python tests for libbitcoinpqc

# Exit on any error
set -e

echo "Running libbitcoinpqc Python API tests..."

# Prefer the cmake/flake C library. Cargo target/ is a Rust cdylib without
# bitcoin_pqc_* and is not a C library success path.
c_lib_in_dir() {
    [ -f "$1/libbitcoinpqc.so" ] || [ -f "$1/libbitcoinpqc.dylib" ]
}

is_cargo_target_libdir() {
    case "$1" in
        */target/debug|*/target/debug/*|*/target/release|*/target/release/*)
            return 0
            ;;
    esac
    return 1
}

# Flake rustEnv.LIBBITCOINPQC_PREFIX is the C library install. nix develop
# leaves LD_LIBRARY_PATH empty, so prepend that prefix before searching.
if [ -n "${LIBBITCOINPQC_PREFIX:-}" ]; then
    prefix_libs="${LIBBITCOINPQC_PREFIX}/lib"
    if [ -d "${LIBBITCOINPQC_PREFIX}/lib64" ]; then
        prefix_libs="${prefix_libs}:${LIBBITCOINPQC_PREFIX}/lib64"
    fi
    export LD_LIBRARY_PATH="${prefix_libs}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    export DYLD_LIBRARY_PATH="${prefix_libs}${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"
fi

found_c=""
if c_lib_in_dir "../build/lib"; then
    found_c="../build/lib"
elif [ -n "${LIBBITCOINPQC_PREFIX:-}" ] && c_lib_in_dir "${LIBBITCOINPQC_PREFIX}/lib"; then
    found_c="${LIBBITCOINPQC_PREFIX}/lib"
elif [ -n "${LIBBITCOINPQC_PREFIX:-}" ] && c_lib_in_dir "${LIBBITCOINPQC_PREFIX}/lib64"; then
    found_c="${LIBBITCOINPQC_PREFIX}/lib64"
else
    search="${LD_LIBRARY_PATH:-}:${DYLD_LIBRARY_PATH:-}"
    OLDIFS=$IFS
    IFS=:
    for dir in $search; do
        IFS=$OLDIFS
        [ -n "$dir" ] || continue
        if is_cargo_target_libdir "$dir"; then
            continue
        fi
        if c_lib_in_dir "$dir"; then
            found_c="$dir"
            break
        fi
    done
    IFS=$OLDIFS
fi

if [ -n "$found_c" ]; then
    echo "Found C library at $found_c"
    if [ -d "$found_c" ]; then
        abs="$(cd "$found_c" && pwd)"
        export LD_LIBRARY_PATH="${abs}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
        export DYLD_LIBRARY_PATH="${abs}${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"
    fi
elif [ -f "/usr/lib/libbitcoinpqc.so" ] || [ -f "/usr/lib/libbitcoinpqc.dylib" ]; then
    echo "Found C library at /usr/lib"
elif [ -f "/usr/local/lib/libbitcoinpqc.so" ] || [ -f "/usr/local/lib/libbitcoinpqc.dylib" ]; then
    echo "Found C library at /usr/local/lib"
else
    echo "WARNING: C library not found in cmake build/lib, LIBBITCOINPQC_PREFIX, env library paths, or system paths"
    if [ -f "../target/debug/libbitcoinpqc.so" ] || [ -f "../target/debug/libbitcoinpqc.dylib" ] \
        || [ -f "../target/release/libbitcoinpqc.so" ] || [ -f "../target/release/libbitcoinpqc.dylib" ]; then
        echo "WARNING: cargo target/ libbitcoinpqc is the Rust cdylib, not the C library"
    fi
fi

# Test seam: print loader env after prefix prepend, then exit (no python3).
if [ "${BITCOINPQC_RUN_TESTS_PRINT_LOADER_ENV:-}" = "1" ]; then
    printf "LD_LIBRARY_PATH=%s\n" "${LD_LIBRARY_PATH:-}"
    printf "DYLD_LIBRARY_PATH=%s\n" "${DYLD_LIBRARY_PATH:-}"
    exit 0
fi

# Run unittest tests. Buffer passing-test stdout so the construction helper's
# tamper-contract FAILED line cannot leak into this script's log. Living
# fixtures still fail this process: unittest asserts, then python -m p2mr.p2mr
# below exits 1 on a real mismatch (set -e).
python3 -m unittest discover -s tests -b

# Living BIP 360 construction fixtures. set -e fails closed if the helper
# reports a vector mismatch. Do not treat helper FAILED as non-fatal.
echo "Running living BIP 360 P2MR construction fixtures..."
python3 -m p2mr.p2mr

echo "All tests passed!"

# Run the example
echo -e "\nRunning example..."
python3 examples/basic_usage.py
