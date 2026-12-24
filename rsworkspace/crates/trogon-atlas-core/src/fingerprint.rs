//! A digest of exactly what an entity holds, for telling whether the same
//! entity changed between two reads.
//!
//! [`crate::entity_content_hash`] renders JSON, so it has no answer for an
//! `Any` whose type the schema lacks. Atlas stores such payloads: tenant
//! types live in type libraries, and an annotation nobody declared is only a
//! warning. Resolving them first would also move the digest whenever a
//! library elsewhere changed. A fingerprint takes those payloads as the bytes
//! they are, so every stored entity has one and nothing in it is left out.

use std::collections::BTreeMap;

use prost_reflect::{DynamicMessage, MapKey, ReflectMessage as _, Value};
use sha2::{Digest as _, Sha256};
use trogon_atlas_proto::Entity;

use crate::{
    transcode::{TranscodeError, TranscodePool},
    ContentHash,
};

const FINGERPRINT_DOMAIN: &[u8] = b"trogonatlas.content.fingerprint.v1\0";

/// Fingerprint of one entity, ignoring the server-owned `system` block.
///
/// # Errors
///
/// Only when the embedded schema itself cannot be read.
pub fn entity_fingerprint(entity: &Entity) -> Result<ContentHash, TranscodeError> {
    let mut stripped = entity.clone();
    stripped.system = None;
    let message = TranscodePool::builtin()?.entity_dynamic(&stripped)?;
    let mut hasher = Sha256::new();
    hasher.update(FINGERPRINT_DOMAIN);
    hash_message(&mut hasher, &message);
    Ok(ContentHash::from_bytes(hasher.finalize().into()))
}

/// Fields go in number order and map entries in key order, because neither
/// has a fixed order on the wire.
fn hash_message(hasher: &mut Sha256, message: &DynamicMessage) {
    let fields: BTreeMap<u32, &Value> = message
        .fields()
        .map(|(field, value)| (field.number(), value))
        .collect();
    hash_len(hasher, fields.len());
    for (number, value) in fields {
        hasher.update(number.to_be_bytes());
        hash_value(hasher, value);
    }
    let mut unknown = Vec::new();
    for field in message.unknown_fields() {
        field.encode(&mut unknown);
    }
    hash_bytes(hasher, &unknown);
}

fn hash_value(hasher: &mut Sha256, value: &Value) {
    match value {
        Value::Bool(v) => hash_scalar(hasher, 1, &[u8::from(*v)]),
        Value::I32(v) => hash_scalar(hasher, 2, &v.to_be_bytes()),
        Value::I64(v) => hash_scalar(hasher, 3, &v.to_be_bytes()),
        Value::U32(v) => hash_scalar(hasher, 4, &v.to_be_bytes()),
        Value::U64(v) => hash_scalar(hasher, 5, &v.to_be_bytes()),
        Value::F32(v) => hash_scalar(hasher, 6, &v.to_bits().to_be_bytes()),
        Value::F64(v) => hash_scalar(hasher, 7, &v.to_bits().to_be_bytes()),
        Value::String(v) => hash_scalar(hasher, 8, v.as_bytes()),
        Value::Bytes(v) => hash_scalar(hasher, 9, v),
        Value::EnumNumber(v) => hash_scalar(hasher, 10, &v.to_be_bytes()),
        Value::Message(message) => {
            if let Some((type_url, payload)) = known_payload(message) {
                hash_scalar(hasher, 11, type_url.as_bytes());
                hash_message(hasher, &payload);
            } else {
                hasher.update([12]);
                hash_message(hasher, message);
            }
        }
        Value::List(items) => {
            hasher.update([13]);
            hash_len(hasher, items.len());
            for item in items {
                hash_value(hasher, item);
            }
        }
        Value::Map(entries) => {
            hasher.update([14]);
            hash_len(hasher, entries.len());
            for (key, value) in entries.iter().collect::<BTreeMap<_, _>>() {
                hash_value(hasher, &key_value(key));
                hash_value(hasher, value);
            }
        }
    }
}

/// The payload of an `Any` the schema knows, so re-encoding its maps in
/// another order does not read as a change.
fn known_payload(message: &DynamicMessage) -> Option<(String, DynamicMessage)> {
    let descriptor = message.descriptor();
    if descriptor.full_name() != "google.protobuf.Any" {
        return None;
    }
    let type_url = message.get_field_by_name("type_url")?.as_str()?.to_owned();
    let payload = message.get_field_by_name("value")?.as_bytes()?.clone();
    let known = descriptor
        .parent_pool()
        .get_message_by_name(type_url.rsplit('/').next()?)?;
    let payload = DynamicMessage::decode(known, payload).ok()?;
    Some((type_url, payload))
}

