#![allow(clippy::unwrap_used)]

use axum::{routing::post, Router};
use prost::Message;
use prost_reflect::Value as Proto;
use serde_json::json;
use tonic::{
    transport::{server::TcpIncoming, Server},
    Code, Response,
};

use super::*;

fn input(family: &str, name: &str, value: &Value) -> Result<Value, Status> {
    let params = HashMap::from([("request".to_owned(), value.to_string())]);
    let (method, request) = query(family, name, &params)?;
    let message = DynamicMessage::deserialize(read(method)?.input(), request).unwrap();
    let wire =
        DynamicMessage::decode(read(method)?.input(), message.encode_to_vec().as_slice()).unwrap();
    response::json(&wire, false)
}

#[test]
fn allows_only_reviewed_service_methods() {
    assert_eq!(
        read("putEntity").unwrap_err().code(),
        Code::PermissionDenied
    );
    assert_eq!(
        read("listDecisionRevisions").unwrap_err().code(),
        Code::PermissionDenied
    );
    assert_eq!(
        read("getDecisionRecord").unwrap().parent_service().name(),
        "DecisionLogService"
    );
    assert_eq!(kind("ENTITY_KIND_EVENT_MODEL"), kind("event-model"));
    assert_eq!(kind("eventmodel"), Some(12));
    assert_eq!(kind("unspecified"), None);
    let params = HashMap::from([
        ("request".into(), "{}".into()),
        ("asOf".into(), "past".into()),
    ]);
    for (family, name, _) in routes::QUERIES {
        assert_eq!(
            query(family, name, &params).unwrap_err().code(),
            Code::InvalidArgument
        );
    }
}

#[test]
fn rejects_coercion_and_ambiguous_requests() {
    let assignee = "assignee-responsibilities";
    for (family, name, request) in [
        ("source", "snapshot", json!({"includeBytes":"false"})),
        ("source", "snapshot", json!({"includeBytes":null})),
        ("source", "snapshot", json!({"registration_id":"sales"})),
        ("source", "runs", json!({"pageSize":"50"})),
        ("source", "runs", json!({"pageSize":4_294_967_296_u64})),
        (
            "responsibility",
            assignee,
            json!({"assignee":{"team":{},"person":{}}}),
        ),
        ("responsibility", assignee, json!({"assignee":{}})),
        ("responsibility", assignee, json!({"kind":9999})),
        (
            "glossary",
            "usage",
            json!({"kind":1,"id":{"version":9_007_199_254_740_992_u64}}),
        ),
        (
            "glossary",
            "usage",
            json!({"kind":1,"id":{"version":"18446744073709551616"}}),
        ),
        ("glossary", "usage", json!({"kind":1,"id":{"version":"0"}})),
        ("catalog", "design-topology", json!({"extra":true})),
        (
            "decision-log",
            "records",
            json!({"namespace":"docs","log":{"value":"abc"},"pageSize":201}),
        ),
        ("decision-log", "logs", json!({"namespaces":[".hidden"]})),
        (
            "decision-log",
            "record",
            json!({"namespace":"docs","log":{"value":"docs/adr"},"recordId":{"value":"7"}}),
        ),
    ] {
        assert_eq!(
            input(family, name, &request).unwrap_err().code(),
            Code::InvalidArgument
        );
    }
}

#[test]
fn preserves_exact_versions_and_record_names() {
    let entity = json!({"kind":"ENTITY_KIND_COMMAND","id":{"namespace":"sales","slug":"order","version":"18446744073709551615"}});
    assert_eq!(input("glossary", "usage", &entity).unwrap(), entity);
    let record =
        json!({"namespace":"docs","log":{"value":"Decisions 2026"},"recordId":{"value":"ADR/7 é"}});
    assert_eq!(input("decision-log", "record", &record).unwrap(), record);
}

