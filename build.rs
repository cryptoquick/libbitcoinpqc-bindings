use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

// Clone fallback only. The tree under wasm/vendor/secp256k1 is v0.7.1
// (1a53f4961f337b4d166c25fce72ef0dc88806618). Nix copies that snapshot
// without .git, and the sandbox has no git. Do not rev-parse or re-clone
// when the three translation units are already present.
const SECP256K1_TAG: &str = "v0.7.1";
const SECP256K1_COMMIT: &str = "1a53f4961f337b4d166c25fce72ef0dc88806618";

/// True when wasm/bin/wasm_build.sh would compile this tree in place.
fn secp_sources_present(secp_dir: &Path) -> bool {
    secp_dir.join("src/secp256k1.c").is_file()
        && secp_dir.join("src/precomputed_ecmult.c").is_file()
        && secp_dir.join("src/precomputed_ecmult_gen.c").is_file()
}

/// Use the vendored libsecp256k1 tree. Clone only when it is missing.
fn ensure_secp256k1_vendor(manifest_dir: &Path) -> PathBuf {
    let secp_dir = manifest_dir.join("wasm/vendor/secp256k1");

    if secp_sources_present(&secp_dir) {
        return secp_dir;
    }

    if secp_dir.exists() {
        let _ = std::fs::remove_dir_all(&secp_dir);
    }

    let status = Command::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "--branch",
            SECP256K1_TAG,
            "https://github.com/bitcoin-core/secp256k1.git",
        ])
        .arg(&secp_dir)
        .status()
        .expect("failed to spawn git clone for libsecp256k1");

    if !status.success() {
        panic!("git clone libsecp256k1 failed with status {status}");
    }

    let actual = Command::new("git")
        .args(["-C", secp_dir.to_str().unwrap(), "rev-parse", "HEAD"])
        .output()
        .expect("failed to read libsecp256k1 HEAD");
    let actual_commit = String::from_utf8_lossy(&actual.stdout).trim().to_string();
    if actual_commit != SECP256K1_COMMIT {
        let checkout = Command::new("git")
            .args([
                "-C",
                secp_dir.to_str().unwrap(),
                "fetch",
                "--depth",
                "1",
                "origin",
                SECP256K1_COMMIT,
            ])
            .status()
            .expect("failed to spawn git fetch for libsecp256k1");
        if !checkout.success() {
            panic!("git fetch libsecp256k1 pin failed");
        }
        let checkout = Command::new("git")
            .args([
                "-C",
                secp_dir.to_str().unwrap(),
                "checkout",
                SECP256K1_COMMIT,
            ])
            .status()
            .expect("failed to spawn git checkout for libsecp256k1");
        if !checkout.success() {
            panic!("git checkout libsecp256k1 pin failed");
        }
    }

    secp_dir
}

fn apply_wasm_target(build: &mut cc::Build, clang: &str) {
    build
        .compiler(clang)
        .flag("-target")
        .flag("wasm32-unknown-unknown")
        .opt_level(2);
}

fn apply_secp256k1_defines(build: &mut cc::Build) {
    build
        .define("ECMULT_GEN_PREC_BITS", "4")
        .define("ECMULT_WINDOW_SIZE", "15")
        .define("ENABLE_MODULE_SCHNORRSIG", "1")
        .define("ENABLE_MODULE_EXTRAKEYS", "1")
        .define("USE_NUM_NONE", "1")
        .define("USE_FIELD_INV_BUILTIN", "1")
        .define("USE_SCALAR_INV_BUILTIN", "1")
        .define("USE_ENDOMORPHISM", "1")
        .define("USE_FIELD_10X26", "1")
        .define("USE_SCALAR_8X32", "1");
}

