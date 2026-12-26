//! Approval of decision records over the production auth stack
//! (`--require-approval-namespaces` and the `approves` grant, see
//! docs/explanation/authoring-decision-records.md): records in a governed
//! namespace reach baseline only through a merge an approver signed off.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use prost::Message as _;
use tokio::net::TcpListener;
use tonic::{service::interceptor::InterceptedService, transport::Channel, Code, Request, Status};
use tonic_types::StatusExt as _;
use trogon_atlas_proto as pb;
use trogon_atlas_proto::{
    atlas_service_client::AtlasServiceClient, atlas_service_server::AtlasServiceServer,
    merge_branch_response::Status as MergeStatus,
};
use trogon_atlas_server::{
    approval::ApprovalPolicy,
    auth::{AuthzLayer, BearerAuth, TokenRegistry},
    metrics::ServerMetrics,
    service::AtlasServiceImpl,
};

const AGENT: &str = "approval-agent";
const ADMIN: &str = "approval-admin";
const APPROVER: &str = "approval-approver";
const BYPASSER: &str = "approval-bypasser";
const GOVERNED: &str = "decisions";
const OPEN: &str = "notes";
/// An owned branch, because an agent that is registered as one may write and
/// merge only the branches of the owner that delegated to it.
const BRANCH: &str = "@default:draft";

type Client = AtlasServiceClient<Channel>;

async fn client() -> Client {
    let store = trogon_atlas_testsupport::shared().await.store().await;
    serve(Arc::new(store), &[GOVERNED]).await
}

async fn serve(store: Arc<trogon_atlas_store::NatsStore>, governed: &[&str]) -> Client {
    serve_with(store, governed, |service| service).await
}

async fn serve_with(
    store: Arc<trogon_atlas_store::NatsStore>,
    governed: &[&str],
    configure: impl FnOnce(AtlasServiceImpl) -> AtlasServiceImpl,
) -> Client {
    let service = AtlasServiceImpl::try_new(store, ServerMetrics::default())
        .unwrap()
        .with_approval_policy(ApprovalPolicy::parse(governed).unwrap());
    let service = configure(service);
    let registry = TokenRegistry::from_file_contents(
        toml::from_str(&format!(
            r#"
[principals.agent]
role = "writer"
kind = "agent"
parent = "default"
tokens = ["{AGENT}"]
[principals.admin]
role = "admin"
tokens = ["{ADMIN}"]
[principals.approver]
role = "writer"
tokens = ["{APPROVER}"]
approves = ["{GOVERNED}"]
[principals.bypasser]
role = "writer"
kind = "agent"
parent = "default"
tokens = ["{BYPASSER}"]
bypasses_approval = ["{GOVERNED}"]
"#
        ))
        .unwrap(),
    )
    .unwrap();
    let service = InterceptedService::new(
        tower::ServiceBuilder::new()
            .layer(AuthzLayer)
            .service(AtlasServiceServer::new(service)),
        BearerAuth::new(Arc::new(registry)),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    Client::connect(address).await.unwrap()
}

fn request<T>(body: T, token: &str, branch: Option<&str>) -> Request<T> {
    let mut req = Request::new(body);
    req.metadata_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    if let Some(branch) = branch {
        req.metadata_mut()
            .insert("x-trogon-atlas-branch", branch.parse().unwrap());
    }
    req
}

fn id(namespace: &str, slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: namespace.into(),
        slug: slug.into(),
        version,
    }
}

fn entity(kind: pb::entity::Kind) -> pb::Entity {
    pb::Entity {
        kind: Some(kind),
        ..Default::default()
    }
}

fn text(value: &str) -> pb::CatalogText {
    pb::CatalogText {
        value: value.into(),
    }
}

fn title(value: &str) -> pb::CatalogTitle {
    pb::CatalogTitle {
        value: value.into(),
    }
}

fn read_model(version: u64) -> pb::Entity {
    entity(pb::entity::Kind::ReadModel(pb::ReadModel {
        id: Some(id(GOVERNED, "subject", version)),
        title: "Subject".into(),
        ..Default::default()
    }))
}

fn subject(version: u64) -> pb::EntityRef {
    pb::EntityRef {
        kind: pb::EntityKind::ReadModel as i32,
        id: Some(id(GOVERNED, "subject", version)),
    }
}

fn about_subject() -> Vec<pb::SubjectAssociation> {
    vec![pb::SubjectAssociation {
        subject: Some(pb::CatalogSubject {
            selection: Some(pb::catalog_subject::Selection::Entity(subject(1))),
        }),
        ..Default::default()
    }]
}

fn document(id: &pb::Id, content: &str) -> pb::Entity {
    entity(pb::entity::Kind::Document(pb::Document {
        id: Some(id.clone()),
        title: Some(title("Text")),
        subjects: about_subject(),
        body: Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            media_type: Some(pb::MediaType {
                value: "text/markdown".into(),
            }),
            content: content.into(),
            digest: Some(trogon_atlas_core::specification::content_digest(content)),
        })),
        ..Default::default()
    }))
}

