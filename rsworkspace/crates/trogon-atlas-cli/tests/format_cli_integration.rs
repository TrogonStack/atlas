#![allow(clippy::unwrap_used, clippy::expect_used)]

// `--format json` (and its TROGON_ATLAS_FORMAT env equivalent) must make stdout
// carry exactly one CommandOutcome document, schema trogon-atlas.result.v1, with
// every other line of output (progress, diagnostics) moved to stderr.
// Spawns the compiled trogon-atlas binary, the same way branch_cli_integration.rs
// and fmt_integration.rs do.

use std::{process::Command, sync::Arc};

use serde_json::Value;
use tokio::net::TcpListener;
use trogon_atlas_proto::event_model_service_server::EventModelServiceServer;
use trogon_atlas_server::{metrics::ServerMetrics, service::EventModelServiceImpl};

#[test]
fn explore_vocabularies_rejects_oversized_inputs_before_connecting() {
    let description = "é".repeat(8192) + "a";
    for (flags, message) in [
        (
            vec!["--description", description.as_str()],
            "16384 UTF-8 bytes",
        ),
        (
            ["--select", "schema:Person"].repeat(257),
            "at most 256 selected_terms",
        ),
    ] {
        let mut args = vec![
            "--endpoint",
            "http://127.0.0.1:1",
            "--format",
            "json",
            "explore-vocabularies",
        ];
        args.extend(flags);
        let output = trogon_atlas(&args);
        assert!(!output.status.success());
        assert!(output.stdout.contains(message), "{}", output.stdout);
    }
}

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let svc = EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    let grpc = EventModelServiceServer::new(svc);
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

#[derive(Debug)]
struct TrogonAtlasOutput {
    status: std::process::ExitStatus,
    stdout: String,
    stderr: String,
}