/// C sources and flags for wasm32 builds.
///
/// Keep in sync with `wasm/bin/wasm_build.sh` and `libbitcoinpqc/CMakeLists.txt`.
fn build_wasm_lib(manifest_dir: &Path) {
    let clang = env::var("CC_wasm32-unknown-unknown").unwrap_or_else(|_| "clang".to_string());
    let shim_include = manifest_dir.join("wasm/libc_shim/include");
    let secp_dir = ensure_secp256k1_vendor(manifest_dir);

    let pqc = manifest_dir.join("libbitcoinpqc");
    let include = |build: &mut cc::Build| {
        build
            .include(&shim_include)
            .include(pqc.join("include"))
            .include(pqc.join("src"))
            .include(pqc.join("dilithium/ref"))
            .include(pqc.join("sphincsplus/ref"));
    };

    // Dilithium: rename randombytes to avoid WASM32 ABI clash with SPHINCS+.
    let dilithium_sources = [
        "dilithium/ref/sign.c",
        "dilithium/ref/packing.c",
        "dilithium/ref/polyvec.c",
        "dilithium/ref/poly.c",
        "dilithium/ref/ntt.c",
        "dilithium/ref/reduce.c",
        "dilithium/ref/rounding.c",
        "dilithium/ref/fips202.c",
        "dilithium/ref/symmetric-shake.c",
    ];

    let mut secp = cc::Build::new();
    apply_wasm_target(&mut secp, &clang);
    apply_secp256k1_defines(&mut secp);
    secp.include(&shim_include)
        .include(&secp_dir)
        .include(secp_dir.join("include"))
        .include(secp_dir.join("src"))
        .file(secp_dir.join("src/secp256k1.c"))
        .file(secp_dir.join("src/precomputed_ecmult.c"))
        .file(secp_dir.join("src/precomputed_ecmult_gen.c"));
    secp.compile("secp256k1_wasm");

    let mut secp_schnorr = cc::Build::new();
    apply_wasm_target(&mut secp_schnorr, &clang);
    apply_secp256k1_defines(&mut secp_schnorr);
    include(&mut secp_schnorr);
    secp_schnorr
        .include(&shim_include)
        .include(&secp_dir)
        .include(secp_dir.join("include"))
        .include(secp_dir.join("src"))
        .file(pqc.join("src/secp256k1_schnorr.c"));
    secp_schnorr.compile("secp256k1_schnorr_wasm");

    let mut dilithium = cc::Build::new();
    apply_wasm_target(&mut dilithium, &clang);
    dilithium
        .define("DILITHIUM_MODE", "2")
        .define("PARAMS", "sphincs-sha2-128s")
        .define("CUSTOM_RANDOMBYTES", "1")
        .define("randombytes", "dilithium_randombytes");
    include(&mut dilithium);
    for src in dilithium_sources {
        dilithium.file(pqc.join(src));
    }
    dilithium.compile("dilithium_wasm");

    let other_sources = [
        "src/bitcoinpqc.c",
        "src/ml_dsa/keygen.c",
        "src/ml_dsa/sign.c",
        "src/ml_dsa/verify.c",
        "src/ml_dsa/utils.c",
        "src/slh_dsa/keygen.c",
        "src/slh_dsa/sign.c",
        "src/slh_dsa/verify.c",
        "src/slh_dsa/utils.c",
        "src/slh_dsa/external_message.c",
        "sphincsplus/ref/address.c",
        "sphincsplus/ref/fors.c",
        "sphincsplus/ref/hash_sha2.c",
        "sphincsplus/ref/merkle.c",
        "sphincsplus/ref/sign.c",
        "sphincsplus/ref/thash_sha2_simple.c",
        "sphincsplus/ref/utils.c",
        "sphincsplus/ref/utilsx1.c",
        "sphincsplus/ref/wots.c",
        "sphincsplus/ref/wotsx1.c",
        "sphincsplus/ref/sha2.c",
    ];

    let mut other = cc::Build::new();
    apply_wasm_target(&mut other, &clang);
    other
        .define("DILITHIUM_MODE", "2")
        .define("PARAMS", "sphincs-sha2-128s")
        .define("CUSTOM_RANDOMBYTES", "1");
    include(&mut other);
    // Match CMake -include src/spx_namespace.h on SPHINCS/SLH TUs. Not Dilithium or secp.
    other
        .flag("-include")
        .flag(&pqc.join("src/spx_namespace.h"));
    for src in other_sources {
        other.file(pqc.join(src));
    }
    other.file(manifest_dir.join("wasm/src/randombytes_wrapper.c"));
    other.file(manifest_dir.join("wasm/libc_shim/libc_shim.c"));
    other.compile("bitcoinpqc_wasm");

    println!("cargo:rustc-link-lib=static=secp256k1_wasm");
    println!("cargo:rustc-link-lib=static=secp256k1_schnorr_wasm");
    println!("cargo:rustc-link-lib=static=dilithium_wasm");
    println!("cargo:rustc-link-lib=static=bitcoinpqc_wasm");
}

