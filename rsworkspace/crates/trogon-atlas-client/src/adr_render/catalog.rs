use std::collections::BTreeMap;

use anyhow::{Context as _, Result};
use trogon_atlas_core::agent_metadata;
use trogon_atlas_proto as pb;

use super::Layout;
use crate::{artifacts::MAX_MESSAGE_BYTES, client::Client};

/// An entity can be 1 MiB, so a page of the largest ones fits one message.
const PAGE_SIZE: usize = 32;
const MAX_READS: usize = 4;

type Key = (String, String, u64);

/// Every Decision and Document a render reads, by exact identity.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Catalog {
    decisions: BTreeMap<Key, pb::Entity>,
    documents: BTreeMap<Key, pb::Document>,
}

fn key(id: &pb::Id) -> Key {
    (id.namespace.clone(), id.slug.clone(), id.version)
}

impl Catalog {
    pub fn from_entities(entities: impl IntoIterator<Item = pb::Entity>) -> Self {
        let mut catalog = Self::default();
        catalog.extend(entities);
        catalog
    }

    fn extend(&mut self, entities: impl IntoIterator<Item = pb::Entity>) {
        for entity in entities {
            match &entity.kind {
                Some(pb::entity::Kind::Decision(decision)) => {
                    if let Some(id) = &decision.id {
                        self.decisions.insert(key(id), entity);
                    }
                }
                Some(pb::entity::Kind::Document(document)) => {
                    if let Some(id) = &document.id {
                        self.documents.insert(key(id), document.clone());
                    }
                }
                _ => {}
            }
        }
    }

    pub fn document(&self, id: &pb::Id) -> Option<&pb::Document> {
        self.documents.get(&key(id))
    }

    pub fn decision(&self, id: &pb::Id) -> Option<&pb::Entity> {
        self.decisions.get(&key(id))
    }

    /// Every Decision family in a namespace, its versions oldest first.
    pub fn families(&self, namespace: &str) -> Vec<Vec<&pb::Entity>> {
        let mut families: BTreeMap<&str, Vec<&pb::Entity>> = BTreeMap::new();
        for ((owner, slug, _), entity) in &self.decisions {
            if owner == namespace {
                families.entry(slug).or_default().push(entity);
            }
        }
        families.into_values().collect()
    }

    /// Exact Documents the log's records need that are not here yet.
    fn missing(&self, namespace: &str) -> Result<Vec<pb::EntityRef>> {
        let mut missing = BTreeMap::new();
        let mut need = |id: &pb::Id| {
            missing.insert(
                key(id),
                pb::EntityRef {
                    kind: pb::EntityKind::Document as i32,
                    id: Some(id.clone()),
                },
            );
        };
        for versions in self.families(namespace) {
            let Some(current) = versions.last() else {
                continue;
            };
            let Some(source) = agent_metadata::record_source_document(current)? else {
                continue;
            };
            match self.document(&source) {
                None => need(&source),
                Some(document) => {
                    for attached in attachments(document) {
                        if self.document(attached).is_none() {
                            need(attached);
                        }
                    }
                }
            }
        }
        Ok(missing.into_values().collect())
    }
}

/// The Documents a text lists as related content, in its order. One that is
/// listed through several of its anchors counts once.
pub fn attachments(document: &pb::Document) -> Vec<&pb::Id> {
    use pb::document_selection::Selection;
    let mut found: Vec<&pb::Id> = Vec::new();
    for related in &document.related_content {
        let selection = related.document.as_ref().and_then(|d| d.selection.as_ref());
        let id = match selection {
            Some(Selection::Document(whole)) => whole.id.as_ref(),
            Some(Selection::Anchor(anchor)) => anchor
                .document
                .as_ref()
                .and_then(|document| document.id.as_ref()),
            None => None,
        };
        if let Some(id) = id.filter(|id| !found.contains(id)) {
            found.push(id);
        }
    }
    found
}

/// Read what the log needs from the client's branch.
pub async fn fetch(client: &Client, layout: &Layout) -> Result<Catalog> {
    let client = client
        .clone()
        .max_decoding_message_size(MAX_MESSAGE_BYTES)
        .max_encoding_message_size(MAX_MESSAGE_BYTES);
    settled(|| {
        let mut client = client.clone();
        async move { read(&mut client, &layout.namespace).await }
    })
    .await
}

/// Read until two reads in a row agree. A read takes several requests, and
/// each one sees Atlas as it is at that moment, so a write in between can hide
/// a revision or pair a record with another revision's files.
pub(super) async fn settled<F, R>(mut read: F) -> Result<Catalog>
where
    F: FnMut() -> R,
    R: std::future::Future<Output = Result<Catalog>>,
{
    let mut previous = read().await?;
    for _ in 1..MAX_READS {
        let next = read().await?;
        if next == previous {
            return Ok(next);
        }
        previous = next;
    }
    Err(tonic::Status::unavailable(
        "the decision log kept changing while it was read; run the command again",
    )
    .into())
}

async fn read(client: &mut Client, namespace: &str) -> Result<Catalog> {
    let mut catalog = Catalog::default();
    let mut page_token = String::new();
    loop {
        let page = client
            .list_entities(pb::ListEntitiesRequest {
                kinds: vec![
                    pb::EntityKind::Decision as i32,
                    pb::EntityKind::Document as i32,
                ],
                namespaces: vec![namespace.to_string()],
                latest_versions_only: false,
                page_size: i32::try_from(PAGE_SIZE)?,
                page_token,
                lifecycle_status_in: vec![],
                lifecycle_status_not_in: vec![],
            })
            .await
            .context("ListEntities failed")?
            .into_inner();
        if page.snapshot_truncated {
            crate::invalid_input!(
                "namespace {namespace:?} cannot be read completely: the server snapshot exceeds its entity cap"
            );
        }
        catalog.extend(page.entities);
        if page.next_page_token.is_empty() {
            break;
        }
        page_token = page.next_page_token;
    }

    // A text can live in another namespace, and so can the files it lists, so
    // the second round reads what the first one revealed. Whatever is still
    // missing after that is reported by the render.
    for _ in 0..2 {
        for keys in catalog.missing(namespace)?.chunks(PAGE_SIZE) {
            let found = client
                .batch_get_entities(pb::BatchGetEntitiesRequest {
                    keys: keys.to_vec(),
                    dense: false,
                })
                .await
                .context("BatchGetEntities failed")?
                .into_inner();
            catalog.extend(found.entities);
        }
    }
    Ok(catalog)
}