struct Record<'a> {
    id: pb::Id,
    source: &'a pb::Id,
    text: &'a str,
}

fn decision(record: &Record<'_>) -> pb::Entity {
    let option = pb::LocalValueId {
        value: "018f0000-0000-7000-8000-000000000001".into(),
    };
    let source = Some(pb::DocumentRef {
        id: Some(record.source.clone()),
    });
    let profile = pb::RecordAnnotation {
        log: Some(pb::LogName {
            value: "platform".into(),
        }),
        record_id: Some(pb::RecordId {
            value: record.id.slug.clone(),
        }),
        source: Some(pb::RecordSource {
            document: source.clone(),
            digest: Some(pb::Sha256Digest {
                value: trogon_atlas_core::specification::content_digest(record.text).sha256,
            }),
        }),
        ..Default::default()
    };
    entity(pb::entity::Kind::Decision(pb::Decision {
        id: Some(record.id.clone()),
        title: Some(title("Decision")),
        subjects: about_subject(),
        status: pb::DecisionStatus::Accepted as i32,
        context: Some(text("Choose")),
        rationale: Some(text("Because")),
        options: vec![pb::DecisionOption {
            option_id: Some(option.clone()),
            title: Some(title("Only")),
            description: Some(text("The option")),
        }],
        selected_option: Some(option),
        consequences: vec![pb::DecisionConsequence {
            kind: pb::decision_consequence::Kind::Benefit as i32,
            text: Some(text("Simpler")),
        }],
        decided_on: Some(pb::CalendarDate {
            value: "2026-12-01".into(),
        }),
        documents: vec![pb::SupportingDocument {
            document: Some(pb::DocumentSelection {
                selection: source.map(pb::document_selection::Selection::Document),
            }),
            ..Default::default()
        }],
        metadata: vec![prost_types::Any {
            type_url: "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation".into(),
            value: profile.encode_to_vec(),
        }],
        ..Default::default()
    }))
}

async fn put(
    client: &mut Client,
    token: &str,
    branch: Option<&str>,
    entity: pb::Entity,
) -> Result<pb::Entity, Status> {
    client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(entity),
                ..Default::default()
            },
            token,
            branch,
        ))
        .await
        .map(|response| response.into_inner().entity.unwrap())
}

/// Draft revision `version` of record 0001 with its text, as an agent does.
async fn draft(client: &mut Client, document_namespace: &str, version: u64) {
    if version == 1 {
        put(client, AGENT, None, read_model(1)).await.unwrap();
    }
    client
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            AGENT,
            None,
        ))
        .await
        .unwrap();
    let source = id(document_namespace, "0001", version);
    let body = format!("Rule 1 of revision {version}");
    put(client, AGENT, Some(BRANCH), document(&source, &body))
        .await
        .unwrap();
    let record = Record {
        id: id(GOVERNED, "0001", version),
        source: &source,
        text: &body,
    };
    put(client, AGENT, Some(BRANCH), decision(&record))
        .await
        .unwrap();
}

/// Stores in one test process share a receipts bucket, so ids must not repeat.
fn operation_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

fn merging(digest: &str) -> pb::MergeBranchRequest {
    pb::MergeBranchRequest {
        name: BRANCH.into(),
        approval_digest: digest.into(),
        ..Default::default()
    }
}

async fn merge(
    client: &mut Client,
    token: &str,
    body: pb::MergeBranchRequest,
) -> Result<pb::MergeBranchResponse, Status> {
    client
        .merge_branch(request(body, token, None))
        .await
        .map(tonic::Response::into_inner)
}

/// What a dry run tells `token` about approving the branch.
async fn terms(client: &mut Client, token: &str) -> pb::LandingApproval {
    let preview = merge(
        client,
        token,
        pb::MergeBranchRequest {
            dry_run: true,
            ..merging("")
        },
    )
    .await
    .unwrap();
    assert_eq!(preview.status(), MergeStatus::Validated, "{preview:?}");
    preview.approval.expect("the landing needs approval")
}

async fn approve(client: &mut Client) -> String {
    let digest = terms(client, APPROVER).await.digest;
    let merged = merge(
        client,
        APPROVER,
        pb::MergeBranchRequest {
            operation_id: operation_id(),
            ..merging(&digest)
        },
    )
    .await
    .unwrap();
    assert_eq!(merged.status(), MergeStatus::Applied, "{merged:?}");
    merged.operation_receipt.unwrap().changeset_id
}

async fn stored(client: &mut Client, kind: pb::EntityKind, id: pb::Id) -> Option<pb::Entity> {
    stored_on(client, None, kind, id).await
}

