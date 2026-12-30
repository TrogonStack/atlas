#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{fs, path::Path, process::Command, sync::Arc};

use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_core::specification::content_digest;
use trogon_atlas_proto::atlas_service_server::AtlasServiceServer;
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

pub(crate) const LAYOUT: &str = "version: 1
log: platform
namespace: decisions
directory: src/adrs
states: {accepted: [Approved]}
";

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service = AtlasServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(AtlasServiceServer::new(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

struct Atlas {
    endpoint: String,
    repository: tempfile::TempDir,
}

impl Atlas {
    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
            .args(["--endpoint", &self.endpoint])
            .args(args)
            .current_dir(self.repository.path())
            .output()
            .unwrap()
    }

    fn apply(&self, branch: Option<&str>, manifests: &[Value]) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("records.yaml");
        let stream: Vec<String> = manifests.iter().map(Value::to_string).collect();
        fs::write(&path, stream.join("\n---\n")).unwrap();
        let mut args = vec!["apply", "-f", path.to_str().unwrap()];
        if let Some(branch) = branch {
            args.extend(["--branch", branch]);
        }
        let out = self.run(&args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Exit code of `adr render`, and its report or its error.
    fn render(&self, extra: &[&str]) -> (i32, Value) {
        let mut args = vec!["--format", "json", "adr", "render", "--layout", "adr.yaml"];
        args.extend_from_slice(extra);
        let out = self.run(&args);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| {
            panic!("{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        });
        let shown = report.get("data").filter(|data| !data.is_null());
        (out.status.code().unwrap(), shown.unwrap_or(&report).clone())
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.repository.path().join("src/adrs/0007").join(path)).unwrap()
    }
}

pub(crate) fn exact(namespace: &str, slug: &str, version: u64) -> Value {
    json!({"id": {"namespace": namespace, "slug": slug, "version": version.to_string()}})
}

fn subjects() -> Value {
    json!([{"subject": {"entity": {
        "kind": "event",
        "id": {"namespace": "decisions", "slug": "receipt", "version": "1"},
    }}}])
}

pub(crate) fn event() -> Value {
    json!({
        "apiVersion": "eventmodel.atlas.trogonstack.com/v1alpha1",
        "kind": "Event",
        "metadata": {"namespace": "decisions", "name": "receipt"},
        "spec": {"title": "Receipt"},
    })
}

/// A file kept in another namespace than the record that lists it.
pub(crate) fn notes(content: &str) -> Value {
    json!({
        "apiVersion": "decision.atlas.trogonstack.com/v1alpha1",
        "kind": "Document",
        "metadata": {"namespace": "research", "name": "notes"},
        "spec": {
            "title": {"value": "Notes"},
            "subjects": subjects(),
            "retained": {
                "mediaType": {"value": "text/markdown"},
                "content": content,
                "digest": {"sha256": content_digest(content).sha256},
            },
            "metadata": [{
                "@type": "type.googleapis.com/trogonatlas.annotation.v1alpha1.CodeRefAnnotation",
                "repo": "adr",
                "path": "src/adrs/0007/references/notes.md",
            }],
        },
    })
}

pub(crate) fn text(version: u64, content: &str) -> Value {
    json!({
        "apiVersion": "decision.atlas.trogonstack.com/v1alpha1",
        "kind": "Document",
        "metadata": {"namespace": "decisions", "name": "queues", "version": version},
        "spec": {
            "title": {"value": "Use queues"},
            "subjects": subjects(),
            "retained": {
                "mediaType": {"value": "text/markdown"},
                "content": content,
                "digest": {"sha256": content_digest(content).sha256},
            },
            "relatedContent": [{
                "document": {"document": exact("research", "notes", 1)},
                "role": "RELATED_CONTENT_ROLE_ATTACHMENT",
            }],
        },
    })
}

pub(crate) fn record(version: u64, content: &str, extra: &Value) -> Value {
    const OPTION: &str = "6f0f7f0e-5d5b-4a53-9b0e-0f6a3f0c8a11";
    let mut spec = json!({
        "title": {"value": "Use queues"},
        "subjects": subjects(),
        "status": "DECISION_STATUS_ACCEPTED",
        "decidedOn": {"value": format!("2026-0{version}-03")},
        "context": {"value": "Work arrives in bursts."},
        "rationale": {"value": "A queue absorbs them."},
        "options": [{
            "optionId": {"value": OPTION},
            "title": {"value": "Queue"},
            "description": {"value": "Send work through a queue."},
        }],
        "selectedOption": {"value": OPTION},
        "consequences": [{"kind": "KIND_COST", "text": {"value": "One more system."}}],
        "documents": [{"document": {"document": exact("decisions", "queues", version)}}],
        "metadata": [{
            "@type": "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation",
            "log": {"value": "platform"},
            "recordId": {"value": "0007"},
            "source": {
                "document": exact("decisions", "queues", version),
                "digest": {"value": content_digest(content).sha256},
            },
        }],
    });
    spec.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    json!({
        "apiVersion": "decision.atlas.trogonstack.com/v1alpha1",
        "kind": "Decision",
        "metadata": {"namespace": "decisions", "name": "queues", "version": version},
        "spec": spec,
    })
}

async fn atlas_with_one_record() -> Atlas {
    let atlas = Atlas {
        endpoint: start_server().await,
        repository: tempfile::tempdir().unwrap(),
    };
    fs::write(atlas.repository.path().join("adr.yaml"), LAYOUT).unwrap();
    let first = "# Use queues\n";
    atlas.apply(
        None,
        &[
            event(),
            notes("Measured twice.\n"),
            text(1, first),
            record(1, first, &json!({})),
        ],
    );
    atlas
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repository_follows_the_log_and_a_hand_edit_is_caught() {
    let atlas = atlas_with_one_record().await;

    let (code, report) = atlas.render(&["--check"]);
    assert_eq!((code, &report["matches"]), (1, &json!(false)));
    assert!(!atlas.repository.path().join("src").exists());

    let (code, report) = atlas.render(&[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["files"].as_array().unwrap().len(), 2);
    assert_eq!(atlas.read("references/notes.md"), "Measured twice.\n");
    assert!(atlas.read("README.md").contains("\nstate: Approved\n"));

    let (code, report) = atlas.render(&["--check"]);
    assert_eq!((code, &report["files"]), (0, &json!([])));

    let readme = Path::new("src/adrs/0007/README.md");
    fs::write(atlas.repository.path().join(readme), "Edited by hand").unwrap();
    let (code, report) = atlas.render(&["--check"]);
    assert_eq!(code, 1);
    assert_eq!(
        report["files"],
        json!([{"path": readme, "outcome": "differs"}])
    );
    let out = atlas.run(&["adr", "render", "--layout", "adr.yaml", "--check"]);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "differs from Atlas: src/adrs/0007/README.md\n1 record, and the files do not match Atlas\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_revision_renders_from_its_branch_only() {
    let atlas = atlas_with_one_record().await;
    let first = "# Use queues\n";
    let second = "# Use queues\n\nRetry twice.\n";
    assert!(atlas.run(&["branch", "create", "retry"]).status.success());
    atlas.apply(
        Some("retry"),
        &[
            text(2, second),
            record(
                1,
                first,
                &json!({
                    "status": "DECISION_STATUS_SUPERSEDED",
                    "replacedBy": {"decision": exact("decisions", "queues", 2)},
                }),
            ),
            record(2, second, &json!({"doc": "Added a retry."})),
        ],
    );

    assert_eq!(atlas.render(&["--branch", "retry"]).0, 0);
    let draft = atlas.read("README.md");
    assert!(draft.contains("\nrevision: 2\n"), "{draft}");
    assert!(
        draft.ends_with(
            "## Revisions\n\n- **Revision 2** (2026-02-03): Added a retry.\n- **Revision 1** (2026-01-03)\n"
        ),
        "{draft}"
    );
    assert_eq!(atlas.render(&["--check"]).0, 1, "baseline has revision 1");

    assert!(atlas.run(&["branch", "merge", "retry"]).status.success());
    let (code, report) = atlas.render(&["--check"]);
    assert_eq!(code, 0, "what was reviewed is what landed: {report}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_layout_that_matches_no_record_never_reads_as_a_match() {
    let atlas = atlas_with_one_record().await;
    let layout = LAYOUT.replace("log: platform", "log: elsewhere");
    fs::write(atlas.repository.path().join("adr.yaml"), layout).unwrap();
    let out = atlas.run(&["adr", "render", "--layout", "adr.yaml", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(5), "{stderr}");
    assert!(stderr.contains("has no records"), "{stderr}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_log_larger_than_one_default_message_is_read() {
    let atlas = atlas_with_one_record().await;
    let largest = "x".repeat(256 * 1024);
    let files: Vec<Value> = (0..16)
        .map(|index| {
            let mut file = notes(&largest);
            file["metadata"]["namespace"] = json!("decisions");
            file["metadata"]["name"] = json!(format!("notes-{index}"));
            file
        })
        .collect();
    for some in files.chunks(8) {
        atlas.apply(None, some);
    }
    let (code, report) = atlas.render(&[]);
    assert_eq!(code, 0, "{report}");
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_used_is_refused_before_atlas_is_asked() {
    let outside = tempfile::tempdir().unwrap();
    for expected in ["symbolic link", "is not a directory"] {
        let atlas = Atlas {
            endpoint: "http://127.0.0.1:1".to_string(),
            repository: tempfile::tempdir().unwrap(),
        };
        fs::write(atlas.repository.path().join("adr.yaml"), LAYOUT).unwrap();
        let src = atlas.repository.path().join("src");
        if expected == "symbolic link" {
            std::os::unix::fs::symlink(outside.path(), src).unwrap();
        } else {
            fs::write(src, "").unwrap();
        }
        let out = atlas.run(&["adr", "render", "--layout", "adr.yaml"]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(5), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
    }
}
