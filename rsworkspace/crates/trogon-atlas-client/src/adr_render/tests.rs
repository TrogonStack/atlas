#![allow(clippy::unwrap_used)]

use std::{fs, path::Path};

use serde_json::{json, Value};
use trogon_atlas_core::{
    entity_content_hash,
    landing::landing_digest,
    refs::{entity_id, entity_kind},
    specification::content_digest,
};
use trogon_atlas_proto as pb;

use super::*;
use crate::manifest;

const LAYOUT: &str = r"
version: 1
log: platform
namespace: decisions
directory: src/adrs
revision_url: https://example.com/tree/adr-{record_id}-r{revision}/src/adrs/{record_id}
states:
  proposed: [Reviewing, Draft]
  accepted: [Approved]
  superseded: [Replaced]
tag_fields: [category]
";
const BODY: &str = "# Use queues\n\nSend work through a queue.\n";

fn layout() -> Layout {
    Layout::parse(LAYOUT).unwrap()
}

fn exact(slug: &str, version: u64) -> Value {
    json!({"id": {"namespace": "decisions", "slug": slug, "version": version.to_string()}})
}

fn document(slug: &str, version: u64, body: &Value, path: Option<&str>) -> Value {
    let mut spec = json!({"title": {"value": slug}});
    spec.as_object_mut()
        .unwrap()
        .extend(body.as_object().unwrap().clone());
    if let Some(path) = path {
        spec["metadata"] = json!([{
            "@type": "type.googleapis.com/trogonatlas.annotation.v1alpha1.CodeRefAnnotation",
            "repo": "adr",
            "path": path,
        }]);
    }
    json!({
        "apiVersion": "decision.atlas.trogonstack.com/v1alpha1",
        "kind": "Document",
        "metadata": {"namespace": "decisions", "name": slug, "version": version},
        "spec": spec,
    })
}

fn text(content: &str) -> Value {
    json!({"retained": {
        "mediaType": {"value": "text/markdown"},
        "content": content,
        "digest": {"sha256": content_digest(content).sha256},
    }})
}

fn text_with_files(content: &str, files: &[&str]) -> Value {
    let mut body = text(content);
    body["relatedContent"] = files
        .iter()
        .map(|slug| {
            json!({
                "document": {"document": exact(slug, 1)},
                "role": "RELATED_CONTENT_ROLE_ATTACHMENT",
            })
        })
        .collect();
    body
}

/// The bytes `\0img`.
fn image() -> Value {
    json!({"retainedContent": {
        "mediaType": {"value": "image/png"},
        "content": "AGltZw==",
        "digest": {"sha256": "0".repeat(64)},
    }})
}

fn decision(slug: &str, record_id: &str, version: u64, extra: &Value) -> Value {
    let mut spec = json!({
        "title": {"value": "Use queues"},
        "status": "DECISION_STATUS_ACCEPTED",
        "authoredOn": {"value": "2026-01-02"},
        "decidedOn": {"value": format!("2026-0{version}-03")},
        "decisionMakers": [
            {"person": exact("ada", 1)},
            {"team": exact("platform-team", 1)},
        ],
        "metadata": [
            {
                "@type": "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation",
                "log": {"value": "platform"},
                "recordId": {"value": record_id},
                "source": {
                    "document": exact(slug, version),
                    "digest": {"value": content_digest(BODY).sha256},
                },
            },
            {
                "@type": "type.googleapis.com/trogonatlas.annotation.v1alpha1.TagAnnotation",
                "tags": ["messaging", "category:Platform", "c++"],
            },
        ],
    });
    spec.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    json!({
        "apiVersion": "decision.atlas.trogonstack.com/v1alpha1",
        "kind": "Decision",
        "metadata": {"namespace": "decisions", "name": slug, "version": version},
        "spec": spec,
    })
}

/// Pin every record to the text it names, the way an author would.
fn pinned(manifests: &[Value]) -> Vec<Value> {
    let mut manifests = manifests.to_vec();
    let digests: Vec<(Value, Value)> = manifests
        .iter()
        .filter_map(|doc| {
            let digest = doc["spec"]["retained"]["digest"]["sha256"].as_str()?;
            let id = exact(
                doc["metadata"]["name"].as_str()?,
                doc["metadata"]["version"].as_u64()?,
            );
            Some((id, json!(digest)))
        })
        .collect();
    for record in manifests.iter_mut().filter(|doc| doc["kind"] == "Decision") {
        let source = &mut record["spec"]["metadata"][0]["source"];
        if let Some((_, digest)) = digests.iter().find(|(id, _)| *id == source["document"]) {
            source["digest"]["value"] = digest.clone();
        }
    }
    manifests
}

fn catalog(manifests: &[Value]) -> Catalog {
    unpinned_catalog(&pinned(manifests))
}

fn unpinned_catalog(manifests: &[Value]) -> Catalog {
    Catalog::from_entities(entities(manifests))
}