/// Change what the branch holds, keeping the identities the server assigned.
async fn edit_draft(
    client: &mut Client,
    kind: pb::EntityKind,
    id: pb::Id,
    change: impl FnOnce(&mut pb::entity::Kind),
) {
    let mut entity = stored_on(client, Some(BRANCH), kind, id).await.unwrap();
    change(entity.kind.as_mut().unwrap());
    put(client, AGENT, Some(BRANCH), entity).await.unwrap();
}

async fn stored_on(
    client: &mut Client,
    branch: Option<&str>,
    kind: pb::EntityKind,
    id: pb::Id,
) -> Option<pb::Entity> {
    match client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: kind as i32,
                id: Some(id),
            },
            ADMIN,
            branch,
        ))
        .await
    {
        Ok(response) => response.into_inner().entity,
        Err(status) if status.code() == Code::NotFound => None,
        Err(status) => panic!("{status:?}"),
    }
}

#[track_caller]
fn assert_refused(status: &Status, code: Code, reason: &str) {
    assert_eq!(status.code(), code, "{status:?}");
    assert_eq!(
        status.get_details_error_info().map(|info| info.reason),
        Some(reason.to_string()),
        "{status:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_approver_lands_a_record_and_the_changeset_says_so() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;

    let seen_by_agent = terms(&mut client, AGENT).await;
    assert!(!seen_by_agent.caller_may_approve);
    assert_eq!(seen_by_agent.entities.len(), 2);
    assert!(!terms(&mut client, ADMIN).await.caller_may_approve);
    let seen_by_approver = terms(&mut client, APPROVER).await;
    assert!(seen_by_approver.caller_may_approve);
    assert_eq!(seen_by_approver.digest, seen_by_agent.digest);
    let digest = seen_by_agent.digest;

    for token in [AGENT, ADMIN, APPROVER] {
        let refused = merge(&mut client, token, merging("")).await.unwrap_err();
        assert_refused(&refused, Code::FailedPrecondition, "APPROVAL_REQUIRED");
    }
    for token in [AGENT, ADMIN] {
        let refused = merge(&mut client, token, merging(&digest))
            .await
            .unwrap_err();
        assert_refused(&refused, Code::PermissionDenied, "APPROVAL_NOT_GRANTED");
    }
    assert!(stored(
        &mut client,
        pb::EntityKind::Decision,
        id(GOVERNED, "0001", 1)
    )
    .await
    .is_none());

    let changeset_id = approve(&mut client).await;
    assert!(stored(
        &mut client,
        pb::EntityKind::Decision,
        id(GOVERNED, "0001", 1)
    )
    .await
    .is_some());
    let changeset = client
        .get_changeset(request(
            pb::GetChangesetRequest { id: changeset_id },
            ADMIN,
            None,
        ))
        .await
        .unwrap()
        .into_inner()
        .changeset
        .unwrap();
    assert_eq!(changeset.author, "approver");
    assert_eq!(changeset.approval, Some(pb::ChangesetApproval { digest }));
    assert_eq!(changeset.approval_bypass, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_names_the_text_that_was_read() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;
    let read = terms(&mut client, APPROVER).await.digest;

    put(&mut client, AGENT, None, read_model(2)).await.unwrap();
    assert_eq!(terms(&mut client, APPROVER).await.digest, read);

    edit_draft(
        &mut client,
        pb::EntityKind::Document,
        id(GOVERNED, "0001", 1),
        |kind| {
            let pb::entity::Kind::Document(document) = kind else {
                panic!("expected a document");
            };
            document.title = Some(title("Quietly renamed"));
        },
    )
    .await;
    for dry_run in [true, false] {
        let refused = merge(
            &mut client,
            APPROVER,
            pb::MergeBranchRequest {
                dry_run,
                ..merging(&read)
            },
        )
        .await
        .unwrap_err();
        assert_refused(&refused, Code::FailedPrecondition, "APPROVAL_STALE");
    }
    let refused = merge(&mut client, APPROVER, merging("not-a-digest"))
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_other_route_changes_an_approved_record() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;
    let changeset_id = approve(&mut client).await;
    put(&mut client, AGENT, None, read_model(2)).await.unwrap();

    let source = id(GOVERNED, "0001", 1);
    let next = id(GOVERNED, "0001", 2);
    let record = decision(&Record {
        id: next.clone(),
        source: &source,
        text: "Rule 1 of revision 1",
    });
    for token in [AGENT, ADMIN, APPROVER] {
        let mut refusals = vec![
            put(&mut client, token, None, record.clone())
                .await
                .unwrap_err(),
            put(&mut client, token, None, document(&source, "Rewritten"))
                .await
                .unwrap_err(),
            put(&mut client, token, None, document(&next, "Added"))
                .await
                .unwrap_err(),
            client
                .batch_mutate(request(
                    pb::BatchMutateRequest {
                        ops: vec![pb::BatchMutateOp {
                            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                                entity: Some(record.clone()),
                                ..Default::default()
                            })),
                        }],
                        ..Default::default()
                    },
                    token,
                    None,
                ))
                .await
                .unwrap_err(),
        ];
        for kind in [pb::EntityKind::Decision, pb::EntityKind::Document] {
            refusals.push(
                client
                    .delete_entity(request(
                        pb::DeleteEntityRequest {
                            kind: kind as i32,
                            id: Some(source.clone()),
                            mode: pb::delete_entity_request::Mode::Force as i32,
                            ..Default::default()
                        },
                        token,
                        None,
                    ))
                    .await
                    .unwrap_err(),
            );
        }
        // A principal bound to an owner may call neither of these at all.
        if token != AGENT {
            refusals.push(
                client
                    .revert_changeset(request(
                        pb::RevertChangesetRequest {
                            id: changeset_id.clone(),
                            ..Default::default()
                        },
                        token,
                        None,
                    ))
                    .await
                    .unwrap_err(),
            );
            refusals.push(
                client
                    .retarget_references(request(
                        pb::RetargetReferencesRequest {
                            from: Some(subject(1)),
                            to: Some(subject(2)),
                            ..Default::default()
                        },
                        token,
                        None,
                    ))
                    .await
                    .unwrap_err(),
            );
        }
        for refused in &refusals {
            assert_refused(refused, Code::FailedPrecondition, "APPROVAL_REQUIRED");
        }
    }
    let refused = client
        .delete_by_query(request(
            pb::DeleteByQueryRequest {
                kind: pb::EntityKind::Decision as i32,
                namespace: GOVERNED.into(),
                mode: pb::delete_entity_request::Mode::Force as i32,
                max_deletes: 10,
                ..Default::default()
            },
            ADMIN,
            None,
        ))
        .await
        .unwrap_err();
    assert_refused(&refused, Code::FailedPrecondition, "APPROVAL_REQUIRED");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_revision_and_the_one_it_replaces_land_together() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;
    approve(&mut client).await;

    draft(&mut client, GOVERNED, 2).await;
    edit_draft(
        &mut client,
        pb::EntityKind::Decision,
        id(GOVERNED, "0001", 1),
        |kind| {
            let pb::entity::Kind::Decision(decision) = kind else {
                panic!("expected a decision");
            };
            decision.status = pb::DecisionStatus::Superseded as i32;
            decision.replaced_by = Some(pb::DecisionReplacement {
                decision: Some(pb::DecisionRef {
                    id: Some(id(GOVERNED, "0001", 2)),
                }),
                ..Default::default()
            });
        },
    )
    .await;
    let digest = terms(&mut client, APPROVER).await.digest;
    let merged = merge(&mut client, APPROVER, merging(&digest))
        .await
        .unwrap();
    assert_eq!(merged.status(), MergeStatus::Applied, "{merged:?}");

    for (version, status) in [
        (1, pb::DecisionStatus::Superseded),
        (2, pb::DecisionStatus::Accepted),
    ] {
        let entity = stored(
            &mut client,
            pb::EntityKind::Decision,
            id(GOVERNED, "0001", version),
        )
        .await;
        let Some(pb::entity::Kind::Decision(decision)) = entity.unwrap().kind else {
            panic!("expected a decision");
        };
        assert_eq!(decision.status(), status);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_record_cannot_pin_text_that_needs_no_approval() {
    let mut client = client().await;
    draft(&mut client, OPEN, 1).await;
    let refused = merge(
        &mut client,
        APPROVER,
        pb::MergeBranchRequest {
            dry_run: true,
            ..merging("")
        },
    )
    .await
    .unwrap_err();
    assert_refused(
        &refused,
        Code::FailedPrecondition,
        "APPROVAL_SOURCE_UNGOVERNED",
    );
}

/// List `file` in the drafted text of record 0001, as an image it shows.
async fn list_file(client: &mut Client, selection: pb::document_selection::Selection) {
    edit_draft(
        client,
        pb::EntityKind::Document,
        id(GOVERNED, "0001", 1),
        |kind| {
            let pb::entity::Kind::Document(text) = kind else {
                panic!("a Document");
            };
            text.related_content = vec![pb::RelatedContent {
                document: Some(pb::DocumentSelection {
                    selection: Some(selection),
                }),
                role: pb::RelatedContentRole::Attachment as i32,
                ..Default::default()
            }];
        },
    )
    .await;
}

fn whole(id: &pb::Id) -> pb::document_selection::Selection {
    pb::document_selection::Selection::Document(pb::DocumentRef {
        id: Some(id.clone()),
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_cannot_list_a_file_that_needs_no_approval() {
    let mut client = client().await;
    let open = id(OPEN, "diagram", 1);
    draft(&mut client, GOVERNED, 1).await;
    put(&mut client, AGENT, None, document(&open, "Diagram"))
        .await
        .unwrap();
    list_file(&mut client, whole(&open)).await;

    for (token, body) in [
        (
            APPROVER,
            pb::MergeBranchRequest {
                dry_run: true,
                ..merging("")
            },
        ),
        (
            BYPASSER,
            pb::MergeBranchRequest {
                approval_bypass_reason: "Bulk load".into(),
                ..merging("")
            },
        ),
    ] {
        let refused = merge(&mut client, token, body).await.unwrap_err();
        assert_refused(
            &refused,
            Code::FailedPrecondition,
            "APPROVAL_SOURCE_UNGOVERNED",
        );
        let info = refused.get_details_error_info().unwrap();
        assert_eq!(info.metadata["entity"], "decisions/0001@1");
        assert_eq!(info.metadata["source"], "notes/diagram@1");
    }

    let governed = id(GOVERNED, "diagram", 1);
    put(
        &mut client,
        AGENT,
        Some(BRANCH),
        document(&governed, "Diagram"),
    )
    .await
    .unwrap();
    list_file(&mut client, whole(&governed)).await;
    approve(&mut client).await;
    assert!(stored(&mut client, pb::EntityKind::Document, governed)
        .await
        .is_some());
}

/// Turning the requirement on does not look at what is already stored, so a
/// record that pins an older text is where its files are first checked.
#[tokio::test(flavor = "multi_thread")]
async fn a_record_cannot_pin_an_older_text_that_lists_an_open_file() {
    let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let mut before = serve(store.clone(), &[]).await;
    let mut client = serve(store, &[GOVERNED]).await;
    draft(&mut before, GOVERNED, 1).await;
    let open = id(OPEN, "diagram", 1);
    put(&mut before, AGENT, None, document(&open, "Diagram"))
        .await
        .unwrap();
    list_file(&mut before, whole(&open)).await;
    // Only the text lands while nothing needs approval.
    let text = stored_on(
        &mut before,
        Some(BRANCH),
        pb::EntityKind::Document,
        id(GOVERNED, "0001", 1),
    )
    .await
    .unwrap();
    put(&mut before, AGENT, None, text).await.unwrap();
    before
        .delete_branch(request(
            pb::DeleteBranchRequest {
                name: BRANCH.into(),
            },
            AGENT,
            None,
        ))
        .await
        .unwrap();

    before
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            AGENT,
            None,
        ))
        .await
        .unwrap();
    let source = id(GOVERNED, "0001", 1);
    let record = Record {
        id: id(GOVERNED, "0001", 1),
        source: &source,
        text: "Rule 1 of revision 1",
    };
    put(&mut client, AGENT, Some(BRANCH), decision(&record))
        .await
        .unwrap();
    let refused = merge(
        &mut client,
        APPROVER,
        pb::MergeBranchRequest {
            dry_run: true,
            ..merging("")
        },
    )
    .await
    .unwrap_err();
    assert_refused(
        &refused,
        Code::FailedPrecondition,
        "APPROVAL_SOURCE_UNGOVERNED",
    );
    let info = refused.get_details_error_info().unwrap();
    assert_eq!(info.metadata["entity"], "decisions/0001@1");
    assert_eq!(info.metadata["source"], "notes/diagram@1");
}

/// The rules themselves are tested in `record_history`; this proves a merge
/// applies them, to a bypass as well, and leaves out dates only for a bypass.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_keeps_the_history_of_a_record_in_order() {
    let mut client = client().await;
    let undate = |kind: &mut pb::entity::Kind| {
        let pb::entity::Kind::Decision(record) = kind else {
            panic!("a Decision");
        };
        record.decided_on = None;
    };
    let record = |version| id(GOVERNED, "0001", version);
    draft(&mut client, GOVERNED, 1).await;
    edit_draft(&mut client, pb::EntityKind::Decision, record(1), undate).await;
    let preview = pb::MergeBranchRequest {
        dry_run: true,
        ..merging("")
    };
    let refused = merge(&mut client, APPROVER, preview.clone())
        .await
        .unwrap_err();
    assert_refused(&refused, Code::FailedPrecondition, "RECORD_HISTORY_BROKEN");
    let info = refused.get_details_error_info().unwrap();
    assert_eq!(info.metadata["rule"], "date_missing");
    assert_eq!(info.metadata["entity"], "decision/decisions/0001@1");
    let bypass = || pb::MergeBranchRequest {
        approval_bypass_reason: "Bulk load".into(),
        operation_id: operation_id(),
        ..merging("")
    };
    let loaded = merge(&mut client, BYPASSER, bypass()).await.unwrap();
    assert_eq!(loaded.status(), MergeStatus::Applied, "{loaded:?}");

    // Revision 2 without marking revision 1 superseded leaves two in force.
    draft(&mut client, GOVERNED, 2).await;
    for (token, body) in [(APPROVER, preview), (BYPASSER, bypass())] {
        let refused = merge(&mut client, token, body).await.unwrap_err();
        assert_refused(&refused, Code::FailedPrecondition, "RECORD_HISTORY_BROKEN");
        let info = refused.get_details_error_info().unwrap();
        assert_eq!(info.metadata["rule"], "one_in_force");
        assert_eq!(info.metadata["entity"], "decision/decisions/0001@1");
    }
    assert!(stored(&mut client, pb::EntityKind::Decision, record(2))
        .await
        .is_none());
}

/// A catalog can outgrow the snapshot that other checks read. Records must
/// still land, and their history must still be checked in full.
#[tokio::test(flavor = "multi_thread")]
async fn a_catalog_over_its_snapshot_cap_keeps_the_history_rules() {
    let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let mut client = serve_with(store, &[GOVERNED], |service| service.with_snapshot_cap(1)).await;
    let record = |version| id(GOVERNED, "0001", version);
    draft(&mut client, GOVERNED, 1).await;
    let image = id(GOVERNED, "diagram", 1);
    put(
        &mut client,
        AGENT,
        Some(BRANCH),
        document(&image, "Diagram"),
    )
    .await
    .unwrap();
    list_file(&mut client, whole(&image)).await;
    approve(&mut client).await;

    let second = record(2);
    draft(&mut client, GOVERNED, 2).await;
    edit_draft(&mut client, pb::EntityKind::Decision, record(1), |kind| {
        let pb::entity::Kind::Decision(first) = kind else {
            panic!("a Decision");
        };
        first.status = pb::DecisionStatus::Superseded as i32;
        first.replaced_by = Some(pb::DecisionReplacement {
            decision: Some(pb::DecisionRef { id: Some(second) }),
            ..Default::default()
        });
    })
    .await;
    approve(&mut client).await;

    // Revision 1 is reached from its image through its text, neither of which
    // the merge writes.
    client
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            AGENT,
            None,
        ))
        .await
        .unwrap();
    edit_draft(&mut client, pb::EntityKind::Document, image, |kind| {
        let pb::entity::Kind::Document(image) = kind else {
            panic!("a Document");
        };
        let replaced = "Another diagram";
        image.body = Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            media_type: Some(pb::MediaType {
                value: "text/markdown".into(),
            }),
            content: replaced.into(),
            digest: Some(trogon_atlas_core::specification::content_digest(replaced)),
        }));
    })
    .await;
    let refused = merge(
        &mut client,
        APPROVER,
        pb::MergeBranchRequest {
            dry_run: true,
            ..merging("")
        },
    )
    .await
    .unwrap_err();
    assert_refused(&refused, Code::FailedPrecondition, "RECORD_HISTORY_BROKEN");
    let info = refused.get_details_error_info().unwrap();
    assert_eq!(info.metadata["rule"], "older_revision_in_use");
    assert_eq!(info.metadata["entity"], "document/decisions/diagram@1");
}

