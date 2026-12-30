//! Approval: which records only an approver may land on baseline, and what
//! exactly was approved. See `docs/explanation/authoring-decision-records.md`.

use std::collections::BTreeMap;

use pb::EntityKind;
pub use trogon_atlas_core::landing::landing_digest;
use trogon_atlas_core::{
    agent_metadata, decision_document, landing::sort_key, BypassReason, ContentHash,
};
use trogon_atlas_proto as pb;

use crate::scope::NamespacePatterns;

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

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
}
