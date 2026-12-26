//! Approval: which records only an approver may land on baseline, and what
//! exactly was approved. See `docs/explanation/authoring-decision-records.md`.

use std::collections::BTreeMap;

use pb::EntityKind;
use sha2::{Digest as _, Sha256};
use trogon_atlas_core::{
    agent_metadata, decision_document, fingerprint::entity_fingerprint, transcode::TranscodeError,
    BypassReason, ContentHash,
};
use trogon_atlas_proto as pb;

use crate::scope::NamespacePatterns;

const LANDING_DOMAIN: &[u8] = b"trogonatlas.approval.landing.v1\0";

/// The namespaces whose decision records reach baseline only through an
/// approved merge. Empty means the server requires no approval.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalPolicy(NamespacePatterns);

impl ApprovalPolicy {
    /// # Errors
    ///
    /// Propagates the message from [`NamespacePatterns::parse`].
    pub fn parse<S: AsRef<str>>(namespaces: &[S]) -> Result<Self, String> {
        NamespacePatterns::parse(namespaces).map(Self)
    }

    #[must_use]
    pub fn is_off(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether writing this entity on baseline takes an approver. A Document
    /// counts because it holds the text a Decision was approved with.
    #[must_use]
    pub fn governs(&self, kind: EntityKind, namespace: &str) -> bool {
        matches!(kind, EntityKind::Decision | EntityKind::Document) && self.0.matches_any(namespace)
    }

    /// The governed entities among `refs`, sorted and without repeats.
    #[must_use]
    pub fn governed<'a>(
        &self,
        refs: impl IntoIterator<Item = (EntityKind, &'a pb::Id)>,
    ) -> Vec<pb::EntityRef> {
        refs.into_iter()
            .filter(|(kind, id)| self.governs(*kind, &id.namespace))
            .map(|(kind, id)| (sort_key(kind, id), id))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .map(|((kind, ..), id)| pb::EntityRef {
                kind,
                id: Some(id.clone()),
            })
            .collect()
    }
}

impl std::fmt::Display for ApprovalPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_off() {
            f.write_str("off")
        } else {
            std::fmt::Display::fmt(&self.0, f)
        }
    }
}

/// The Documents that approving this entity vouches for: a record's text, or
/// the files a text lists.
///
/// # Errors
///
/// When the record profile or a selection cannot be read.
pub fn vouched_documents(entity: &pb::Entity) -> Result<Vec<pb::Id>, String> {
    match &entity.kind {
        Some(pb::entity::Kind::Decision(_)) => agent_metadata::record_source_document(entity)
            .map(|source| source.into_iter().collect())
            .map_err(|e| e.to_string()),
        Some(pb::entity::Kind::Document(document)) => document
            .related_content
            .iter()
            .filter_map(|related| related.document.as_ref())
            .map(|selection| {
                decision_document::document_owner(selection)
                    .map_err(|e| e.to_string())?
                    .id
                    .ok_or_else(|| "a listed file has no id".to_string())
            })
            .collect(),
        _ => Ok(Vec::new()),
    }
}

/// The namespaces a principal holds one approval permission in: approving
/// records there, or landing them without an approver.
///
/// Empty means none, the opposite of [`crate::scope::NamespaceScope`]: no
/// role implies either permission, so a registry written before the fields
/// existed grants them to nobody.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalGrant(NamespacePatterns);

