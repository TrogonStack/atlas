//! Every integration test of this crate, built as one test binary.
//!
//! Each module below was once its own test target. Linking one binary per
//! file cost most of the build, so `autotests` is off for this crate and a
//! new file under `tests/` runs only once it is declared here.
//! `every_test_file_is_declared` fails when one is missing.

mod support;

mod agent_metadata_mcp_integration;
mod attested_export_mcp_integration;
mod business_data_mcp;
mod channel_messages_mcp;
mod command_parity_mcp_integration;
mod decision_document_mcp_integration;
mod decision_log_mcp_integration;
mod delete_report_mcp_integration;
mod design_topology_mcp_integration;
mod document_binary_mcp_integration;
mod enumeration_mcp_integration;
mod glossary_lean_reader_metadata;
mod glossary_mcp_integration;
mod glossary_prompt;
mod glossary_scope_mcp_integration;
mod human_interaction_mcp;
mod impact_mcp_integration;
mod mcp_integration;
mod message_claims_mcp_authenticated;
mod mixed_version_mcp;
mod mutation_scope_mcp_integration;
mod operation_id_mcp_integration;
mod plan_decision_records_mcp_integration;
mod protection_mcp_integration;
mod resource_association_mcp_integration;
mod source_mcp_integration;
mod system_group_mcp_integration;
mod term_domain_mcp_integration;
mod term_property_bindings_mcp_integration;
mod tool_lifecycle_integration;
mod tool_surface_gap_coverage;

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
