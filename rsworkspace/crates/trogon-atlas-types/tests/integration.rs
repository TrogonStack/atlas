//! Every integration test of this crate, built as one test binary.
//!
//! Each module below was once its own test target. Linking one binary per
//! file cost most of the build, so `autotests` is off for this crate and a
//! new file under `tests/` runs only once it is declared here.
//! `every_test_file_is_declared` fails when one is missing.

mod compat;
mod compile;
mod pools;

#[test]
#[allow(clippy::expect_used)]
fn every_test_file_is_declared() {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let declared = include_str!("integration.rs");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&tests).expect("tests directory is readable") {
        let path = entry.expect("tests directory entry is readable").path();
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let module = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("test file names are UTF-8");
        if module != "integration" && !declared.contains(&format!("\nmod {module};\n")) {
            missing.push(module.to_owned());
        }
    }
    assert!(
        missing.is_empty(),
        "declare these test modules in tests/integration.rs: {missing:?}"
    );
}