impl ApprovalGrant {
    /// # Errors
    ///
    /// Propagates the message from [`NamespacePatterns::parse`].
    pub fn parse<S: AsRef<str>>(namespaces: &[S]) -> Result<Self, String> {
        NamespacePatterns::parse(namespaces).map(Self)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn covers(&self, namespace: &str) -> bool {
        self.0.matches_any(namespace)
    }

    /// The entities among `governed` this grant does not reach.
    #[must_use]
    pub fn uncovered(&self, governed: &[pb::EntityRef]) -> Vec<pb::EntityRef> {
        governed
            .iter()
            .filter(|entity| {
                !entity
                    .id
                    .as_ref()
                    .is_some_and(|id| self.covers(&id.namespace))
            })
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn to_strings(&self) -> Vec<String> {
        self.0.to_strings()
    }
}

/// What a merge request says about approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claimed {
    Nothing,
    /// The caller approves exactly the landing with this digest.
    Approval(ContentHash),
    /// The caller lands without an approver, for this reason.
    Bypass(BypassReason),
}

impl Claimed {
    /// # Errors
    ///
    /// A human-readable message when either field is malformed, or when both
    /// are set: one merge is approved or bypassed, never both.
    pub fn parse(approval_digest: &str, bypass_reason: &str) -> Result<Self, String> {
        match (approval_digest.is_empty(), bypass_reason.is_empty()) {
            (true, true) => Ok(Self::Nothing),
            (false, true) => approval_digest
                .parse()
                .map(Self::Approval)
                .map_err(|e| format!("approval_digest: {e}")),
            (true, false) => BypassReason::parse(bypass_reason)
                .map(Self::Bypass)
                .map_err(|e| format!("approval_bypass_reason: {e}")),
            (false, false) => Err(
                "approval_digest and approval_bypass_reason must not be set together".to_owned(),
            ),
        }
    }
}

/// One entity a merge would write (`Some`) or delete (`None`).
pub type LandingEntry<'a> = (EntityKind, &'a pb::Id, Option<&'a pb::Entity>);

/// Identity of everything a merge lands, independent of the order the branch
/// lists it in and of the rest of baseline.
///
/// # Errors
///
/// Only when the embedded schema itself cannot be read. A payload of a type
/// Atlas cannot resolve is covered as the bytes it holds.
pub fn landing_digest<'a>(
    entries: impl IntoIterator<Item = LandingEntry<'a>>,
) -> Result<ContentHash, TranscodeError> {
    let mut content = BTreeMap::new();
    for (kind, id, entity) in entries {
        let hash = entity.map(entity_fingerprint).transpose()?;
        content.insert(sort_key(kind, id), hash);
    }
    let mut hasher = Sha256::new();
    hasher.update(LANDING_DOMAIN);
    for ((kind, namespace, slug, version), hash) in content {
        hasher.update(kind.to_be_bytes());
        for part in [namespace, slug] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part.as_bytes());
        }
        hasher.update(version.to_be_bytes());
        match hash {
            Some(hash) => {
                hasher.update([1]);
                hasher.update(hash.as_bytes());
            }
            None => hasher.update([0]),
        }
    }
    Ok(ContentHash::from_bytes(hasher.finalize().into()))
}

fn sort_key(kind: EntityKind, id: &pb::Id) -> (i32, &str, &str, u64) {
    (kind as i32, &id.namespace, &id.slug, id.version)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn id(namespace: &str, slug: &str, version: u64) -> pb::Id {
        pb::Id {
            namespace: namespace.into(),
            slug: slug.into(),
            version,
        }
    }

    fn document(id: &pb::Id, title: &str) -> pb::Entity {
        pb::Entity {
            kind: Some(pb::entity::Kind::Document(pb::Document {
                id: Some(id.clone()),
                title: Some(pb::CatalogTitle {
                    value: title.into(),
                }),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    #[test]
    fn a_policy_governs_only_records_in_its_namespaces() {
        let policy = ApprovalPolicy::parse(&["adr", "team-*"]).unwrap();
        assert!(policy.governs(EntityKind::Decision, "adr"));
        assert!(policy.governs(EntityKind::Document, "team-a"));
        assert!(!policy.governs(EntityKind::Event, "adr"));
        assert!(!policy.governs(EntityKind::Decision, "orders"));
        assert!(!ApprovalPolicy::default().governs(EntityKind::Decision, "adr"));
    }

    #[test]
    fn an_empty_grant_covers_nothing() {
        assert!(!ApprovalGrant::default().covers("adr"));
        let grant = ApprovalGrant::parse(&["adr"]).unwrap();
        assert!(grant.covers("adr"));
        assert!(!grant.covers("adr-2"));
    }

    #[test]
    fn a_merge_is_approved_or_bypassed_but_never_both() {
        let digest = "ab".repeat(32);
        assert_eq!(Claimed::parse("", "").unwrap(), Claimed::Nothing);
        assert!(matches!(
            Claimed::parse(&digest, "").unwrap(),
            Claimed::Approval(_)
        ));
        assert!(matches!(
            Claimed::parse("", "bulk load").unwrap(),
            Claimed::Bypass(_)
        ));
        assert!(Claimed::parse(&digest, "bulk load").is_err());
        assert!(Claimed::parse("", "  ").is_err());
        assert!(Claimed::parse("nope", "").is_err());
    }

    #[test]
    fn a_landing_digest_ignores_order_and_moves_with_content() {
        let (a, b) = (id("adr", "0001", 1), id("adr", "0002", 1));
        let (first, second) = (document(&a, "First"), document(&b, "Second"));
        let digest = |entries: Vec<LandingEntry<'_>>| landing_digest(entries).unwrap();
        let both = digest(vec![
            (EntityKind::Document, &a, Some(&first)),
            (EntityKind::Document, &b, Some(&second)),
        ]);
        assert_eq!(
            both,
            digest(vec![
                (EntityKind::Document, &b, Some(&second)),
                (EntityKind::Document, &a, Some(&first)),
            ])
        );
        let edited = document(&b, "Edited");
        assert_ne!(
            both,
            digest(vec![
                (EntityKind::Document, &a, Some(&first)),
                (EntityKind::Document, &b, Some(&edited)),
            ])
        );
        assert_ne!(
            both,
            digest(vec![
                (EntityKind::Document, &a, Some(&first)),
                (EntityKind::Document, &b, None),
            ])
        );
        assert_ne!(both, digest(vec![(EntityKind::Document, &a, Some(&first))]));
    }
}