#[test]
fn vocabulary_limits_and_defaults_are_recursive() {
    assert!(validate_vocabulary(&json!({"selectedTerms":vec!["term";257]})).is_err());
    assert!(validate_vocabulary(&json!({"matchesOnly":"false"})).is_err());
    let output = read("exploreVocabularies").unwrap().output();
    let message = DynamicMessage::deserialize(output, json!({"vocabularies":[{}]})).unwrap();
    let result = response::json(&message, true).unwrap();
    assert_eq!(result["vocabularies"][0]["terms"], json!([]));
    assert_eq!(result["vocabularies"][0]["matchedTerms"], 0);
    assert_eq!(result["turtle"], "");
}

#[test]
fn preserves_struct_and_annotation_failures() {
    let pool = read("getEntity").unwrap().parent_pool();
    let unpack = |name: &str, bytes: Vec<u8>| {
        let mut any = DynamicMessage::new(pool.get_message_by_name("google.protobuf.Any").unwrap());
        any.set_field_by_name(
            "type_url",
            Proto::String(format!("type.googleapis.com/{name}")),
        );
        any.set_field_by_name("value", Proto::Bytes(bytes.into()));
        response::json(&any, false).unwrap()
    };
    let payload = json!({"status":"approved","scores":[0.0,null]});
    let descriptor = pool.get_message_by_name("google.protobuf.Struct").unwrap();
    let bytes = DynamicMessage::deserialize(descriptor, payload.clone())
        .unwrap()
        .encode_to_vec();
    assert_eq!(unpack("google.protobuf.Struct", bytes)["value"], payload);
    for name in [
        "trogonatlas.adr.v1alpha1.RecordAnnotation",
        "trogonatlas.architecture.v1alpha1.AgentAnnotation",
        "trogonatlas.annotation.v1alpha1.LifecycleAnnotation",
        "trogonatlas.annotation.v1alpha1.BadgesAnnotation",
        "trogonatlas.annotation.v1alpha1.ResourceGroupsAnnotation",
    ] {
        assert_eq!(
            unpack(name, vec![0xff]),
            json!({
                "@type":format!("type.googleapis.com/{name}"),"@decodeError":"Malformed native annotation"
            })
        );
    }
    for name in [
        "trogonatlas.eventmodel.v1alpha1.AgentAnnotation",
        "trogonatlas.eventmodel.v1alpha1.Schema",
        "trogonatlas.schema.v1alpha1.FailureModeAnnotation",
        "acme.v1.AgentAnnotation",
        "not.trogonatlas.architecture.v1alpha1.AgentAnnotation",
    ] {
        assert_eq!(
            unpack(name, vec![10, 1, 97]),
            json!({
                "typeUrl":format!("type.googleapis.com/{name}"),"value":{"type":"Buffer","data":[10,1,97]}
            })
        );
    }
}

#[tokio::test]
async fn https_starts_a_tls_handshake_offering_http2() -> anyhow::Result<()> {
    use tokio::io::AsyncReadExt;

    let _ = rustls::crypto::ring::default_provider().install_default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let timeout = Duration::from_secs(5);
    let bridge = Bridge::new(&format!("https://{}", listener.local_addr()?), timeout)?;
    let handshake = async {
        let (mut stream, _) = listener.accept().await?;
        let mut acceptor = rustls::server::Acceptor::default();
        let mut buffer = [0_u8; 2048];
        loop {
            let count = stream.read(&mut buffer).await?;
            anyhow::ensure!(count > 0, "connection closed before the TLS ClientHello");
            let mut bytes = &buffer[..count];
            while !bytes.is_empty() {
                acceptor.read_tls(&mut bytes)?;
            }
            if let Some(accepted) = acceptor.accept().map_err(|(error, _)| error)? {
                let hello = accepted.client_hello();
                assert!(hello
                    .alpn()
                    .is_some_and(|mut protocols| protocols.any(|p| p == b"h2")));
                return Ok::<_, anyhow::Error>(());
            }
        }
    };
    let (hello, response) = tokio::join!(
        tokio::time::timeout(timeout, handshake),
        bridge.call("getServerInfo", json!({}), None, None)
    );
    hello??;
    assert!(response.is_err(), "the peer never presented a certificate");
    Ok(())
}