fn entities(manifests: &[Value]) -> Vec<pb::Entity> {
    let stream = manifests
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n---\n");
    let loaded = manifest::parse_str(&stream, "test").unwrap();
    loaded.into_iter().map(|loaded| loaded.entity).collect()
}

fn one_record() -> Vec<Value> {
    vec![
        document("queues", 1, &text(BODY), None),
        decision("queues", "0007", 1, &json!({})),
    ]
}

fn readme(record: &RenderedRecord) -> &str {
    std::str::from_utf8(&record.files[&RecordPath::readme()]).unwrap()
}

fn problem(manifests: &[Value]) -> String {
    render_log(&layout(), &catalog(manifests))
        .unwrap_err()
        .to_string()
}

#[test]
fn a_first_revision_is_front_matter_and_the_unchanged_text() {
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].record_id, "0007");
    assert_eq!(
        readme(&records[0]),
        "---
# Generated from Atlas. Change this ADR in Atlas, not in this file.
id: '0007'
title: Use queues
revision: 1
state: Approved
created: 2026-01-02
decided: 2026-01-03
deciders: [ada, platform-team]
tags: [messaging, 'c++']
category: Platform
---

# Use queues

Send work through a queue.
"
    );
}

#[test]
fn later_revisions_say_what_changed_and_link_the_older_ones() {
    let manifests = [
        document("queues", 1, &text(BODY), None),
        document("queues", 2, &text("# Use queues\n\nRetry twice.\n"), None),
        document("queues", 3, &text("# Use queues\n\nRetry thrice.\n"), None),
        decision("queues", "0007", 1, &json!({})),
        decision("queues", "0007", 2, &json!({"doc": "Added a retry."})),
        decision(
            "queues",
            "0007",
            3,
            &json!({
                "doc": "Raised the retry limit in rule 2, because two attempts\nwere not enough during\nthe last failover.",
            }),
        ),
    ];
    let records = render_log(&layout(), &catalog(&manifests)).unwrap();
    let readme = readme(&records[0]);
    assert!(readme.contains("\nrevision: 3\n"), "{readme}");
    assert!(
        readme.ends_with(
            "
Retry thrice.

## Revisions

- **Revision 3** (2026-03-03): Raised the retry limit in rule 2, because two
  attempts were not enough during the last failover.
- **[Revision 2](https://example.com/tree/adr-0007-r2/src/adrs/0007)**
  (2026-02-03): Added a retry.
- **[Revision 1](https://example.com/tree/adr-0007-r1/src/adrs/0007)**
  (2026-01-03)
"
        ),
        "{readme}"
    );
}

#[test]
fn a_later_revision_must_say_what_changed() {
    let error = problem(&[
        document("queues", 1, &text(BODY), None),
        document("queues", 2, &text(BODY), None),
        decision("queues", "0007", 1, &json!({})),
        decision("queues", "0007", 2, &json!({})),
    ]);
    assert!(
        error.contains("revision 2 does not say what changed"),
        "{error}"
    );
}

#[test]
fn a_missing_date_is_unknown_and_never_guessed() {
    let mut old = decision("queues", "0007", 1, &json!({}));
    old["spec"].as_object_mut().unwrap().remove("decidedOn");
    let records = render_log(
        &layout(),
        &catalog(&[
            document("queues", 1, &text(BODY), None),
            document("queues", 2, &text(BODY), None),
            old,
            decision("queues", "0007", 2, &json!({"doc": "Added a retry."})),
        ]),
    )
    .unwrap();
    let unwrapped = readme(&records[0]).replace("\n  ", " ");
    assert!(unwrapped.ends_with(" (date unknown)\n"), "{unwrapped}");
}

#[test]
fn attached_files_keep_their_bytes_and_their_place() {
    let records = render_log(
        &layout(),
        &catalog(&[
            document(
                "queues",
                1,
                &text_with_files(BODY, &["flow", "notes"]),
                None,
            ),
            document(
                "flow",
                1,
                &image(),
                Some("src/adrs/0007/assets/v1/flow.png"),
            ),
            document(
                "notes",
                1,
                &text("Notes, no newline"),
                Some("src/adrs/0007/references/notes.md"),
            ),
            decision("queues", "0007", 1, &json!({})),
        ]),
    )
    .unwrap();
    let files: Vec<(&str, &[u8])> = records[0]
        .files
        .iter()
        .skip(1)
        .map(|(path, content)| (path.as_str(), content.as_slice()))
        .collect();
    assert_eq!(
        files,
        [
            ("assets/v1/flow.png", b"\0img".as_slice()),
            ("references/notes.md", b"Notes, no newline".as_slice()),
        ]
    );
}

#[test]
fn a_file_that_cannot_be_placed_safely_is_refused() {
    for (path, expected) in [
        (None, "no CodeRefAnnotation gives it a path"),
        (
            Some("src/adrs/0008/assets/flow.png"),
            "no CodeRefAnnotation gives it a path",
        ),
        (
            Some("src/adrs/00071/assets/flow.png"),
            "no CodeRefAnnotation gives it a path",
        ),
        (Some("src/adrs/0007/README.md"), "is not a file under"),
        (Some("src/adrs/0007/assets"), "is not a file under"),
        (
            Some("src/adrs/0007/artifacts/flow.png"),
            "is not a file under",
        ),
        (
            Some("src/adrs/0007/../0008/README.md"),
            "is not a file under",
        ),
        (
            Some("src/adrs/0007/assets/../../../../x"),
            "is not a safe file path",
        ),
        (Some("src/adrs/0007/assets//x"), "is not a safe file path"),
        (
            Some(r"src/adrs/0007/assets/..\x"),
            "is not a safe file path",
        ),
    ] {
        let error = problem(&[
            document("queues", 1, &text_with_files(BODY, &["flow"]), None),
            document("flow", 1, &image(), path),
            decision("queues", "0007", 1, &json!({})),
        ]);
        assert!(error.contains(expected), "{path:?}: {error}");
    }
}

#[test]
fn two_files_cannot_take_the_same_place() {
    for (first, second) in [
        ("assets/flow.png", "assets/flow.png"),
        ("assets/flow.png", "assets/Flow.png"),
        ("assets/caf\u{e9}.png", "assets/cafe\u{301}.png"),
        ("assets/caf\u{e9}.png", "assets/CAFE\u{301}.png"),
        ("assets/flow", "assets/flow/one.png"),
    ] {
        let error = problem(&[
            document("queues", 1, &text_with_files(BODY, &["one", "two"]), None),
            document("one", 1, &image(), Some(&format!("src/adrs/0007/{first}"))),
            document("two", 1, &image(), Some(&format!("src/adrs/0007/{second}"))),
            decision("queues", "0007", 1, &json!({})),
        ]);
        assert!(error.contains("already takes"), "{first} {second}: {error}");
    }
}

#[test]
fn text_that_repeats_what_atlas_writes_is_refused() {
    for (content, expected) in [
        ("---\nid: 7\n---\n\n# Use queues\n", "front matter"),
        (
            "# Use queues\n\n## Revisions\n\n- One\n",
            "\"Revisions\" section",
        ),
        (
            "# Use queues\n\n## Revisions ##\n\n- One\n",
            "\"Revisions\" section",
        ),
        (
            "# Use queues\n\nRevisions\n---\n\n- One\n",
            "\"Revisions\" section",
        ),
        (
            "# Use queues\n\n```a``` and b\n\n## Revisions\n",
            "\"Revisions\" section",
        ),
        ("# Use queues\n\n```text\nexample", "still open"),
        ("# Use queues\n\n~~~~\nexample\n~~~\n", "still open"),
        ("# Use queues\n\n<!-- Draft\n", "still open"),
    ] {
        let error = problem(&[
            document("queues", 1, &text(content), None),
            decision("queues", "0007", 1, &json!({})),
        ]);
        assert!(error.contains(expected), "{error}");
    }
    let example = "# Style\n\n```md\n## Revisions\n```\n\n~~~~md\n~~~\n## Revisions\n~~~~\n";
    let records = render_log(
        &layout(),
        &catalog(&[
            document("queues", 1, &text(example), None),
            decision("queues", "0007", 1, &json!({})),
        ]),
    )
    .unwrap();
    assert!(readme(&records[0]).ends_with(example));
}

#[test]
fn every_record_that_cannot_be_rendered_is_named() {
    let error = problem(&[
        decision("queues", "0007", 1, &json!({})),
        decision("topics", "../0008", 1, &json!({})),
        document("streams", 1, &text(BODY), None),
        decision("streams", "0009", 1, &json!({})),
    ]);
    assert!(
        error.contains("decision:decisions/queues@1: its text decisions/queues@1 cannot be read")
    );
    assert!(error.contains("decision:decisions/topics@1: its identifier cannot name a folder"));
    assert!(!error.contains("streams"), "{error}");
}

#[test]
fn an_empty_log_is_an_error_and_not_a_match() {
    let other = Layout::parse(&LAYOUT.replace("log: platform", "log: elsewhere")).unwrap();
    let error = render_log(&other, &catalog(&one_record())).unwrap_err();
    assert!(error.to_string().contains("has no records"), "{error}");
}

#[test]
fn a_replaced_record_names_its_replacement() {
    let replaced = json!({
        "status": "DECISION_STATUS_SUPERSEDED",
        "replacedBy": {"decision": exact("streams", 1)},
    });
    let manifests = [
        document("queues", 1, &text(BODY), None),
        decision("queues", "0007", 1, &replaced),
        document("streams", 1, &text(BODY), None),
        decision("streams", "0009", 1, &json!({})),
    ];
    let records = render_log(&layout(), &catalog(&manifests)).unwrap();
    let readme = readme(&records[0]);
    assert!(readme.contains("\nstate: Replaced\n"), "{readme}");
    assert!(readme.contains("\nreplaced_by: '0009'\n"), "{readme}");

    let error = problem(&manifests[..2]);
    assert!(error.contains("which cannot be read"), "{error}");
}

fn replaced_by_streams() -> Vec<Value> {
    let replaced = json!({
        "status": "DECISION_STATUS_SUPERSEDED",
        "replacedBy": {"decision": exact("streams", 1)},
    });
    vec![
        document("queues", 1, &text(BODY), None),
        decision("queues", "0007", 1, &replaced),
        document("streams", 1, &text(BODY), None),
        decision("streams", "0009", 1, &json!({})),
    ]
}

#[test]
fn a_replacement_keeps_its_name_after_it_gets_a_new_revision() {
    let mut manifests = replaced_by_streams();
    manifests.push(document("streams", 2, &text(BODY), None));
    manifests.push(decision(
        "streams",
        "0009",
        2,
        &json!({"doc": "Added a retry."}),
    ));
    let records = render_log(&layout(), &catalog(&manifests)).unwrap();
    assert!(readme(&records[0]).contains("\nreplaced_by: '0009'\n"));
}

#[test]
fn a_replacement_from_another_log_is_not_named_as_if_it_were_in_this_one() {
    let mut manifests = replaced_by_streams();
    manifests[3]["spec"]["metadata"][0]["log"]["value"] = json!("elsewhere");
    let error = problem(&manifests);
    assert!(
        error.contains("replaced by decisions/streams@1, which is not a record of this log"),
        "{error}"
    );
}

#[test]
fn an_unreadable_replacement_says_so() {
    let mut entities: Vec<pb::Entity> = replaced_by_streams()
        .iter()
        .flat_map(|manifest| manifest::parse_str(&manifest.to_string(), "test").unwrap())
        .map(|loaded| loaded.entity)
        .collect();
    let Some(pb::entity::Kind::Decision(streams)) = &mut entities[3].kind else {
        panic!("a Decision");
    };
    streams.metadata[0].value = vec![0xff];
    let error = render_log(&layout(), &Catalog::from_entities(entities))
        .unwrap_err()
        .to_string();
    let queues = error
        .lines()
        .find(|line| line.contains("decisions/queues@1:"))
        .unwrap();
    assert!(
        queues.contains("the record that replaced it: its record profile cannot be read"),
        "{error}"
    );
}

#[test]
fn two_records_with_one_identifier_are_refused() {
    let mut manifests = one_record();
    manifests.push(document("streams", 1, &text(BODY), None));
    manifests.push(decision("streams", "0007", 1, &json!({})));
    let error = problem(&manifests);
    assert!(
        error.contains("decisions/streams@1: its folder 0007 collides with 0007"),
        "{error}"
    );
}

#[test]
fn identifiers_that_differ_only_in_case_are_refused() {
    let error = problem(&[
        document("queues", 1, &text(BODY), None),
        decision("queues", "ADR-A", 1, &json!({})),
        document("streams", 1, &text(BODY), None),
        decision("streams", "adr-a", 1, &json!({})),
    ]);
    assert!(
        error.contains("decisions/streams@1: its folder adr-a collides with ADR-A"),
        "{error}"
    );
}

#[test]
fn text_edited_after_it_was_approved_is_refused() {
    let mut manifests = pinned(&one_record());
    manifests[0] = document("queues", 1, &text("# Use topics\n"), None);
    let error = render_log(&layout(), &unpinned_catalog(&manifests))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("its text decisions/queues@1 changed after the record was pinned to it"),
        "{error}"
    );
}

#[test]
fn one_file_listed_through_two_anchors_is_written_once() {
    let notes = text("Notes");
    let mut body = text_with_files(BODY, &["notes", "notes"]);
    for (index, anchor) in [
        "0f6a3f0c-8a11-4a53-9b0e-6f0f7f0e5d5b",
        "1f6a3f0c-8a11-4a53-9b0e-6f0f7f0e5d5b",
    ]
    .iter()
    .enumerate()
    {
        body["relatedContent"][index]["document"] = json!({"anchor": {
            "document": exact("notes", 1),
            "ownerUid": "2f6a3f0c-8a11-4a53-9b0e-6f0f7f0e5d5b",
            "anchorId": {"value": anchor},
        }});
    }
    let records = render_log(
        &layout(),
        &catalog(&[
            document("queues", 1, &body, None),
            document(
                "notes",
                1,
                &notes,
                Some("src/adrs/0007/references/notes.md"),
            ),
            decision("queues", "0007", 1, &json!({})),
        ]),
    )
    .unwrap();
    assert_eq!(records[0].files.len(), 2);
}

#[test]
fn the_native_status_decides_and_a_label_only_refines_it() {
    use pb::DecisionStatus::{Accepted, Proposed, Withdrawn};
    let layout = layout();
    assert_eq!(layout.state(Proposed, None).unwrap(), "Reviewing");
    assert_eq!(layout.state(Proposed, Some("Draft")).unwrap(), "Draft");
    assert!(layout.state(Accepted, Some("Draft")).is_err());
    assert!(layout.state(Withdrawn, None).is_err());

    let native = Layout::parse("{version: 1, log: a, namespace: b, directory: c}").unwrap();
    assert_eq!(native.state(Accepted, Some("Adopted")).unwrap(), "accepted");
}

#[test]
fn a_layout_that_cannot_work_is_refused() {
    for (from, to) in [
        ("version: 1", "version: 2"),
        ("log: platform", "log: ' '"),
        ("directory: src/adrs", "directory: ../adrs"),
        ("directory: src/adrs", "directory: /adrs"),
        ("directory: src/adrs", "directory: src/adrs/"),
        ("https://example.com", "http://example.com"),
        ("-r{revision}", ""),
        ("-r{revision}", "-r{revision}-{branch}"),
        ("proposed: [Reviewing, Draft]", "proposed: []"),
        ("proposed:", "draft:"),
        ("[category]", "[state]"),
        ("[category]", "['a: b']"),
        ("log: platform", "log: platform\nextra: 1"),
    ] {
        assert!(LAYOUT.contains(from), "{from}");
        let text = LAYOUT.replacen(from, to, 1);
        assert!(Layout::parse(&text).is_err(), "{from} -> {to}");
    }
}

#[test]
fn front_matter_values_survive_a_yaml_reader() {
    for value in [
        "Plain title",
        "Infra, Platform, and Product",
        "Files follow GCP's roles",
        "Status: open",
        "Issue #7",
        "0007",
        "true",
        "- item",
        "Trailing ",
        "Both ' and \"",
        "'quoted' first",
        "Line\nbreak",
        "Ünïcode ✓",
        "[list]",
    ] {
        let yaml = format!(
            "one: {}\nmany: {}\n",
            markdown::scalar(value),
            markdown::list(&[value.to_string(), "b, c".to_string()])
        );
        let parsed: Value = serde_norway::from_str(&yaml).unwrap();
        assert_eq!(
            parsed,
            json!({"one": value, "many": [value, "b, c"]}),
            "{yaml}"
        );
    }
}

#[test]
fn wrapping_never_starts_a_line_that_markdown_would_read_as_a_block() {
    let filler = "x".repeat(76);
    for word in ["-", "+", "#", ">", "1.", "12)"] {
        let item = markdown::list_item(&filler, &format!("{word} end"));
        assert_eq!(item, format!("- {filler} {word}\n  end\n"));
    }
}

#[test]
fn a_long_link_is_never_split() {
    let lead = format!("**[Revision 1](https://example.com/{})**", "x".repeat(90));
    assert_eq!(
        markdown::list_item(&lead, "(2026-01-03): First."),
        format!("- {lead}\n  (2026-01-03): First.\n")
    );
}

/// What a reader sees in each code span.
fn shown_code(text: &str) -> Vec<String> {
    use pulldown_cmark::{Event, Parser};
    Parser::new(text)
        .filter_map(|event| match event {
            Event::Code(code) => Some(code.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn wrapping_keeps_the_spaces_inside_code() {
    for (text, expected) in [
        ("Use `a  b`  now.", "- **R** Use `a  b` now.\n"),
        (
            "Use ``a ` b  c``, not  `d",
            "- **R** Use ``a ` b  c``, not `d\n",
        ),
        ("Not \\`a  b\\` code", "- **R** Not \\`a b\\` code\n"),
        ("Use `a\n  b` now.", "- **R** Use `a   b` now.\n"),
        ("Use `a  \nb`  \n  now.", "- **R** Use `a   b` now.\n"),
    ] {
        let item = markdown::list_item("**R**", text);
        assert_eq!(item, expected);
        assert_eq!(shown_code(&item), shown_code(text), "{text}");
    }
    let filler = "x".repeat(74);
    assert_eq!(
        markdown::list_item(&filler, "`a  b  c` end"),
        format!("- {filler}\n  `a  b  c` end\n")
    );
}

fn write(root: &Path, path: &str, content: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, content).unwrap();
}

fn outcomes(report: &Report) -> Vec<(&str, Outcome)> {
    report
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.outcome))
        .collect()
}

#[test]
fn writing_twice_changes_nothing_and_a_hand_edit_is_reported() {
    let root = tempfile::tempdir().unwrap();
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    let run = |mode| sync(root.path(), &layout(), &records, mode).unwrap();
    let readme = "src/adrs/0007/README.md";

    let report = run(Mode::Check);
    assert_eq!(outcomes(&report), [(readme, Outcome::Differs)]);
    assert!(!report.matches);
    assert!(!root.path().join("src").exists(), "a check writes nothing");

    let report = run(Mode::Write { prune: false });
    assert_eq!(outcomes(&report), [(readme, Outcome::Written)]);
    assert!(report.matches);
    for mode in [Mode::Check, Mode::Write { prune: true }] {
        let report = run(mode);
        assert!(report.files.is_empty() && report.matches, "{report:?}");
    }

    fs::write(root.path().join(readme), "Edited by hand").unwrap();
    assert_eq!(outcomes(&run(Mode::Check)), [(readme, Outcome::Differs)]);
}

#[test]
fn files_atlas_does_not_have_stay_until_pruned() {
    let root = tempfile::tempdir().unwrap();
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    let run = |mode| sync(root.path(), &layout(), &records, mode).unwrap();
    let extra = "src/adrs/0007/references/research.md";
    write(root.path(), extra, "Months of work");
    write(root.path(), "src/adrs/0007/.DS_Store", "");
    write(root.path(), "src/adrs/0001/README.md", "Written by hand");

    let report = run(Mode::Write { prune: false });
    assert!(!report.matches);
    assert!(outcomes(&report).contains(&(extra, Outcome::NotInAtlas)));
    assert!(root.path().join(extra).exists());
    assert_eq!(report.not_loaded, ["0001"]);

    let report = run(Mode::Write { prune: true });
    assert_eq!(outcomes(&report), [(extra, Outcome::Removed)]);
    assert!(report.matches);
    assert!(root.path().join("src/adrs/0007/.DS_Store").exists());
    assert!(root.path().join("src/adrs/0001/README.md").exists());
}

#[test]
fn a_folder_whose_name_differs_only_in_case_is_never_taken_over() {
    let root = tempfile::tempdir().unwrap();
    let mut records = render_log(&layout(), &catalog(&one_record())).unwrap();
    records[0].record_id = "adr-a".to_string();
    let theirs = "src/adrs/ADR-A/README.md";
    write(root.path(), theirs, "Written by hand");
    for mode in [
        Mode::Check,
        Mode::Write { prune: false },
        Mode::Write { prune: true },
    ] {
        let error = sync(root.path(), &layout(), &records, mode).unwrap_err();
        assert!(error.to_string().contains("only in case"), "{error}");
    }
    let kept = fs::read_to_string(root.path().join(theirs)).unwrap();
    assert_eq!(kept, "Written by hand");
    let folders = fs::read_dir(root.path().join("src/adrs")).unwrap().count();
    assert_eq!(folders, 1);
}

#[test]
fn a_file_that_shares_its_content_with_a_generated_one_keeps_it() {
    let root = tempfile::tempdir().unwrap();
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    let theirs = root.path().join("theirs.md");
    let readme = root.path().join("src/adrs/0007/README.md");
    write(root.path(), "theirs.md", "Written by hand");
    fs::create_dir_all(readme.parent().unwrap()).unwrap();
    fs::hard_link(&theirs, &readme).unwrap();
    let mode = Mode::Write { prune: false };
    assert!(
        sync(root.path(), &layout(), &records, mode)
            .unwrap()
            .matches
    );
    assert_eq!(fs::read_to_string(theirs).unwrap(), "Written by hand");
    let folder = fs::read_dir(readme.parent().unwrap()).unwrap();
    assert_eq!(folder.count(), 1, "nothing else is left behind");
}

#[cfg(unix)]
#[test]
fn a_changed_file_keeps_its_mode_and_a_new_one_gets_the_usual_one() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    let readme = root.path().join("src/adrs/0007/README.md");
    let written = |mode: Option<u32>| {
        if let Some(mode) = mode {
            fs::write(&readme, "Changed").unwrap();
            fs::set_permissions(&readme, fs::Permissions::from_mode(mode)).unwrap();
        }
        let write = Mode::Write { prune: false };
        sync(root.path(), &layout(), &records, write).unwrap();
        fs::metadata(&readme).unwrap().permissions().mode() & 0o777
    };
    let usual = root.path().join("usual");
    fs::write(&usual, "").unwrap();
    let usual = fs::metadata(usual).unwrap().permissions().mode() & 0o777;
    assert_eq!(written(None), usual);
    assert_eq!(written(Some(0o755)), 0o755);
}

#[test]
fn a_file_where_a_folder_belongs_is_refused() {
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    for path in ["src", "src/adrs", "src/adrs/0007"] {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), path, "Written by hand");
        let mode = Mode::Write { prune: true };
        let error = sync(root.path(), &layout(), &records, mode).unwrap_err();
        let shown = format!("{path} is not a directory");
        assert!(error.to_string().ends_with(&shown), "{error}");
        let kept = fs::read_to_string(root.path().join(path)).unwrap();
        assert_eq!(kept, "Written by hand");
    }
}

