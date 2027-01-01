//! Source contract: `[package].exclude` lists `"/.github/**"` so `cargo package`
//! omits this crate's GitHub Actions tree from the packed crate.

fn cargo_toml_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")
}

fn cargo_toml_text() -> String {
    let path = cargo_toml_path();
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

/// `[package]` table body: from the `[package]` header to the next table.
fn package_table(toml: &str) -> &str {
    let start = toml
        .find("[package]")
        .unwrap_or_else(|| panic!("Cargo.toml is missing a [package] table"));
    let after_header = &toml[start + "[package]".len()..];
    let end = after_header.find("\n[").unwrap_or(after_header.len());
    &after_header[..end]
}

/// Quoted strings in `[package].exclude`, skipping comment lines.
fn package_exclude_globs(toml: &str) -> Vec<String> {
    let package = package_table(toml);
    let marker = "exclude = [";
    let start = package.find(marker).unwrap_or_else(|| {
        panic!("[package] is missing exclude = [; package.exclude must list \"/.github/**\"")
    });
    let after = &package[start + marker.len()..];
    let end = after
        .find(']')
        .unwrap_or_else(|| panic!("[package].exclude array is unclosed"));
    let body = &after[..end];

    let mut globs = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(q0) = line.find('"') else {
            continue;
        };
        let rest = &line[q0 + 1..];
        let Some(q1) = rest.find('"') else {
            panic!("unclosed exclude glob quote in {line:?}");
        };
        globs.push(rest[..q1].to_string());
    }
    globs
}

#[test]
fn package_exclude_contains_github_glob() {
    let toml = cargo_toml_text();
    let globs = package_exclude_globs(&toml);
    assert!(
        globs.iter().any(|g| g == "/.github/**"),
        "package.exclude must contain the exact glob \"/.github/**\" so packed crates omit GitHub Actions; got {globs:?}"
    );
}

/// Packed-crate grep uses one four-letter token. This file must not contain
/// those letters in order. The needle is concatenated so this test does not
/// introduce the token.
#[test]
fn github_exclude_source_does_not_contain_forbidden_substring() {
    let src = include_str!("github_exclude.rs");
    let needle = ["m", "o", "c", "k"].concat();
    let lower = src.to_ascii_lowercase();
    if let Some(idx) = lower.find(&needle) {
        let line_no = src[..idx].bytes().filter(|&b| b == b'\n').count() + 1;
        let line = src.lines().nth(line_no - 1).unwrap_or("");
        panic!(
            "tests/github_exclude.rs:{line_no} contains a forbidden four-letter substring: {line}"
        );
    }
}