#[tokio::test]
async fn forwards_the_callers_branch_and_identity_over_grpc() -> anyhow::Result<()> {
    let rpc = read("getEntity")?;
    let listener = TcpIncoming::bind("127.0.0.1:0".parse()?)?;
    let bridge = Bridge::new(&listener.local_addr()?.to_string(), Duration::from_secs(5))?
        .with_request_id("test-id");
    let routes = Router::new().route(
        "/trogonatlas.api.v1alpha1.AtlasService/GetEntity",
        post(move |http: axum::extract::Request| async move {
            let service = tower::service_fn(move |request: Request<DynamicMessage>| async move {
                let metadata = request.metadata();
                assert!(metadata
                    .get("authorization")
                    .is_some_and(|v| v == "Bearer fixture"));
                assert_eq!(metadata.get("x-request-id").unwrap(), "test-id");
                assert_eq!(metadata.get("x-trogon-atlas-branch").unwrap(), "review");
                let value = response::json(request.get_ref(), false)?;
                assert_eq!(value["id"]["version"], "9007199254740993");
                let output = DynamicMessage::deserialize(
                    rpc.output(),
                    json!({"entity":{"event":{"id":value["id"]}}}),
                )
                .unwrap();
                Ok::<_, Status>(Response::new(output))
            });
            tonic::server::Grpc::new(codec::DynamicCodec(rpc.input()))
                .unary(service, http)
                .await
        }),
    );
    let server = tokio::spawn(
        Server::builder()
            .add_routes(routes.into())
            .serve_with_incoming(listener),
    );
    let id = json!({"namespace":"sales","slug":"created","version":"9007199254740993"});
    let result = bridge
        .call(
            "getEntity",
            json!({"kind":1,"id":id}),
            Some("fixture"),
            Some("review"),
        )
        .await?;
    assert_eq!(result["entity"]["event"]["id"], id);
    server.abort();
    Ok(())
}

fn assert_output(method: &str, expected: &Value) {
    let descriptor = read(method).unwrap().output();
    let message = DynamicMessage::deserialize(descriptor.clone(), expected).unwrap();
    let wire = DynamicMessage::decode(descriptor, message.encode_to_vec().as_slice()).unwrap();
    assert_eq!(&response::json(&wire, false).unwrap(), expected);
}

fn exact_id() -> Value {
    json!({"namespace":"catalog","slug":"service","version":"9007199254740993"})
}

fn subjects() -> Vec<Value> {
    let id = exact_id();
    let reference = json!({"id":id});
    let mut selectors = vec![
        json!({"entity":{"kind":"ENTITY_KIND_DATA_PRODUCT","id":id}}),
        json!({"member":{"specification":reference,"ownerUid":"spec-owner","kind":"CONTRACT_MEMBER_KIND_ARTIFACT","memberId":{"value":"artifact-a"},"expectedDigest":{"sha256":"a".repeat(64)}}}),
        json!({"port":{"product":reference,"ownerUid":"owner","direction":"DATA_PORT_DIRECTION_OUTPUT","portId":{"value":"output-b"}}}),
    ];
    for kind in [
        "ENTITY_KIND_AUTOMATION_SLICE",
        "ENTITY_KIND_COMPONENT",
        "ENTITY_KIND_EXTERNAL_SYSTEM",
    ] {
        selectors.push(json!({"connection":{"owner":{"kind":kind,"id":id},"ownerUid":"edge-owner","id":{"value":"edge-b"}}}));
    }
    selectors
}