// Only some file systems can hold such a name; macOS refuses to create it.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_text_stops_the_run_before_it_changes_anything() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let root = tempfile::tempdir().unwrap();
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    let folder = root.path().join("src/adrs/0007");
    fs::create_dir_all(&folder).unwrap();
    let prune = Mode::Write { prune: true };
    fs::write(folder.join(OsStr::from_bytes(b".hidden-\xff")), "").unwrap();
    assert!(
        sync(root.path(), &layout(), &records, prune)
            .unwrap()
            .matches
    );
    fs::write(folder.join("README.md"), "Edited by hand").unwrap();
    fs::write(folder.join(OsStr::from_bytes(b"flow-\xff.png")), "").unwrap();
    let error = sync(root.path(), &layout(), &records, prune).unwrap_err();
    assert!(error.to_string().contains("not UTF-8"), "{error}");
    let readme = fs::read_to_string(folder.join("README.md")).unwrap();
    assert_eq!(readme, "Edited by hand");
}

#[test]
fn a_file_can_take_the_place_of_a_directory_and_back() {
    let root = tempfile::tempdir().unwrap();
    let with_file = |path: &str| {
        render_log(
            &layout(),
            &catalog(&[
                document("queues", 1, &text_with_files(BODY, &["flow"]), None),
                document("flow", 1, &image(), Some(&format!("src/adrs/0007/{path}"))),
                decision("queues", "0007", 1, &json!({})),
            ]),
        )
        .unwrap()
    };
    for path in ["assets/flow/one.png", "assets/flow", "assets/flow/one.png"] {
        let records = with_file(path);
        let check = sync(root.path(), &layout(), &records, Mode::Check).unwrap();
        assert!(!check.matches, "{path}");
        let written = sync(
            root.path(),
            &layout(),
            &records,
            Mode::Write { prune: true },
        )
        .unwrap();
        assert!(written.matches, "{path}: {written:?}");
        assert!(root.path().join("src/adrs/0007").join(path).is_file());
    }
}

