use prost::Message;
use prost_types::Any;
use trogon_atlas_proto as pb;

use super::{
    identity,
    parse::Template,
    plan::{Draft, Target},
};

const RECORD_TYPE_URL: &str = "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation";
const CODE_REF_TYPE_URL: &str =
    "type.googleapis.com/trogonatlas.annotation.v1alpha1.CodeRefAnnotation";
const MEDIA_TYPE: &str = "text/markdown";

fn any(type_url: &str, message: &impl Message) -> Any {
    Any {
        type_url: type_url.to_string(),
        value: message.encode_to_vec(),
    }
}

fn exact(namespace: &str, slug: &str) -> pb::Id {
    pb::Id {
        namespace: namespace.to_string(),
        slug: slug.to_string(),
        version: 1,
    }
}

fn target_id(target: &Target, log: &str, namespace: &str) -> pb::Id {
    match target {
        Target::InPlan(record_id) => exact(namespace, &identity::record_slug(log, record_id)),
        Target::External(id) => id.clone(),
    }
}

fn template(value: Template) -> pb::RecordTemplate {
    match value {
        Template::Nygard => pb::RecordTemplate::Nygard,
        Template::Madr => pb::RecordTemplate::Madr,
        Template::Other => pb::RecordTemplate::Other,
    }
}

pub fn digest(content: &str) -> String {
    trogon_atlas_core::specification::content_digest(content).sha256
}

/// The Document and the Decision a planned record becomes. Connection ids
/// are left out so the apply path mints them for a new record and adopts the
/// stored ones for an existing record. Option ids derive from the owner and
/// the option position.
pub fn entities(draft: &Draft, log: &str, namespace: &str, repo: &str) -> (pb::Entity, pb::Entity) {
    let sha256 = digest(&draft.content);
    let document_id = exact(namespace, &draft.slug);
    let subjects: Vec<pb::SubjectAssociation> = draft
        .subjects
        .iter()
        .map(|subject| pb::SubjectAssociation {
            subject: Some(subject.clone()),
            ..Default::default()
        })
        .collect();

    let document = pb::Document {
        id: Some(document_id.clone()),
        title: Some(pb::CatalogTitle {
            value: draft.title.clone(),
        }),
        metadata: vec![any(
            CODE_REF_TYPE_URL,
            &pb::CodeRefAnnotation {
                repo: repo.to_string(),
                path: draft.file.clone(),
                ..Default::default()
            },
        )],
        subjects: subjects.clone(),
        body: Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            media_type: Some(pb::MediaType {
                value: MEDIA_TYPE.to_string(),
            }),
            content: draft.content.clone(),
            digest: Some(pb::ContentDigest {
                sha256: sha256.clone(),
            }),
        })),
        ..Default::default()
    };

    let options: Vec<pb::DecisionOption> = draft
        .options
        .iter()
        .enumerate()
        .map(|(index, (title, description))| pb::DecisionOption {
            option_id: Some(pb::LocalValueId {
                value: identity::option_id(namespace, &draft.slug, index),
            }),
            title: Some(pb::CatalogTitle {
                value: title.clone(),
            }),
            description: Some(pb::CatalogText {
                value: description.clone(),
            }),
        })
        .collect();
    let selected_option = draft
        .selected
        .and_then(|index| options.get(index))
        .and_then(|option| option.option_id.clone());

    let record = pb::RecordAnnotation {
        log: Some(pb::LogName {
            value: log.to_string(),
        }),
        record_id: Some(pb::RecordId {
            value: draft.record_id.clone(),
        }),
        source_status: draft
            .source_status
            .clone()
            .map(|value| pb::SourceStatusLabel { value }),
        template: template(draft.template) as i32,
        source: Some(pb::RecordSource {
            document: Some(pb::DocumentRef {
                id: Some(document_id.clone()),
            }),
            digest: Some(pb::Sha256Digest { value: sha256 }),
        }),
        participants: draft.participants.clone(),
    };

    let decision = pb::Decision {
        id: Some(document_id.clone()),
        title: Some(pb::CatalogTitle {
            value: draft.title.clone(),
        }),
        metadata: vec![any(RECORD_TYPE_URL, &record)],
        subjects,
        status: draft.status.proto() as i32,
        context: Some(pb::CatalogText {
            value: draft.context.clone(),
        }),
        rationale: Some(pb::CatalogText {
            value: draft.rationale.clone(),
        }),
        options,
        selected_option,
        consequences: draft
            .consequences
            .iter()
            .map(|(kind, text)| pb::DecisionConsequence {
                kind: kind.proto() as i32,
                text: Some(pb::CatalogText {
                    value: text.clone(),
                }),
            })
            .collect(),
        replaced_by: draft
            .replacement
            .as_ref()
            .map(|target| pb::DecisionReplacement {
                connection_id: None,
                decision: Some(pb::DecisionRef {
                    id: Some(target_id(target, log, namespace)),
                }),
            }),
        documents: vec![pb::SupportingDocument {
            document: Some(pb::DocumentSelection {
                selection: Some(pb::document_selection::Selection::Document(
                    pb::DocumentRef {
                        id: Some(document_id),
                    },
                )),
            }),
            ..Default::default()
        }],
        decided_on: draft
            .decided_on
            .clone()
            .map(|value| pb::CalendarDate { value }),
        decision_makers: draft
            .makers
            .iter()
            .map(|assignee| pb::DecisionMaker {
                assignee: Some(assignee.clone()),
                ..Default::default()
            })
            .collect(),
        amends: draft
            .amends
            .iter()
            .map(|target| pb::DecisionAmendment {
                decision: Some(pb::DecisionRef {
                    id: Some(target_id(target, log, namespace)),
                }),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };

    (
        pb::Entity {
            kind: Some(pb::entity::Kind::Document(document)),
            ..Default::default()
        },
        pb::Entity {
            kind: Some(pb::entity::Kind::Decision(decision)),
            ..Default::default()
        },
    )
}