fn rerun_if_sources_changed() {
    println!("cargo:rerun-if-changed=libbitcoinpqc/include/libbitcoinpqc/bitcoinpqc.h");
    println!("cargo:rerun-if-changed=libbitcoinpqc/include/libbitcoinpqc/ml_dsa.h");
    println!("cargo:rerun-if-changed=libbitcoinpqc/include/libbitcoinpqc/slh_dsa.h");
    println!("cargo:rerun-if-changed=libbitcoinpqc/src/");
    println!("cargo:rerun-if-changed=libbitcoinpqc/dilithium/");
    println!("cargo:rerun-if-changed=libbitcoinpqc/sphincsplus/");
    println!("cargo:rerun-if-changed=libbitcoinpqc/CMakeLists.txt");
    println!("cargo:rerun-if-changed=wasm/src/randombytes_wrapper.c");
    println!("cargo:rerun-if-changed=wasm/clang-wasm32.sh");
    println!("cargo:rerun-if-changed=wasm/secp_memmove_fix.h");
    println!("cargo:rerun-if-changed=wasm/libc_shim/");
    println!("cargo:rerun-if-changed=wasm/vendor/secp256k1/");
    println!("cargo:rerun-if-env-changed=CC_wasm32-unknown-unknown");
}

fn libbitcoinpqc_include_dir(manifest_dir: &Path) -> PathBuf {
    if let Ok(prefix) = env::var("LIBBITCOINPQC_PREFIX") {
        PathBuf::from(prefix).join("include")
    } else {
        manifest_dir.join("libbitcoinpqc/include")
    }
}

fn generate_bindings(manifest_dir: &Path) {
    // Always parse headers with the host triple so cross-compiles get full FFI.
    // Layout tests are disabled because struct sizes differ on wasm32 (usize = 32-bit).
    let host = env::var("HOST").expect("HOST not set");
    let include_dir = libbitcoinpqc_include_dir(manifest_dir);
    let header = include_dir.join("libbitcoinpqc/bitcoinpqc.h");

    let bindings = bindgen::Builder::default()
        .header(header.to_str().expect("valid UTF-8 header path"))
        .clang_arg(format!("--target={host}"))
        .clang_arg(format!("-I{}", include_dir.display()))
        .bitfield_enum("bitcoin_pqc_algorithm_t")
        .bitfield_enum("bitcoin_pqc_error_t")
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .allowlist_function("bitcoin_pqc_.*")
        .allowlist_type("bitcoin_pqc_.*")
        .allowlist_var("BITCOIN_PQC_.*")
        .layout_tests(false)
        .generate()
        .expect("Unable to generate bindings");

    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings
        .write_to_file(out_path.join("bindings.rs"))
        .expect("Couldn't write bindings!");
}

fn link_native_libbitcoinpqc(prefix: &Path) {
    let lib_dir = prefix.join("lib");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=bitcoinpqc");
    println!("cargo:rustc-link-lib=static=secp256k1");
    println!("cargo:rustc-link-lib=pthread");
    println!("cargo:rustc-link-lib=m");
    // Link full archives so libbitcoinpqc and libsecp256k1 resolve as a unit.
    println!(
        "cargo:rustc-link-arg={}",
        lib_dir.join("libbitcoinpqc.a").display()
    );
    println!(
        "cargo:rustc-link-arg={}",
        lib_dir.join("libsecp256k1.a").display()
    );
}

/// Native Windows MSVC. Default Visual Studio generator. Do not set gcc.
fn build_windows_msvc_libbitcoinpqc() -> PathBuf {
    cmake::Config::new("libbitcoinpqc").build()
}

