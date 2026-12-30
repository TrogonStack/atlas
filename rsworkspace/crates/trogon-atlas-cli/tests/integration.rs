//! Every integration test of this crate, built as one test binary.
//!
//! Each module below was once its own test target. Linking one binary per
//! file cost most of the build, so `autotests` is off for this crate and a
//! new file under `tests/` runs only once it is declared here.
//! `every_test_file_is_declared` fails when one is missing.

mod adr_land_cli_integration;
mod adr_plan_cli_integration;
mod adr_render_cli_integration;
mod agent_metadata_cli_integration;
mod apply_integration;
mod approval_cli_integration;
mod architectural_relationship_cli_integration;
mod artifact_local_validation;
mod artifact_roundtrip;
mod association_cli_integration;
mod attested_cli_integration;
mod backing_report_cli_integration;
mod branch_cli_integration;
mod business_data_cli;
mod channel_messages_cli;
mod communication_cli_integration;
mod data_product_cli_integration;
mod data_product_cli_validation;
mod decision_document_cli_integration;
mod decision_log_cli_integration;
mod design_topology_cli_integration;
mod document_binary_cli_integration;
mod enumeration_cli_integration;
mod export_cli_integration;
mod fmt_integration;
mod format_cli_integration;
mod glossary_cli_integration;
mod glossary_customer_language_cli_integration;
mod glossary_history_cli_integration;
mod glossary_lean_readers_cli_mcp_integration;
mod historical_native_compat;
mod human_interaction_cli;
mod impact_cli_integration;
mod local_validation_before_connect;
mod message_claims_cli_integration;
mod mixed_version_cli;
mod operation_cli_integration;
#[cfg(unix)]
mod pr_artifact_cli;
mod protection_cli_integration;
mod prune_cli_integration;
mod resource_association_cli_integration;
mod responsibility_cli_integration;
mod secret_help_output;
mod source_cli_integration;
mod system_group_cli_integration;
mod term_domain_cli_integration;
mod validate_cli_integration;
mod views_cli_integration;
mod walk_scenarios_cli;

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