/// A record the caller cannot see still protects the file it uses, and the
/// refusal does not tell them it exists.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_record_protects_its_file_without_being_named() {
    let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let mut before = serve(store.clone(), &[]).await;
    let theirs = before
        .register_namespace(request(
            pb::RegisterNamespaceRequest {
                name: "their-decisions".into(),
                parent: "someone-else".into(),
            },
            ADMIN,
            None,
        ))
        .await
        .unwrap()
        .into_inner()
        .namespace
        .unwrap()
        .id;
    let image = id(GOVERNED, "diagram", 1);
    for entity in [read_model(1), document(&image, "Diagram")] {
        put(&mut before, AGENT, None, entity).await.unwrap();
    }
    for version in [2, 1] {
        let source = id(&theirs, "0007", version);
        let body = format!("Rule 1 of revision {version}");
        let mut text = document(&source, &body);
        if let Some(pb::entity::Kind::Document(text)) = &mut text.kind {
            text.related_content = vec![pb::RelatedContent {
                document: Some(pb::DocumentSelection {
                    selection: Some(whole(&image)),
                }),
                role: pb::RelatedContentRole::Attachment as i32,
                ..Default::default()
            }];
        }
        put(&mut before, ADMIN, None, text).await.unwrap();
        let mut record = decision(&Record {
            id: source.clone(),
            source: &source,
            text: &body,
        });
        if let Some(pb::entity::Kind::Decision(record)) =
            record.kind.as_mut().filter(|_| version == 1)
        {
            record.status = pb::DecisionStatus::Superseded as i32;
            record.replaced_by = Some(pb::DecisionReplacement {
                decision: Some(pb::DecisionRef {
                    id: Some(id(&theirs, "0007", 2)),
                }),
                ..Default::default()
            });
        }
        put(&mut before, ADMIN, None, record).await.unwrap();
    }

    let mut client = serve(store, &[GOVERNED, &theirs]).await;
    client
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            AGENT,
            None,
        ))
        .await
        .unwrap();
    edit_draft(&mut client, pb::EntityKind::Document, image, |kind| {
        let pb::entity::Kind::Document(image) = kind else {
            panic!("a Document");
        };
        image.title = Some(title("Renamed"));
        image.related_content.clear();
        let body = "Another diagram";
        image.body = Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            media_type: Some(pb::MediaType {
                value: "text/markdown".into(),
            }),
            content: body.into(),
            digest: Some(trogon_atlas_core::specification::content_digest(body)),
        }));
    })
    .await;
    for (token, named) in [(APPROVER, true), (AGENT, false)] {
        let refused = merge(
            &mut client,
            token,
            pb::MergeBranchRequest {
                dry_run: true,
                ..merging("")
            },
        )
        .await
        .unwrap_err();
        assert_refused(&refused, Code::FailedPrecondition, "RECORD_HISTORY_BROKEN");
        let told = format!("{} {:?}", refused.message(), refused.get_error_details());
        assert_eq!(told.contains(&theirs), named, "{told}");
        assert_eq!(told.contains("0007"), named, "{told}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn records_elsewhere_and_other_kinds_need_no_approval() {
    let mut client = client().await;
    put(&mut client, AGENT, None, read_model(1)).await.unwrap();
    let elsewhere = id(OPEN, "runbook", 1);
    put(&mut client, AGENT, None, document(&elsewhere, "Steps"))
        .await
        .unwrap();
    client
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            AGENT,
            None,
        ))
        .await
        .unwrap();
    put(&mut client, AGENT, Some(BRANCH), read_model(2))
        .await
        .unwrap();
    let merged = merge(&mut client, AGENT, merging("")).await.unwrap();
    assert_eq!(merged.status(), MergeStatus::Applied, "{merged:?}");
    assert_eq!(merged.approval, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn repeating_an_approved_merge_returns_the_first_result() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;
    let digest = terms(&mut client, APPROVER).await.digest;
    let body = pb::MergeBranchRequest {
        operation_id: operation_id(),
        ..merging(&digest)
    };
    let first = merge(&mut client, APPROVER, body.clone()).await.unwrap();
    let again = merge(&mut client, APPROVER, body).await.unwrap();
    assert_eq!(again.status(), MergeStatus::Applied);
    assert_eq!(
        again.operation_receipt.unwrap().changeset_id,
        first.operation_receipt.unwrap().changeset_id
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn who_am_i_reports_what_the_caller_may_do_about_approval() {
    let mut client = client().await;
    let governed = || vec![GOVERNED.to_string()];
    for (token, approves, bypasses) in [
        (APPROVER, governed(), vec![]),
        (BYPASSER, vec![], governed()),
        (ADMIN, vec![], vec![]),
    ] {
        let me = client
            .who_am_i(request(pb::WhoAmIRequest {}, token, None))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(me.approves, approves);
        assert_eq!(me.bypasses_approval, bypasses);
    }
}

/// Atlas stores an annotation whose type no library declares, so approving
/// must not depend on resolving it.
#[tokio::test(flavor = "multi_thread")]
async fn content_of_an_unresolvable_type_can_be_approved_and_is_covered() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;
    let annotated = |note: &str| {
        entity(pb::entity::Kind::Event(pb::Event {
            id: Some(id(OPEN, "noted", 1)),
            title: "Noted".into(),
            metadata: vec![prost_types::Any {
                type_url: "type.googleapis.com/acme.notes.v1.ReviewNote".into(),
                value: note.to_string().encode_to_vec(),
            }],
            ..Default::default()
        }))
    };
    put(&mut client, AGENT, Some(BRANCH), annotated("first"))
        .await
        .unwrap();
    let read = terms(&mut client, APPROVER).await.digest;
    put(&mut client, AGENT, Some(BRANCH), annotated("second"))
        .await
        .unwrap();
    let digest = terms(&mut client, APPROVER).await.digest;
    assert_ne!(digest, read);
    let merged = merge(&mut client, APPROVER, merging(&digest))
        .await
        .unwrap();
    assert_eq!(merged.status(), MergeStatus::Applied, "{merged:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn overlapping_retries_of_an_approval_share_its_result() {
    for keep_branch in [true, false] {
        let mut client = client().await;
        draft(&mut client, GOVERNED, 1).await;
        let body = pb::MergeBranchRequest {
            operation_id: operation_id(),
            keep_branch,
            ..merging(&terms(&mut client, APPROVER).await.digest)
        };
        let attempts = (0..8).map(|_| {
            let (mut client, body) = (client.clone(), body.clone());
            async move { merge(&mut client, APPROVER, body).await }
        });
        let changesets: std::collections::BTreeSet<String> = futures::future::join_all(attempts)
            .await
            .into_iter()
            .map(|merged| merged.unwrap().operation_receipt.unwrap().changeset_id)
            .collect();
        assert_eq!(changesets.len(), 1, "keep_branch={keep_branch}");
    }
}

/// Turning the requirement on must not make a write that already landed look
/// refused to the caller that retries it.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_of_a_write_from_before_the_requirement_replays_its_receipt() {
    let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let mut before = serve(store.clone(), &[]).await;
    let mut after = serve(store, &[GOVERNED]).await;
    put(&mut before, AGENT, None, read_model(1)).await.unwrap();
    let doomed = id(GOVERNED, "doomed", 1);
    put(&mut before, AGENT, None, document(&doomed, "Doomed"))
        .await
        .unwrap();

    let put_body = |operation_id: String| pb::PutEntityRequest {
        entity: Some(document(&id(GOVERNED, "put", 1), "Put")),
        operation_id,
        ..Default::default()
    };
    let batch_body = |operation_id: String| pb::BatchMutateRequest {
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                entity: Some(document(&id(GOVERNED, "batch", 1), "Batch")),
                ..Default::default()
            })),
        }],
        operation_id,
        ..Default::default()
    };
    let delete_body = |operation_id: String| pb::DeleteEntityRequest {
        kind: pb::EntityKind::Document as i32,
        id: Some(doomed.clone()),
        mode: pb::delete_entity_request::Mode::Force as i32,
        operation_id,
        ..Default::default()
    };
    let (put_id, batch_id, delete_id) = (operation_id(), operation_id(), operation_id());
    let mut landed = Vec::new();
    for client in [&mut before, &mut after] {
        let put = client
            .put_entity(request(put_body(put_id.clone()), AGENT, None))
            .await
            .unwrap()
            .into_inner()
            .operation_receipt;
        let batch = client
            .batch_mutate(request(batch_body(batch_id.clone()), AGENT, None))
            .await
            .unwrap()
            .into_inner()
            .operation_receipt;
        let delete = client
            .delete_entity(request(delete_body(delete_id.clone()), AGENT, None))
            .await
            .unwrap()
            .into_inner()
            .operation_receipt;
        landed.push([put, batch, delete].map(|receipt| receipt.unwrap().changeset_id));
    }
    assert_eq!(landed[0], landed[1]);

    let fresh = after
        .put_entity(request(put_body(operation_id()), AGENT, None))
        .await
        .unwrap_err();
    assert_refused(&fresh, Code::FailedPrecondition, "APPROVAL_REQUIRED");
}

