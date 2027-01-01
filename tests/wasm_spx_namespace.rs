//! Source contract: wasm32 SPHINCS/SLH `cc::Build` force-includes `spx_namespace.h`.

fn build_rs_source() -> &'static str {
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs"))
}

fn slice_named<'a>(src: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_idx = src
        .find(start)
        .unwrap_or_else(|| panic!("{label}: missing start marker {start:?}"));
    let after_start = &src[start_idx..];
    let end_rel = after_start
        .find(end)
        .unwrap_or_else(|| panic!("{label}: missing end marker {end:?}"));
    &after_start[..end_rel + end.len()]
}

fn has_spx_namespace_include(block: &str) -> bool {
    block.contains(r#"flag("-include")"#) && block.contains("spx_namespace.h")
}

#[test]
fn wasm32_sphincs_slh_cc_force_includes_spx_namespace() {
    let src = build_rs_source();
    let wasm = slice_named(
        src,
        "fn build_wasm_lib(",
        "\nfn rerun_if_sources_changed()",
        "build_wasm_lib",
    );

    let include_helper = slice_named(
        wasm,
        "let include = |build: &mut cc::Build|",
        "};",
        "shared wasm include()",
    );
    assert!(
        !has_spx_namespace_include(include_helper),
        "shared wasm include() must not -include spx_namespace.h (that would hit Dilithium and secp schnorr)"
    );

    let secp = slice_named(
        wasm,
        "let mut secp = cc::Build::new();",
        r#"secp.compile("secp256k1_wasm");"#,
        "secp wasm cc::Build",
    );
    let secp_schnorr = slice_named(
        wasm,
        "let mut secp_schnorr = cc::Build::new();",
        r#"secp_schnorr.compile("secp256k1_schnorr_wasm");"#,
        "secp schnorr wasm cc::Build",
    );
    let dilithium = slice_named(
        wasm,
        "let mut dilithium = cc::Build::new();",
        r#"dilithium.compile("dilithium_wasm");"#,
        "dilithium wasm cc::Build",
    );
    let sphincs = slice_named(
        wasm,
        "let other_sources = [",
        r#"other.compile("bitcoinpqc_wasm");"#,
        "wasm SPHINCS/SLH cc::Build",
    );

    assert!(
        sphincs.contains("src/slh_dsa/"),
        "wasm SPHINCS/SLH cc::Build must compile src/slh_dsa"
    );
    assert!(
        sphincs.contains("sphincsplus/ref/"),
        "wasm SPHINCS/SLH cc::Build must compile sphincsplus/ref"
    );
    assert!(
        sphincs.contains("let mut other = cc::Build::new();"),
        "wasm SPHINCS/SLH path must be the `other` cc::Build"
    );
    assert!(
        has_spx_namespace_include(sphincs),
        "wasm32 SPHINCS/SLH cc::Build (`other`) must flag(\"-include\") spx_namespace.h"
    );
    assert!(
        sphincs.contains(r#"pqc.join("src/spx_namespace.h")"#),
        "wasm32 SPHINCS/SLH -include path must be pqc.join(\"src/spx_namespace.h\")"
    );

    assert!(
        !has_spx_namespace_include(secp),
        "secp wasm cc::Build must not -include spx_namespace.h"
    );
    assert!(
        !has_spx_namespace_include(secp_schnorr),
        "secp schnorr wasm cc::Build must not -include spx_namespace.h"
    );
    assert!(
        !has_spx_namespace_include(dilithium),
        "dilithium wasm cc::Build must not -include spx_namespace.h"
    );

    let native = slice_named(
        src,
        r#"let dst = cmake::build("libbitcoinpqc");"#,
        "link_native_libbitcoinpqc(&dst);",
        "native cmake",
    );
    assert!(
        !has_spx_namespace_include(native),
        "native cmake invocation must not add cc -include of spx_namespace.h"
    );
    assert!(
        src.contains(r#"cmake::Config::new("libbitcoinpqc").build()"#),
        "windows-msvc cmake invocation must stay cmake::Config::new(\"libbitcoinpqc\").build()"
    );
}
