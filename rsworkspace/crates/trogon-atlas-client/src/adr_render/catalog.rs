use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context as _, Result};
use trogon_atlas_core::{
    agent_metadata, entity_content_hash,
    refs::{entity_id, entity_kind},
};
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
    documents: BTreeMap<Key, pb::Entity>,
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
            let Some(key) = entity_id(&entity).map(key) else {
                continue;
            };
            match entity_kind(&entity) {
                Some(pb::EntityKind::Decision) => self.decisions.insert(key, entity),
                Some(pb::EntityKind::Document) => self.documents.insert(key, entity),
                _ => continue,
            };
        }
    }

    /// The Decision or Document as it was read.
    pub fn entity(&self, reference: &pb::EntityRef) -> Option<&pb::Entity> {
        let id = reference.id.as_ref()?;
        match reference.kind() {
            pb::EntityKind::Decision => self.decisions.get(&key(id)),
            pb::EntityKind::Document => self.documents.get(&key(id)),
            _ => None,
        }
    }

    pub fn document(&self, id: &pb::Id) -> Option<&pb::Document> {
        match &self.documents.get(&key(id))?.kind {
            Some(pb::entity::Kind::Document(document)) => Some(document),
            _ => None,
        }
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

    /// Whether this is all the log needs from `state`, the entries of the
    /// namespaces it was read from. A read takes several requests, so a write
    /// in between can hide a revision or pair a record with another revision's
    /// files. The server's own scan is not atomic, so this narrows that window
    /// and does not close it.
    pub(super) fn agrees_with(&self, namespace: &str, state: &[pb::SnapshotEntry]) -> Result<bool> {
        let mut decisions = BTreeMap::new();
        let mut documents = BTreeMap::new();
        for entry in state {
            let Some(id) = entry.entity.as_ref().and_then(|entity| entity.id.as_ref()) else {
                continue;
            };
            match entry.entity.as_ref().map(pb::EntityRef::kind) {
                Some(pb::EntityKind::Decision) => decisions.insert(key(id), &entry.content_hash),
                Some(pb::EntityKind::Document) => documents.insert(key(id), &entry.content_hash),
                _ => continue,
            };
        }
        let unread = self
            .missing(namespace)?
            .iter()
            .filter_map(|missing| missing.id.as_ref())
            .any(|id| documents.contains_key(&key(id)));
        Ok(!unread
            && same(namespace, &self.decisions, &decisions)?
            && same(namespace, &self.documents, &documents)?)
    }
}

/// Whether everything read is still there unchanged, and nothing else is in
/// the log's own namespace.
fn same(
    namespace: &str,
    read: &BTreeMap<Key, pb::Entity>,
    state: &BTreeMap<Key, &String>,
) -> Result<bool> {
    for (key, entity) in read {
        let hash = entity_content_hash(entity)?.to_hex();
        if state.get(key).is_none_or(|current| **current != hash) {
            return Ok(false);
        }
    }
    Ok(state
        .keys()
        .all(|key| key.0 != namespace || read.contains_key(key)))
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

/// A client that reads answers as large as the server sends them. The images
/// of one record can exceed the default limit.
pub fn unlimited(client: Client) -> Client {
    client
        .max_decoding_message_size(MAX_MESSAGE_BYTES)
        .max_encoding_message_size(MAX_MESSAGE_BYTES)
}

/// Read what the log needs from the client's branch.
pub async fn fetch(client: &Client, layout: &Layout) -> Result<Catalog> {
    let client = unlimited(client.clone());
    settled(|| {
        let mut client = client.clone();
        async move { read(&mut client, &layout.namespace).await }
    })
    .await
}

/// Read until what was read agrees with what Atlas reports right after it.
pub(super) async fn settled<F, R>(mut read: F) -> Result<Catalog>
where
    F: FnMut() -> R,
    R: std::future::Future<Output = Result<Option<Catalog>>>,
{
    for _ in 0..MAX_READS {
        if let Some(catalog) = read().await? {
            return Ok(catalog);
        }
    }
    Err(tonic::Status::unavailable(
        "the decision log kept changing while it was read; run the command again, and update it if Atlas is newer",
    )
    .into())
}

/// One read, or none when Atlas changed before it was complete.
async fn read(client: &mut Client, namespace: &str) -> Result<Option<Catalog>> {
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
        refuse_partial(namespace, page.snapshot_truncated)?;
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
        let missing = catalog.missing(namespace)?;
        catalog.extend(exact(client, &missing).await?);
    }

    let namespaces: BTreeSet<String> = catalog
        .documents
        .keys()
        .map(|(owner, ..)| owner.clone())
        .chain(
            catalog
                .missing(namespace)?
                .into_iter()
                .filter_map(|missing| Some(missing.id?.namespace)),
        )
        .chain([namespace.to_string()])
        .collect();
    let state = client
        .get_snapshot_id(pb::GetSnapshotIdRequest {
            namespaces: namespaces.into_iter().collect(),
            include_entries: true,
        })
        .await
        .context("GetSnapshotId failed")?
        .into_inner();
    refuse_partial(namespace, state.truncated)?;
    let agrees = catalog.agrees_with(namespace, &state.entries)?;
    Ok(agrees.then_some(catalog))
}

/// These entities, without the ones the client cannot see.
pub async fn exact(client: &mut Client, wanted: &[pb::EntityRef]) -> Result<Vec<pb::Entity>> {
    let mut found = Vec::new();
    for keys in wanted.chunks(PAGE_SIZE) {
        let page = client
            .batch_get_entities(pb::BatchGetEntitiesRequest {
                keys: keys.to_vec(),
                dense: false,
            })
            .await
            .context("BatchGetEntities failed")?
            .into_inner();
        found.extend(page.entities);
    }
    Ok(found)
}

fn refuse_partial(namespace: &str, truncated: bool) -> Result<()> {
    if truncated {
        crate::invalid_input!(
            "namespace {namespace:?} cannot be read completely: the server snapshot exceeds its entity cap"
        );
    }
    Ok(())
}