fn bypassing(reason: &str) -> pb::MergeBranchRequest {
    pb::MergeBranchRequest {
        approval_bypass_reason: reason.into(),
        ..merging("")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bypass_needs_its_own_grant_and_a_reason() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;

    let seen = terms(&mut client, BYPASSER).await;
    assert!(seen.caller_may_bypass);
    assert!(!seen.caller_may_approve);
    assert!(!terms(&mut client, APPROVER).await.caller_may_bypass);

    for dry_run in [true, false] {
        for token in [AGENT, ADMIN, APPROVER] {
            let body = pb::MergeBranchRequest {
                dry_run,
                ..bypassing("in a hurry")
            };
            let refused = merge(&mut client, token, body).await.unwrap_err();
            assert_refused(&refused, Code::PermissionDenied, "APPROVAL_NOT_GRANTED");
        }
    }
    let unasked = merge(&mut client, BYPASSER, merging("")).await.unwrap_err();
    assert_refused(&unasked, Code::FailedPrecondition, "APPROVAL_REQUIRED");
    let approving = merge(&mut client, BYPASSER, merging(&seen.digest))
        .await
        .unwrap_err();
    assert_refused(&approving, Code::PermissionDenied, "APPROVAL_NOT_GRANTED");
    for body in [
        bypassing("   "),
        pb::MergeBranchRequest {
            approval_digest: seen.digest.clone(),
            ..bypassing("both at once")
        },
    ] {
        let refused = merge(&mut client, BYPASSER, body).await.unwrap_err();
        assert_eq!(refused.code(), Code::InvalidArgument, "{refused:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bypassed_landing_is_recorded_as_a_bypass() {
    let mut client = client().await;
    draft(&mut client, GOVERNED, 1).await;
    let digest = terms(&mut client, BYPASSER).await.digest;
    let merged = merge(
        &mut client,
        BYPASSER,
        pb::MergeBranchRequest {
            operation_id: operation_id(),
            ..bypassing(" bulk load of existing records ")
        },
    )
    .await
    .unwrap();
    assert_eq!(merged.status(), MergeStatus::Applied, "{merged:?}");

    let changeset = client
        .get_changeset(request(
            pb::GetChangesetRequest {
                id: merged.operation_receipt.unwrap().changeset_id,
            },
            ADMIN,
            None,
        ))
        .await
        .unwrap()
        .into_inner()
        .changeset
        .unwrap();
    assert_eq!(changeset.author, "bypasser");
    assert_eq!(changeset.approval, None);
    assert_eq!(
        changeset.approval_bypass,
        Some(pb::ChangesetApprovalBypass {
            digest,
            reason: "bulk load of existing records".into(),
        })
    );

    let direct = put(
        &mut client,
        BYPASSER,
        None,
        document(&id(GOVERNED, "0002", 1), "Direct"),
    )
    .await
    .unwrap_err();
    assert_refused(&direct, Code::FailedPrecondition, "APPROVAL_REQUIRED");
}