/// What Atlas answers about the state that holds exactly these manifests.
fn snapshot(manifests: &[Value]) -> Vec<pb::SnapshotEntry> {
    entities(&pinned(manifests))
        .iter()
        .map(|entity| pb::SnapshotEntry {
            entity: Some(pb::EntityRef {
                kind: entity_kind(entity).unwrap() as i32,
                id: entity_id(entity).cloned(),
            }),
            content_hash: entity_content_hash(entity).unwrap().to_hex(),
            ..Default::default()
        })
        .collect()
}

#[test]
fn a_read_must_be_exactly_one_state_of_atlas() {
    let elsewhere = |content: &str| {
        let mut notes = document("notes", 1, &text(content), None);
        notes["metadata"]["namespace"] = json!("research");
        notes
    };
    let mut body = text_with_files(BODY, &["notes"]);
    body["relatedContent"][0]["document"]["document"]["id"]["namespace"] = json!("research");
    let state = |revisions: u64, notes: Option<&str>| {
        let mut state: Vec<Value> = (1..=revisions)
            .flat_map(|version| {
                [
                    document("queues", version, &body, None),
                    decision("queues", "0007", version, &json!({})),
                ]
            })
            .collect();
        state.extend(notes.map(elsewhere));
        state
    };
    let now = state(2, Some("Now"));
    let agrees = |read: &[Value], atlas: &[Value]| {
        catalog(read)
            .agrees_with("decisions", &snapshot(atlas))
            .unwrap()
    };
    assert!(agrees(&now, &now));

    let mut unrelated = now.clone();
    let mut other = decision("other", "0001", 1, &json!({}));
    other["metadata"]["namespace"] = json!("research");
    unrelated.push(other);
    assert!(agrees(&now, &unrelated), "not part of this log");

    assert!(!agrees(&state(1, Some("Now")), &now), "missed a revision");
    assert!(!agrees(&now, &state(1, Some("Now"))), "kept a deleted one");
    assert!(!agrees(&state(2, Some("Before")), &now), "has an old file");
    assert!(!agrees(&state(2, None), &now), "missed a file");
    assert!(
        agrees(&state(2, None), &state(2, None)),
        "Atlas has no file"
    );
}