#[test]
fn catalog_and_responsibility_preserve_pinned_selectors_and_optional_filters() {
    for subject in subjects() {
        for (family, name) in [
            ("catalog", "subject-documents"),
            ("catalog", "subject-decisions"),
            ("responsibility", "subject-assignments"),
        ] {
            let request = json!({"subject":subject});
            assert_eq!(input(family, name, &request).unwrap(), request);
        }
        let request = json!({"subject":subject,"status":"DECISION_STATUS_ACCEPTED"});
        assert_eq!(
            input("catalog", "subject-decisions", &request).unwrap(),
            request
        );
        for (number, label) in [
            (0, "RESPONSIBILITY_KIND_UNSPECIFIED"),
            (4, "RESPONSIBILITY_KIND_CONTACT"),
        ] {
            let request = json!({"subject":subject,"kind":number});
            assert_eq!(
                input("responsibility", "subject-assignments", &request).unwrap()["kind"],
                label
            );
        }
    }
    let reference = json!({"id":exact_id()});
    let anchor = json!({"document":reference, "ownerUid":"pinned", "anchorId":{"value":"note"},"expectedDigest":{"sha256":"b".repeat(64)}});
    for document in [json!({"document":reference}), json!({"anchor":anchor})] {
        for name in ["document-detail", "incoming-documents"] {
            let request = json!({"document":document});
            assert_eq!(input("catalog", name, &request).unwrap(), request);
        }
    }
    for (name, request) in [
        ("document-detail", json!({"document":{}})),
        (
            "document-detail",
            json!({"document":{"document":reference,"anchor":anchor}}),
        ),
        ("decision-detail", json!({"followReplacement":"false"})),
        ("subject-decisions", json!({"status":"TYPO"})),
        (
            "subject-documents",
            json!({"subject":{"connection":{"id":{"value":2}}}}),
        ),
        (
            "subject-documents",
            json!({"subject":{"connection":{"ownerUid":false}}}),
        ),
        (
            "subject-documents",
            json!({"subject":{"member":{"expected_digest":{}}}}),
        ),
        (
            "subject-documents",
            json!({"subject":{"connection":{"path":"relationships[0]"}}}),
        ),
        ("design-topology", json!({"maxDepth":-1})),
        ("design-topology", json!({"followSubflows":"true"})),
    ] {
        assert!(input("catalog", name, &request).is_err());
    }
}

#[test]
fn exact_filters_and_cursors_round_trip_through_the_reviewed_methods() {
    let reference = json!({"id":exact_id()});
    for (family, name, request) in [
        (
            "catalog",
            "decision-amendments",
            json!({"decision":reference,"direction":"DECISION_AMENDMENT_DIRECTION_INCOMING","pageSize":1,"pageToken":"next"}),
        ),
        (
            "catalog",
            "incoming-decisions",
            json!({"decision":reference}),
        ),
        ("catalog", "design-graph-detail", json!({"graph":reference})),
        ("catalog", "incoming-subflows", json!({"graph":reference})),
        (
            "catalog",
            "subject-design-graphs",
            json!({"subject":{"entity":{"kind":"ENTITY_KIND_COMPONENT","id":exact_id()}}}),
        ),
        (
            "responsibility",
            "assignee-responsibilities",
            json!({"assignee":{"person":reference},"kind":"RESPONSIBILITY_KIND_OWNER"}),
        ),
        ("responsibility", "team-members", json!({"team":reference})),
        (
            "responsibility",
            "person-teams",
            json!({"person":reference}),
        ),
        (
            "source",
            "registrations",
            json!({"administrationNamespace":"models","pageSize":500,"pageToken":"opaque"}),
        ),
        (
            "source",
            "overlay",
            json!({"registrationId":"r","snapshotId":"s","pageSize":100,"pageToken":"opaque"}),
        ),
        (
            "source",
            "run-results",
            json!({"registrationId":"r","runId":"r","pageSize":100,"pageToken":"opaque"}),
        ),
        (
            "source",
            "run-operations",
            json!({"registrationId":"r","runId":"r","pageSize":100,"pageToken":"opaque"}),
        ),
        ("decision-log", "logs", json!({"namespaces":["a","b"]})),
        (
            "decision-log",
            "records",
            json!({"namespace":"platform","log":{"value":"platform"},"status":"DECISION_STATUS_SUPERSEDED","decidedFrom":{"value":"2026-01-01"},"decidedTo":{"value":"2026-02-01"},"sourceState":"SOURCE_STATE_UNAVAILABLE","pageSize":25,"pageToken":"opaque"}),
        ),
    ] {
        assert_eq!(input(family, name, &request).unwrap(), request);
    }
    for flag in [false, true] {
        for (family, name, key, request) in [
            (
                "responsibility",
                "team-contacts",
                "includeMembers",
                json!({"team":reference,"includeMembers":flag}),
            ),
            (
                "catalog",
                "decision-detail",
                "followReplacement",
                json!({"decision":reference,"followReplacement":flag}),
            ),
            (
                "catalog",
                "design-topology",
                "followSubflows",
                json!({"root":reference,"maxDepth":3,"followSubflows":flag}),
            ),
            (
                "source",
                "snapshot",
                "includeBytes",
                json!({"registrationId":"r","snapshotId":"s","includeBytes":flag}),
            ),
        ] {
            let params = HashMap::from([("request".into(), request.to_string())]);
            assert_eq!(query(family, name, &params).unwrap().1, request);
            let wire = input(family, name, &request).unwrap();
            assert_eq!(wire[key].as_bool().unwrap_or_default(), flag);
        }
    }
}

