//! Approval: which records only an approver may land on baseline, and what
//! exactly was approved. See `docs/explanation/authoring-decision-records.md`.

use std::collections::BTreeMap;

use pb::EntityKind;
use sha2::{Digest as _, Sha256};
use trogon_atlas_core::{fingerprint::entity_fingerprint, transcode::TranscodeError, ContentHash};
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

/// The namespaces a principal may approve records in.
///
/// Empty means none, the opposite of [`crate::scope::NamespaceScope`]: no
/// role implies approval, so a registry written before the field existed
/// grants it to nobody.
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

    #[must_use]
    pub fn to_strings(&self) -> Vec<String> {
        self.0.to_strings()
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