#[tokio::test]
async fn a_log_that_never_settles_is_an_error() {
    let read = catalog(&one_record());
    let run = |reads: Vec<Option<Catalog>>| {
        let mut reads = reads.into_iter();
        catalog::settled(move || std::future::ready(Ok(reads.next().unwrap())))
    };
    let settled = run(vec![None, Some(read.clone())]).await.unwrap();
    assert_eq!(settled, read);
    let error = run(vec![None; 4]).await.unwrap_err();
    assert!(error.to_string().contains("kept changing"), "{error}");
}

#[test]
fn a_generated_folder_whose_record_is_gone_is_reported_and_kept() {
    let root = tempfile::tempdir().unwrap();
    let mut records = render_log(&layout(), &catalog(&one_record())).unwrap();
    let write = Mode::Write { prune: true };
    sync(root.path(), &layout(), &records, write).unwrap();
    records[0].record_id = "0008".to_string();
    let report = sync(root.path(), &layout(), &records, write).unwrap();
    assert!(!report.matches);
    assert!(outcomes(&report).contains(&("src/adrs/0007", Outcome::NoRecord)));
    assert!(root.path().join("src/adrs/0007/README.md").exists());
}

#[test]
fn a_complete_log_has_no_room_for_a_folder_atlas_does_not_have() {
    let root = tempfile::tempdir().unwrap();
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    sync(
        root.path(),
        &layout(),
        &records,
        Mode::Write { prune: false },
    )
    .unwrap();
    write(root.path(), "src/adrs/0001/README.md", "Written by hand");
    assert!(
        sync(root.path(), &layout(), &records, Mode::Check)
            .unwrap()
            .matches
    );

    let complete = Layout::parse(&format!("{LAYOUT}complete: true\n")).unwrap();
    let report = sync(root.path(), &complete, &records, Mode::Check).unwrap();
    assert_eq!(outcomes(&report), [("src/adrs/0001", Outcome::NoRecord)]);
    assert!(!report.matches && report.not_loaded.is_empty());
}