#[test]
fn preserves_page_receipts_contact_provenance_and_ordered_overlay_entries() {
    let id = exact_id();
    let reference = json!({"id":id});
    let scope = json!({"branch":"review","revision":"checked","authorizedNamespaces":["catalog"],"visited":[{"kind":"ENTITY_KIND_TEAM","id":id}],"visitedSubjects":subjects()});
    let assignments = json!([{"assignee":{"team":reference},"assigneeUid":"team-uid","assignment":{"connectionId":{"value":"assignment-b"},"kind":"RESPONSIBILITY_KIND_STEWARD","subject":subjects()[2]},"state":"RESPONSIBILITY_RESOLUTION_STATE_UNRESOLVED"}]);
    let memberships = json!([{"team":reference,"teamUid":"team-uid","membership":{"connectionId":{"value":"membership-a"},"person":reference},"state":"RESPONSIBILITY_RESOLUTION_STATE_INACCESSIBLE"}]);
    let contact = json!({"team":reference,"teamUid":"team-uid","contact":{"email":{"value":"team@example.test"}},"state":"RESPONSIBILITY_RESOLUTION_STATE_RESOLVED"});
    let mut member = contact.clone();
    member["membershipId"] = json!({"value":"membership-a"});
    member["person"] = reference;
    assert_output(
        "getTeamContacts",
        &json!({"scope":scope,"incomplete":true,"teamContacts":[contact],"memberContacts":[member]}),
    );
    assert_output(
        "listSubjectAssignments",
        &json!({"scope":scope,"incomplete":true,"assignments":assignments,"subjectState":"RESPONSIBILITY_RESOLUTION_STATE_INACCESSIBLE"}),
    );
    assert_output(
        "listAssigneeResponsibilities",
        &json!({"scope":scope,"assignments":assignments}),
    );
    for method in ["listTeamMembers", "listPersonTeams"] {
        assert_output(
            method,
            &json!({"scope":scope,"memberships":memberships,"incomplete":true}),
        );
    }
    assert_output(
        "listIncomingDocumentDeclarations",
        &json!({"scope":{"revision":"catalog-page-checked-v2:opaque","visited":[{"owner":{"kind":"ENTITY_KIND_DOCUMENT","id":id},"uid":"owner-incarnation","etag":"revision"}],"pageReceipt":{"checkedOwnerCount":"5000","totalDeclarations":"4097","startOffset":"500","endOffset":"1000"}}}),
    );
    assert_output(
        "listDecisionRecords",
        &json!({"records":[{"profile":{"log":{"value":"platform"},"recordId":{"value":"0001"}},"status":"DECISION_STATUS_ACCEPTED","sourceState":"SOURCE_STATE_STALE"}],"nextPageToken":"next"}),
    );
    let entries = ["b","a"].map(|key| json!({"source":{"registrationId":"r","category":"m","key":"x"},"occurrenceKey":key,"pointer":{"kind":"opaque","raw":"<script>same</script>"},"position":"9007199254740993","status":"SOURCE_OVERLAY_STATUS_DEFERRED"}));
    assert_output(
        "getSourceOverlay",
        &json!({"overlay":{"snapshotId":"s","revision":"rev","branch":"review","entries":entries,"incomplete":true},"nextPageToken":"more"}),
    );
}