fn key_value(key: &MapKey) -> Value {
    match key {
        MapKey::Bool(v) => Value::Bool(*v),
        MapKey::I32(v) => Value::I32(*v),
        MapKey::I64(v) => Value::I64(*v),
        MapKey::U32(v) => Value::U32(*v),
        MapKey::U64(v) => Value::U64(*v),
        MapKey::String(v) => Value::String(v.clone()),
    }
}

fn hash_scalar(hasher: &mut Sha256, tag: u8, bytes: &[u8]) {
    hasher.update([tag]);
    hash_bytes(hasher, bytes);
}

fn hash_bytes(hasher: &mut Sha256, bytes: &[u8]) {
    hash_len(hasher, bytes.len());
    hasher.update(bytes);
}

fn hash_len(hasher: &mut Sha256, len: usize) {
    hasher.update((len as u64).to_be_bytes());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use prost::Message as _;
    use trogon_atlas_proto as pb;

    use super::*;

    fn event(title: &str, metadata: Vec<prost_types::Any>) -> Entity {
        Entity {
            system: None,
            kind: Some(pb::entity::Kind::Event(pb::Event {
                title: title.into(),
                metadata,
                ..Default::default()
            })),
        }
    }

    fn any(type_name: &str, value: Vec<u8>) -> prost_types::Any {
        prost_types::Any {
            type_url: format!("type.googleapis.com/{type_name}"),
            value,
        }
    }

    fn structure(keys: &[&str]) -> Vec<u8> {
        keys.iter()
            .flat_map(|key| {
                let mut one = prost_types::Struct::default();
                one.fields.insert(
                    (*key).into(),
                    prost_types::Value {
                        kind: Some(prost_types::value::Kind::BoolValue(true)),
                    },
                );
                one.encode_to_vec()
            })
            .collect()
    }

    fn of(entity: &Entity) -> ContentHash {
        entity_fingerprint(entity).unwrap()
    }

    #[test]
    fn content_moves_it_and_the_system_block_does_not() {
        let original = event("A", vec![]);
        let mut stamped = original.clone();
        stamped.system = Some(pb::SystemMeta {
            uid: "u".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        });
        assert_eq!(of(&original), of(&stamped));
        assert_ne!(of(&original), of(&event("B", vec![])));
    }

    #[test]
    fn an_unresolvable_payload_is_covered_byte_for_byte() {
        let with = |value: Vec<u8>| event("A", vec![any("acme.notes.v1.ReviewNote", value)]);
        assert_eq!(of(&with(vec![1, 2])), of(&with(vec![1, 2])));
        assert_ne!(of(&with(vec![1, 2])), of(&with(vec![1, 3])));
        assert_ne!(of(&with(vec![1, 2])), of(&event("A", vec![])));
        assert_ne!(
            of(&with(vec![1, 2])),
            of(&event(
                "A",
                vec![any("acme.notes.v2.ReviewNote", vec![1, 2])]
            ))
        );
        let nameless = |value| event("A", vec![any("", value)]);
        assert_ne!(of(&nameless(vec![1])), of(&nameless(vec![2])));
    }

    #[test]
    fn map_order_inside_a_known_payload_is_not_a_change() {
        let with = |keys: &[&str]| event("A", vec![any("google.protobuf.Struct", structure(keys))]);
        assert_ne!(structure(&["a", "b"]), structure(&["b", "a"]));
        assert_eq!(of(&with(&["a", "b"])), of(&with(&["b", "a"])));
        assert_ne!(of(&with(&["a", "b"])), of(&with(&["a", "c"])));
    }

    #[test]
    fn a_field_the_schema_does_not_know_is_still_covered() {
        let known = pb::OrphanAnnotation { doc: "kept".into() }.encode_to_vec();
        let mut extended = known.clone();
        extended.extend([0xfa, 0x7f, 0x01, 0x2a]);
        let name = "trogonatlas.eventmodel.v1alpha1.OrphanAnnotation";
        assert_ne!(
            of(&event("A", vec![any(name, known)])),
            of(&event("A", vec![any(name, extended)]))
        );
    }
}