const WINDOWS_MSVC_SECP_LIB_NAMES: &[&str] = &["secp256k1.lib", "libsecp256k1.lib"];

fn skip_windows_msvc_secp_search_dir(name: &str) -> bool {
    name.eq_ignore_ascii_case("CMakeFiles")
        || name.eq_ignore_ascii_case(".git")
        || name.eq_ignore_ascii_case("secp256k1-src")
        || name.eq_ignore_ascii_case("secp256k1-subbuild")
}

fn find_named_file_in_tree(root: &Path, names: &[&str], max_depth: usize) -> Option<PathBuf> {
    fn walk(dir: &Path, names: &[&str], depth: usize, max_depth: usize) -> Option<PathBuf> {
        if depth > max_depth {
            return None;
        }
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return None,
        };
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if !is_dir {
                continue;
            }
            let name = entry.file_name();
            if skip_windows_msvc_secp_search_dir(&name.to_string_lossy()) {
                continue;
            }
            if let Some(found) = walk(&entry.path(), names, depth + 1, max_depth) {
                return Some(found);
            }
        }
        None
    }
    if !root.is_dir() {
        return None;
    }
    walk(root, names, 0, max_depth)
}

/// FetchContent secp256k1 is often built as a nested CMake target, not installed
/// next to bitcoinpqc.lib. cmake crate binary dir is prefix/build.
fn find_windows_msvc_secp_lib(prefix: &Path) -> Option<PathBuf> {
    let lib_dir = prefix.join("lib");
    let configs = ["", "Debug", "Release", "RelWithDebInfo", "MinSizeRel"];
    for config in configs {
        let dir = if config.is_empty() {
            lib_dir.clone()
        } else {
            lib_dir.join(config)
        };
        for name in WINDOWS_MSVC_SECP_LIB_NAMES {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let cmake_build = prefix.join("build");
    let nested_dirs = [
        cmake_build.join("_deps/secp256k1-build"),
        cmake_build.join("_deps/secp256k1-build/src"),
        cmake_build.join("_deps/secp256k1-build/lib"),
    ];
    for nested in nested_dirs {
        for config in configs {
            let dir = if config.is_empty() {
                nested.clone()
            } else {
                nested.join(config)
            };
            for name in WINDOWS_MSVC_SECP_LIB_NAMES {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Some(found) = find_named_file_in_tree(&cmake_build, WINDOWS_MSVC_SECP_LIB_NAMES, 8) {
        return Some(found);
    }
    find_named_file_in_tree(prefix, WINDOWS_MSVC_SECP_LIB_NAMES, 8)
}

fn format_dir_listing(root: &Path, max_depth: usize, cap: usize) -> String {
    if !root.exists() {
        return format!("{} (missing)", root.display());
    }
    if !root.is_dir() {
        return format!("{} (not a directory)", root.display());
    }
    let mut lines = Vec::new();
    fn rec(dir: &Path, depth: usize, max_depth: usize, lines: &mut Vec<String>, cap: usize) {
        if lines.len() >= cap || depth > max_depth {
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => {
                lines.push(format!("{} (unreadable)", dir.display()));
                return;
            }
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if lines.len() >= cap {
                lines.push("... truncated ...".to_string());
                return;
            }
            let path = entry.path();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                lines.push(format!("{} (dir)", path.display()));
                let name = entry.file_name();
                if skip_windows_msvc_secp_search_dir(&name.to_string_lossy()) {
                    continue;
                }
                rec(&path, depth + 1, max_depth, lines, cap);
            } else {
                lines.push(format!("{} (file)", path.display()));
            }
        }
    }
    rec(root, 0, max_depth, &mut lines, cap);
    if lines.is_empty() {
        format!("{} (empty)", root.display())
    } else {
        lines.join("\n")
    }
}

fn collect_lib_files(root: &Path, out: &mut Vec<PathBuf>, cap: usize) {
    if out.len() >= cap || !root.is_dir() {
        return;
    }
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        if out.len() >= cap {
            return;
        }
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            let name = entry.file_name();
            if skip_windows_msvc_secp_search_dir(&name.to_string_lossy()) {
                continue;
            }
            collect_lib_files(&path, out, cap);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lib"))
        {
            out.push(path);
        }
    }
}

fn panic_windows_msvc_missing_secp(prefix: &Path) -> ! {
    let lib_dir = prefix.join("lib");
    let cmake_build = prefix.join("build");
    let mut lib_files = Vec::new();
    collect_lib_files(&lib_dir, &mut lib_files, 50);
    collect_lib_files(&cmake_build, &mut lib_files, 100);
    let lib_file_list = if lib_files.is_empty() {
        "(no .lib files found)".to_string()
    } else {
        lib_files
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    };
    panic!(
        "windows-msvc: neither secp256k1.lib nor libsecp256k1.lib found under cmake prefix {} \
         or nested cmake build {}. Cannot drop secp256k1 from the link.\n\
         prefix/lib:\n{}\n\
         cmake build tree:\n{}\n\
         .lib files:\n{}",
        prefix.display(),
        cmake_build.display(),
        format_dir_listing(&lib_dir, 3, 200),
        format_dir_listing(&cmake_build, 4, 200),
        lib_file_list
    );
}

/// VS multi-config may install under lib, lib/Debug, or lib/Release.
/// rustc windows-msvc already links kernel32 (InitOnceExecuteOnce).
/// secp256k1.lib is linked by full path (same form as Unix libsecp256k1.a).
fn link_windows_msvc_libbitcoinpqc(prefix: &Path) {
    let lib_dir = prefix.join("lib");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!(
        "cargo:rustc-link-search=native={}",
        lib_dir.join("Debug").display()
    );
    println!(
        "cargo:rustc-link-search=native={}",
        lib_dir.join("Release").display()
    );
    println!("cargo:rustc-link-lib=static=bitcoinpqc");
    let secp_lib = find_windows_msvc_secp_lib(prefix)
        .unwrap_or_else(|| panic_windows_msvc_missing_secp(prefix));
    // Full path so rustc/link.exe does not search for secp256k1.lib (LNK1181).
    println!("cargo:rustc-link-arg={}", secp_lib.display());
}

fn main() {
    rerun_if_sources_changed();
    println!("cargo:rerun-if-env-changed=LIBBITCOINPQC_PREFIX");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let cmake_lists = manifest_dir.join("libbitcoinpqc/CMakeLists.txt");
    let lib_prefix = env::var("LIBBITCOINPQC_PREFIX").ok();
    if lib_prefix.is_none() && !cmake_lists.exists() {
        panic!(
            "libbitcoinpqc submodule not initialized (missing {}). \
             Run: git submodule update --init --recursive",
            cmake_lists.display()
        );
    }

    let target = env::var("TARGET").expect("TARGET not set");

    if target.starts_with("wasm32") {
        build_wasm_lib(&manifest_dir);
    } else if target.ends_with("-windows-msvc") {
        let dst = if let Some(prefix) = lib_prefix {
            PathBuf::from(prefix)
        } else {
            build_windows_msvc_libbitcoinpqc()
        };
        link_windows_msvc_libbitcoinpqc(&dst);
    } else if target.ends_with("-windows-gnu") {
        // Local MinGW only. Native Windows CI is MSVC.
        let dst = if let Some(prefix) = lib_prefix {
            PathBuf::from(prefix)
        } else {
            cmake::Config::new("libbitcoinpqc")
                .generator("Ninja")
                .define("CMAKE_C_COMPILER", "gcc")
                .build()
        };
        let lib_dir = dst.join("lib");
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
        println!("cargo:rustc-link-lib=static=bitcoinpqc");
        println!("cargo:rustc-link-lib=static=secp256k1");
        println!("cargo:rustc-link-lib=pthread");
    } else if let Some(prefix) = lib_prefix {
        link_native_libbitcoinpqc(Path::new(&prefix));
    } else {
        let dst = cmake::build("libbitcoinpqc");
        link_native_libbitcoinpqc(&dst);
    }

    generate_bindings(&manifest_dir);
}