#[test]
fn preserves_integrated_topology_and_parallel_architecture_connections() {
    let id = exact_id();
    let reference = json!({"id":id});
    let group = json!({"namespace":"catalog","slug":"platform","version":"18446744073709551615"});
    let target = json!({"systemGroup":{"id":group}});
    let graph = json!({"designGraph":{
        "id":id, "title":{"value":"Graph"},
        "steps":[{"stepId":{"value":"step-a"},"title":{"value":"Group step"},"target":target}]
    }});
    let members = json!([
        {"connectionId":{"value":"first"}, "member":{"schema":reference}},
        {"connectionId":{"value":"second"}, "member":{"designGraph":reference}},
        {"connectionId":{"value":"third"}, "member":{"designGraph":reference}}
    ]);
    for entity in [
        graph.clone(),
        json!({"systemGroup":{"id":group,"title":"Platform","scope":"SYSTEM_GROUP_SCOPE_EXTERNAL","members":members}}),
        json!({"domain":{"id":group,"members":members}}),
    ] {
        assert_output("getEntity", &json!({"entity":entity}));
    }
    assert_output(
        "getDesignGraphDetail",
        &json!({
            "entity":graph,"targets":[{
                "target":target,"state":"CATALOG_RESOLUTION_STATE_RESOLVED",
                "owner":{"owner":{"kind":"ENTITY_KIND_SYSTEM_GROUP","id":group},"uid":"native-group"}
            }]
        }),
    );
    for profile in ["team", "person"] {
        assert_output(
            "getEntity",
            &json!({"entity":{(profile):{
                "id":id,"title":{"value":"Directory profile"},
                "responsibilities":[{
                    "connectionId":{"value":"assignment-a"},
                    "kind":"RESPONSIBILITY_KIND_STEWARD","subject":subjects()[2]
                }]
            }}}),
        );
    }
    for owner in ["component", "externalSystem"] {
        let raw = json!({"value":"Cafe\u{301}\r\n<script>inert()</script>"});
        let links = ["a", "b"].map(|name| {
            json!({
                "connectionId":{"value":name},"target":{"externalSystem":reference},
                "label":{"value":"submits orders"},"doc":raw
            })
        });
        let communication = |name: &str, direction: &str| {
            json!({
                "connectionId":{"value":name},"direction":direction,"peer":{"externalSystem":reference},
                "message":{"specification":reference,"ownerUid":"spec-incarnation","kind":"CONTRACT_MEMBER_KIND_MESSAGE","memberId":{"value":"message-member"}},
                "label":{"value":"Order hint"}
            })
        };
        let mut send = communication("send", "COMMUNICATION_DIRECTION_SEND");
        send["condition"] = raw;
        assert_output(
            "getEntity",
            &json!({"entity":{
                (owner):{"id":id,"title":"Boundary","relationships":links,"communications":[send,communication("receive","COMMUNICATION_DIRECTION_RECEIVE")]},
                "system":{"uid":"owner-incarnation"}
            }}),
        );
    }
}

