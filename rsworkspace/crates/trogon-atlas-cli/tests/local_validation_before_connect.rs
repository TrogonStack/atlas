#![allow(clippy::unwrap_used, clippy::expect_used)]

// Local argument / path validation must fail before trogon-atlas attempts a gRPC
// connect. Otherwise an unreachable --endpoint masks the real authoring
// error (missing resolve flags, missing manifest file) with a connection
// failure. These tests deliberately point at a black-hole endpoint.

use std::process::Command;

fn trogon_atlas(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
        .arg("--endpoint")
        .arg("http://127.0.0.1:1")
        .arg("--rpc-timeout-secs")
        .arg("1")
        .args(args)
        .output()
        .expect("trogon-atlas must spawn")
}

#[test]
fn resolve_missing_strategy_flags_errors_without_connecting() {
    let out = trogon_atlas(&[
        "branch",
        "resolve",
        "any-branch",
        "--kind",
        "event",
        "--namespace",
        "ns",
        "--slug",
        "a",
        "--expect-state",
        "base=1,ours=2,theirs=3",
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "resolve without strategy flags must fail: {stderr}"
    );
    assert!(
        stderr.contains("specify exactly one of --take-theirs, --keep-ours or --take-merged"),
        "local flag validation must win over connect errors; got: {stderr}"
    );
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before local flag validation; got: {stderr}"
    );
}

#[test]
fn resolve_zero_version_errors_without_connecting() {
    let out = trogon_atlas(&[
        "branch",
        "resolve",
        "any-branch",
        "--kind",
        "event",
        "--namespace",
        "ns",
        "--slug",
        "a",
        "--expect-state",
        "base=1,ours=2,theirs=3",
        "--version",
        "0",
        "--take-theirs",
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "resolve with --version 0 must fail: {stderr}"
    );
    assert!(
        stderr.contains("version") && (stderr.contains("positive") || stderr.contains('0')),
        "local version validation must reject 0; got: {stderr}"
    );
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before local version validation; got: {stderr}"
    );
}

#[test]
fn branch_create_invalid_name_errors_without_connecting() {
    let out = trogon_atlas(&["branch", "create", "bad name with spaces"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "invalid branch name must fail: {stderr}"
    );
    assert!(
        stderr.contains("invalid") || stderr.contains("branch name"),
        "local branch-name validation must win over connect errors; got: {stderr}"
    );
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before local branch-name validation; got: {stderr}"
    );
}

#[test]
fn branch_create_reserved_meta_errors_without_connecting() {
    let out = trogon_atlas(&["branch", "create", "meta"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "reserved branch name must fail: {stderr}"
    );
    assert!(
        stderr.contains("reserved"),
        "local reserved-name validation must win over connect errors; got: {stderr}"
    );
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before local reserved-name validation; got: {stderr}"
    );
}

#[test]
fn owned_branch_names_pass_local_validation() {
    for args in [
        ["branch", "create", "@acme:draft"],
        ["branch", "diff", "@acme:draft"],
        ["branch", "merge", "@acme:team/draft"],
        ["branch", "update", "@acme:draft"],
        ["branch", "delete", "@acme:draft"],
    ] {
        let out = trogon_atlas(&args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("connecting to"),
            "the server accepts this name, so {args:?} must reach it; got: {stderr}"
        );
    }
}

#[test]
fn malformed_owned_branch_names_error_without_connecting() {
    for name in ["@acme", "@:draft", "@acme:", "@acme:a/b/c", "@acme:meta"] {
        let out = trogon_atlas(&["branch", "merge", name]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(5), "{name}: {stderr}");
        assert!(!stderr.contains("connecting to"), "{name}: {stderr}");
    }
}

#[test]
fn merge_invalid_approval_claim_errors_without_connecting() {
    let too_long = "x".repeat(1025);
    for (flag, value, expected) in [
        ("--approve", "   ", "digest"),
        ("--approve", "not-a-digest", "digest"),
        ("--bypass-approval", "   ", "needs a reason"),
        ("--bypass-approval", too_long.as_str(), "exceeds 1024 bytes"),
    ] {
        let out = trogon_atlas(&["branch", "merge", "any-branch", flag, value]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(5), "{flag}: {stderr}");
        assert!(
            stderr.contains(expected),
            "local claim validation must win over connect errors; {flag} got: {stderr}"
        );
        assert!(
            !stderr.contains("connecting to"),
            "must not attempt gRPC connect before local claim validation; {flag} got: {stderr}"
        );
    }
}

#[test]
fn merge_bypass_reason_at_the_limit_passes_local_validation() {
    let padded = format!(" {} ", "x".repeat(1024));
    let out = trogon_atlas(&[
        "branch",
        "merge",
        "any-branch",
        "--bypass-approval",
        &padded,
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("connecting to"),
        "surrounding spaces must not count towards the limit; got: {stderr}"
    );
}

#[test]
fn export_empty_namespace_errors_without_connecting() {
    let out = trogon_atlas(&[
        "export",
        "--namespace",
        "",
        "-o",
        "/tmp/trogon-atlas-export-empty-ns",
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "empty export namespace must fail: {stderr}"
    );
    assert!(
        stderr.contains("namespace") && stderr.contains("empty"),
        "local namespace validation must win over connect errors; got: {stderr}"
    );
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before local namespace validation; got: {stderr}"
    );
}

#[test]
fn apply_missing_manifest_errors_without_connecting() {
    let missing = std::env::temp_dir().join(format!(
        "trogon-atlas-missing-manifest-{}.yaml",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    // Do not create the file: apply must report the read error locally.
    let path = missing.to_str().unwrap();
    let out = trogon_atlas(&["apply", "-f", path]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "apply of a missing file must fail: {stderr}"
    );
    assert!(
        stderr.contains("reading")
            || stderr.contains("No such file")
            || stderr.contains("not found"),
        "missing-manifest error must surface; got: {stderr}"
    );
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before local path validation; got: {stderr}"
    );
}

#[test]
fn validate_malformed_model_address_errors_without_connecting() {
    let out = trogon_atlas(&["validate", "no-slash"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(5), "{stderr}");
    assert!(
        !stderr.contains("connecting to"),
        "must not attempt gRPC connect before parsing the address; got: {stderr}"
    );
}