#[cfg(unix)]
#[test]
fn a_link_is_never_followed() {
    use std::os::unix::fs::symlink;
    let records = render_log(&layout(), &catalog(&one_record())).unwrap();
    for link in [
        "src",
        "src/adrs",
        "src/adrs/0007",
        "src/adrs/0007/README.md",
        "src/adrs/0001/README.md",
    ] {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = if link.contains("README") {
            fs::write(outside.path().join("target"), "keep").unwrap();
            outside.path().join("target")
        } else {
            outside.path().to_path_buf()
        };
        let link = root.path().join(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&target, &link).unwrap();
        let error = sync(
            root.path(),
            &layout(),
            &records,
            Mode::Write { prune: true },
        )
        .unwrap_err();
        assert!(error.to_string().contains("symbolic link"), "{error}");
        let untouched = fs::read_dir(outside.path()).unwrap().count();
        assert_eq!(untouched, usize::from(target.is_file()));
        assert!(!root.path().join("src/adrs/0007/README.md").is_file() || target.is_file());
    }
}

#[test]
fn an_approval_request_reads_back_and_a_damaged_one_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(".approval.yaml");
    assert_eq!(ApprovalRequest::read(folder.path()).unwrap(), None);

    let digest = content_digest(BODY).sha256;
    let request = ApprovalRequest::new("@alice:adr-0007", &digest).unwrap();
    request.write(folder.path()).unwrap();
    let written = fs::read_to_string(&path).unwrap();
    let read = ApprovalRequest::read(folder.path()).unwrap();
    assert_eq!(read, Some(request));

    for (from, to) in [
        ("@alice:adr-0007", "@alice:"),
        (&digest[..8], "not a digest"),
        ("branch:", "branches:"),
        ("digest:", "reason: urgent\ndigest:"),
        ("branch:", "<<<<<<< main\nbranch:"),
    ] {
        assert!(written.contains(from), "{from}");
        fs::write(&path, written.replacen(from, to, 1)).unwrap();
        let error = ApprovalRequest::read(folder.path()).unwrap_err();
        assert!(format!("{error:#}").contains(".approval.yaml"), "{error:#}");
    }
}