#[test]
fn retained_document_bytes_use_the_download_clients_base64_format() {
    assert_output(
        "getEntity",
        &json!({"entity":{"document":{
            "id":exact_id(),
            "retainedContent":{"content":"YXRsYXM=","mediaType":{"value":"text/plain"}}
        }}}),
    );
}

#[test]
fn nested_any_annotations_preserve_order_and_explicit_false() {
    let items = ["first", "second"].map(|occurrence| {
        json!({
            "connectionId":{"value":occurrence},
            "target":{"kind":"ENTITY_KIND_COMPONENT","id":{
                "namespace":"catalog","slug":"target","version":"18446744073709551615"
            }}
        })
    });
    assert_output(
        "getEntity",
        &json!({"entity":{"component":{
            "id":exact_id(),"title":"Worker","metadata":[
                {"@type":"type.googleapis.com/trogonatlas.architecture.v1alpha1.AgentAnnotation",
                 "model":{"provider":{"value":"Example"},"version":{"value":"opaque-version"}},
                 "tools":[{"name":{"value":"lookup"},"type":{"value":"http"},"description":{"value":"Lookup"}}]},
                {"@type":"type.googleapis.com/trogonatlas.annotation.v1alpha1.LifecycleAnnotation",
                 "status":"draft","draft":{"message":{"value":"Not ready"}}},
                {"@type":"type.googleapis.com/trogonatlas.annotation.v1alpha1.BadgesAnnotation",
                 "badges":[{"content":{"value":"Preview"},"backgroundColor":{"value":"#aAbBcC"},"textColor":{"value":"#001122"}}]},
                {"@type":"type.googleapis.com/trogonatlas.annotation.v1alpha1.ResourceGroupsAnnotation",
                 "groups":[{"groupId":{"value":"group"},"sidebar":false,"displayLimit":{"value":1},"items":items}]}
            ]
        }}}),
    );
    assert_output(
        "getEntity",
        &json!({"entity":{"ui":{
            "id":exact_id(),"metadata":[{
                "@type":"type.googleapis.com/trogonatlas.eventmodel.v1alpha1.FailureModeAnnotation",
                "trigger":"network disconnect","behavior":"show a banner","recovery":"reconnect"
            }]
        }}}),
    );
    assert_output(
        "getEntity",
        &json!({"entity":{"event":{
            "id":exact_id(),"schema":{
                "@type":"type.googleapis.com/trogonatlas.schema.v1alpha1.Schema",
                "title":"Customer",
                "fields":[{"name":"customer_id","metadata":[{
                    "@type":"type.googleapis.com/trogonatlas.schema.v1alpha1.PersonalDataAnnotation",
                    "doc":"customer email"
                }]}]
            }
        }}}),
    );
}

#[test]
fn decodes_record_participants_pinned_sources_and_document_collections() {
    let descriptor = read("getEntity")
        .unwrap()
        .parent_pool()
        .get_message_by_name("google.protobuf.Any")
        .unwrap();
    let reference = json!({"id":exact_id()});
    for expected in [
        json!({
            "@type":"type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation",
            "log":{"value":"platform"},"recordId":{"value":"0007"},
            "sourceStatus":{"value":"Superseded by 0012"},"template":"RECORD_TEMPLATE_MADR",
            "source":{"document":reference,"digest":{"value":"a".repeat(64)}},
            "participants":[
                {"person":reference,"role":"PARTICIPANT_ROLE_AUTHOR"},
                {"team":reference,"role":"PARTICIPANT_ROLE_REVIEWER",
                 "verdict":"REVIEW_VERDICT_REJECTED","verdictOn":{"value":"2026-02-03"}}
            ]
        }),
        json!({
            "@type":"type.googleapis.com/trogonatlas.decision.v1alpha1.DocumentCollectionAnnotation",
            "category":{"value":"Guides"},"description":{"value":"Retained collection"}
        }),
    ] {
        let message = DynamicMessage::deserialize(descriptor.clone(), &expected).unwrap();
        assert_eq!(response::json(&message, false).unwrap(), expected);
    }
}