fn trogon_atlas(args: &[&str]) -> TrogonAtlasOutput {
    let output = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
        .args(args)
        .output()
        .expect("trogon-atlas must spawn");
    TrogonAtlasOutput {
        status: output.status,
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn trogon_atlas_env(env: &[(&str, &str)], args: &[&str]) -> TrogonAtlasOutput {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"));
    cmd.args(args);
    for (key, value) in env {
        cmd.env(key, value);
    }
    let output = cmd.output().expect("trogon-atlas must spawn");
    TrogonAtlasOutput {
        status: output.status,
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Stdout must be exactly one line: a caller must never have to skip blank
/// lines or concatenate multiple JSON values to get the outcome.
fn one_outcome_line(stdout: &str) -> Value {
    let mut lines = stdout.lines();
    let first = lines.next().unwrap_or_else(|| panic!("empty stdout"));
    assert!(
        lines.next().is_none(),
        "expected exactly one stdout line, got: {stdout:?}"
    );
    serde_json::from_str(first).unwrap_or_else(|e| panic!("{first}: not valid JSON: {e}"))
}

#[test]
fn schema_format_json_prints_exactly_one_outcome_document() {
    let out = trogon_atlas(&["--format", "json", "schema"]);
    assert!(out.status.success(), "{out:?}");
    let value = one_outcome_line(&out.stdout);
    assert_eq!(value["schema"], "trogon-atlas.result.v1");
    assert_eq!(value["ok"], true);
    assert!(value.get("data").is_some_and(Value::is_object));
    assert!(value.get("failure").is_none());
}

#[test]
fn trogon_atlas_format_env_var_selects_json_the_same_as_the_flag() {
    let out = trogon_atlas_env(&[("TROGON_ATLAS_FORMAT", "json")], &["schema"]);
    assert!(out.status.success(), "{out:?}");
    let value = one_outcome_line(&out.stdout);
    assert_eq!(value["schema"], "trogon-atlas.result.v1");
}

#[test]
fn text_format_is_still_the_default_and_is_not_a_json_document() {
    let out = trogon_atlas(&["schema"]);
    assert!(out.status.success(), "{out:?}");
    // The default `text` mode pretty-prints the schema itself to stdout, not
    // a CommandOutcome envelope around it.
    assert!(
        serde_json::from_str::<Value>(&out.stdout).is_ok_and(|v| v.get("schema").is_none()),
        "{}",
        out.stdout
    );
}

const NON_CANONICAL_EVENT: &str = "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {namespace: shop, name: order.placed}\nspec: {title: Order placed}\n";

#[test]
fn fmt_format_json_carries_the_canonical_text_in_data_not_on_raw_stdout() {
    let dir = tempfile::Builder::new()
        .prefix("trogon-atlas-format-test-")
        .tempdir()
        .unwrap();
    let path = dir.path().join("event.yaml");
    std::fs::write(&path, NON_CANONICAL_EVENT).unwrap();

    let out = trogon_atlas(&["--format", "json", "fmt", path.to_str().unwrap()]);
    assert!(out.status.success(), "{out:?}");
    let value = one_outcome_line(&out.stdout);
    let canonical = value["data"]["canonical"]
        .as_str()
        .unwrap_or_else(|| panic!("{value}"));
    assert!(canonical.starts_with("apiVersion:"), "{canonical}");
    assert!(canonical.contains("namespace: shop"), "{canonical}");

    // Nothing was written: stdout mode never writes, format or no format.
    let unchanged = std::fs::read_to_string(&path).unwrap();
    assert_eq!(unchanged, NON_CANONICAL_EVENT);
}

#[test]
fn export_format_json_reports_a_local_validation_failure_as_a_failed_outcome() {
    let dir = tempfile::Builder::new()
        .prefix("trogon-atlas-format-export-test-")
        .tempdir()
        .unwrap();
    let out = trogon_atlas(&[
        "--format",
        "json",
        "export",
        "--namespace",
        "",
        "-o",
        dir.path().to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(
        out.stderr, "",
        "json format must route the failure through stdout, not stderr"
    );
    let value = one_outcome_line(&out.stdout);
    assert_eq!(value["schema"], "trogon-atlas.result.v1");
    assert_eq!(value["ok"], false);
    assert!(value.get("data").is_none());
    assert!(
        value["failure"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("namespace must not be empty"),
        "{value}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn branch_list_format_json_reports_a_structured_empty_list() {
    let endpoint = start_server().await;
    let out = trogon_atlas(&[
        "--endpoint",
        &endpoint,
        "--format",
        "json",
        "branch",
        "list",
    ]);
    assert!(out.status.success(), "{out:?}");
    let value = one_outcome_line(&out.stdout);
    assert_eq!(value["ok"], true);
    assert_eq!(value["data"]["branches"], serde_json::json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explore_vocabularies_formats_the_filtered_catalog_and_cross_vocabulary_selection() {
    let endpoint = start_server().await;
    let out = trogon_atlas(&[
        "--endpoint",
        &endpoint,
        "--format",
        "json",
        "explore-vocabularies",
        "--sample",
        "ferry-dispatch",
        "--description",
        "The ferry's location is within the harbor boundary.",
        "--vocabulary",
        "geo",
        "--matches-only",
        "--catalog-order",
        "--concept",
        "Location",
        "--select",
        "schema:Place",
        "--select",
        "geo:sfWithin",
    ]);
    assert!(out.status.success(), "{out:?}");
    let value = one_outcome_line(&out.stdout);
    assert_eq!(value["ok"], true);
    let report = &value["data"];
    let vocabularies = report["vocabularies"].as_array().unwrap();
    assert_eq!(vocabularies.len(), 1);
    assert_eq!(vocabularies[0]["prefix"], "geo");
    let term_ids: Vec<_> = vocabularies[0]["terms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|term| term["id"].as_str().unwrap())
        .collect();
    assert_eq!(term_ids, ["geo:Geometry", "geo:asWKT", "geo:sfWithin"]);
    assert_eq!(report["vocabularyScores"].as_array().unwrap().len(), 12);
    assert!(report["vocabularyScores"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["matchedTerms"] == 0));
    assert_eq!(
        report["ideaReports"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["idea"] == "Where")
            .unwrap()["suggestedTerm"],
        "geo:hasGeometry"
    );
    let basket: Value = serde_json::from_str(report["basketJson"].as_str().unwrap()).unwrap();
    assert_eq!(
        basket["description"],
        "The ferry's location is within the harbor boundary."
    );
    assert_eq!(basket["domain"], "ferry-dispatch");
    assert_eq!(basket["terms"][0]["id"], "schema:Place");
    assert_eq!(basket["terms"][1]["id"], "geo:sfWithin");

    let text = trogon_atlas(&[
        "--endpoint",
        &endpoint,
        "explore-vocabularies",
        "--vocabulary",
        "schema",
        "--description",
        "zzzzzz",
    ]);
    assert!(text.status.success(), "{text:?}");
    assert!(text.stdout.contains("No terms matched the description."));
    assert!(text.stdout.contains("schema:Person [class]"));
    assert!(text.stdout.contains("https://schema.org/Person"));
    assert!(text.stdout.contains("Other modeling ideas"));
    assert!(text.stdout.contains("@prefix schema:"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explore_vocabularies_shows_related_targets_even_when_the_open_vocabulary_has_no_matches() {
    let endpoint = start_server().await;
    let run = |format: &str, description: &str| {
        let out = trogon_atlas(&[
            "--endpoint",
            &endpoint,
            "--format",
            format,
            "explore-vocabularies",
            "--vocabulary",
            "odrl",
            "--matches-only",
            "--description",
            description,
        ]);
        assert!(out.status.success(), "{out:?}");
        out.stdout
    };
    let json = one_outcome_line(&run("json", "dcterms:license"));
    let report = &json["data"];
    let [odrl] = report["vocabularies"].as_array().unwrap().as_slice() else {
        panic!("expected just the ODRL profile");
    };
    assert_eq!(odrl["prefix"], "odrl");
    assert_eq!(odrl["terms"], serde_json::json!([]));
    let text = run("text", "dcterms:license");
    let (_, related) = text.split_once("Also consider\n").unwrap();
    for (prefix, kind, label, matched) in [
        ("dcterms", "overlap", "Overlaps with", 1),
        ("schema", "overlap", "Overlaps with", 0),
        ("foaf", "complement", "Works alongside", 0),
    ] {
        let link = odrl["relatedVocabularies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["prefix"] == prefix)
            .unwrap();
        assert_eq!(link["relation"], kind);
        let reason = link["reason"].as_str().unwrap();
        assert_ne!(reason, "");
        let target = report["vocabularyScores"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["prefix"] == prefix)
            .unwrap();
        assert_eq!(target["matchedTerms"], matched);
        let name = target["name"].as_str().unwrap();
        let total = target["totalTerms"].as_u64().unwrap();
        assert!(related.contains(&format!(
            "{label}  {name} ({prefix})  {matched} of {total} terms matched\n    {reason}"
        )));
    }
    let browse = run("text", " ");
    assert!(browse.contains("Vocabulary catalog\n"));
    assert!(browse.contains("Also consider\n"));
    assert!(!browse.contains("terms matched"));
}