#[test]
fn files_are_compared_with_exactly_what_is_approved() {
    use pb::branch_diff_entry::Status::{Added, Converged};
    let state = |body: &str, file: &str| {
        pinned(&[
            document("queues", 1, &text_with_files(body, &["notes"]), None),
            decision("queues", "0007", 1, &json!({})),
            document(
                "notes",
                1,
                &text(file),
                Some("src/adrs/0007/references/notes.md"),
            ),
        ])
    };
    let diff = |manifests: &[Value], status: pb::branch_diff_entry::Status| {
        entities(manifests)
            .into_iter()
            .map(|entity| pb::BranchDiffEntry {
                r#ref: Some(pb::EntityRef {
                    kind: entity_kind(&entity).unwrap() as i32,
                    id: entity_id(&entity).cloned(),
                }),
                status: status as i32,
                ours: Some(entity),
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    // The text and the record land. The file they use is on baseline already.
    let approved = state(BODY, "Notes");
    let landing = diff(&approved[..2], Added);
    let digest = landing_digest(landing.iter().map(|entry| {
        let reference = entry.r#ref.as_ref().unwrap();
        let id = reference.id.as_ref().unwrap();
        (reference.kind(), id, entry.ours.as_ref())
    }))
    .unwrap();
    let shown = &render_log(&layout(), &unpinned_catalog(&approved)).unwrap()[0].entities;
    assert_eq!(shown.len(), 3);
    let held = unpinned_catalog(&approved[2..]);
    let holds = |read: &[Value], landing: &[pb::BranchDiffEntry]| {
        let read = unpinned_catalog(read);
        landing::is_approved_content(&read, shown, &held, landing, digest).unwrap()
    };
    assert!(holds(&approved, &landing));

    let other = state("# Read in between\n", "Notes");
    let mut with_converged = landing.clone();
    with_converged.extend(diff(&other[..2], Converged));
    assert!(holds(&approved, &with_converged), "does not land");

    assert!(!holds(&other, &landing), "the files show another draft");
    assert!(
        !holds(&other, &diff(&other[..2], Added)),
        "nobody approved it"
    );
    assert!(!holds(&approved[1..], &landing), "a text was not read");
    let swapped = state(BODY, "Changed for a moment");
    assert!(
        !holds(&swapped, &landing),
        "the files show a file that does not land"
    );
}
