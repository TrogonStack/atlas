//! What a merge lands, as one digest. The server binds an approval to it, and
//! a client can compute it from a branch diff to know what an approval covers.

use std::collections::BTreeMap;

use pb::EntityKind;
use sha2::{Digest as _, Sha256};
use trogon_atlas_proto as pb;

use crate::{fingerprint::entity_fingerprint, transcode::TranscodeError, ContentHash};

const LANDING_DOMAIN: &[u8] = b"trogonatlas.approval.landing.v1\0";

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

/// The order a landing lists its entities in.
#[must_use]
pub fn sort_key(kind: EntityKind, id: &pb::Id) -> (i32, &str, &str, u64) {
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
