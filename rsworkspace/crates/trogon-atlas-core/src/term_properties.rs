//! Field-grain bindings from a Term to the code-owned shapes that carry it.
//!
//! A binding names one field of a Schema, Event, Command, ReadModel or
//! Swimlane state by [`pb::PropertyPath`]. The vocabulary layer points at the
//! shape layer; the shape is never edited, so its nominal identity
//! (Decision #33) is untouched.

use std::collections::HashSet;

use prost::Message as _;
use trogon_atlas_proto::{self as pb, field_type, term_property_binding::Owner};

use crate::{business_data, schema, transcode::TranscodePool};

pub const MAX_PROPERTIES: usize = 64;

const FIELD_SPEC_MESSAGE: &str = "trogonatlas.eventmodel.v1alpha1.FieldSpec";
const FIELD_SHAPE_DOMAIN: &[u8] = b"atlas.glossary.term.property.field_shape.v1\0";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct BindingError(pub String);

fn fail<T>(message: impl Into<String>) -> Result<T, BindingError> {
    Err(BindingError(message.into()))
}

/// The kind and id a binding's owner names, when one is set.
#[must_use]
pub fn owner(binding: &pb::TermPropertyBinding) -> Option<(pb::EntityKind, Option<&pb::Id>)> {
    Some(match binding.owner.as_ref()? {
        Owner::Schema(value) => (pb::EntityKind::Schema, value.id.as_ref()),
        Owner::Event(value) => (pb::EntityKind::Event, value.id.as_ref()),
        Owner::Command(value) => (pb::EntityKind::Command, value.id.as_ref()),
        Owner::ReadModel(value) => (pb::EntityKind::ReadModel, value.id.as_ref()),
        Owner::Swimlane(value) => (pb::EntityKind::Swimlane, value.id.as_ref()),
    })
}

/// The owner oneof for `kind`, or `None` for a kind that carries no fields.
#[must_use]
pub fn owner_for(kind: pb::EntityKind, id: pb::Id) -> Option<Owner> {
    let id = Some(id);
    Some(match kind {
        pb::EntityKind::Schema => Owner::Schema(pb::SchemaRef { id }),
        pb::EntityKind::Event => Owner::Event(pb::EventRef { id }),
        pb::EntityKind::Command => Owner::Command(pb::CommandRef { id }),
        pb::EntityKind::ReadModel => Owner::ReadModel(pb::ReadModelRef { id }),
        pb::EntityKind::Swimlane => Owner::Swimlane(pb::SwimlaneRef { id }),
        _ => return None,
    })
}

/// The `from_field` suffix reference walks use for a binding's owner.
#[must_use]
pub fn owner_field(owner: &Owner) -> &'static str {
    match owner {
        Owner::Schema(_) => "schema",
        Owner::Event(_) => "event",
        Owner::Command(_) => "command",
        Owner::ReadModel(_) => "read_model",
        Owner::Swimlane(_) => "swimlane",
    }
}

pub(crate) fn owner_id_mut(binding: &mut pb::TermPropertyBinding) -> Option<&mut Option<pb::Id>> {
    Some(match binding.owner.as_mut()? {
        Owner::Schema(value) => &mut value.id,
        Owner::Event(value) => &mut value.id,
        Owner::Command(value) => &mut value.id,
        Owner::ReadModel(value) => &mut value.id,
        Owner::Swimlane(value) => &mut value.id,
    })
}

/// The fields an owner exposes to bindings, or `None` when its shape is a
/// message type that `pool` (the built-in types when absent) cannot resolve.
/// A missing schema is an empty shape, not an unevaluable one.
#[must_use]
pub fn owner_fields(
    entity: &pb::Entity,
    pool: Option<&TranscodePool>,
) -> Option<Vec<pb::FieldSpec>> {
    match entity.kind.as_ref()? {
        pb::entity::Kind::Schema(value) => Some(value.fields.clone()),
        pb::entity::Kind::Swimlane(value) => Some(value.state.clone()),
        kind @ (pb::entity::Kind::Event(_)
        | pb::entity::Kind::Command(_)
        | pb::entity::Kind::ReadModel(_)) => {
            let Some(any) = schema::kind_schema(kind) else {
                return Some(Vec::new());
            };
            if schema::is_schema(any) {
                return pb::Schema::decode(any.value.as_slice())
                    .ok()
                    .map(|value| value.fields);
            }
            let descriptor = match pool {
                Some(pool) => pool.message_descriptor(schema::type_name(any)),
                None => crate::transcode::message_descriptor(schema::type_name(any)),
            }
            .ok()?;
            schema::descriptor_fields_bounded(&descriptor, crate::glossary::MAX_MODEL_FIELDS).ok()
        }
        _ => None,
    }
}

fn strip_annotations(field: &mut pb::FieldSpec) {
    field.doc.clear();
    field.metadata.clear();
    if let Some(field_type::Kind::Object(object)) =
        field.r#type.as_mut().and_then(|value| value.kind.as_mut())
    {
        object.fields.iter_mut().for_each(strip_annotations);
    }
}

/// Digest of a field's shape: its name, type, `repeated` and `optional`.
/// Documentation and annotations are excluded so describing a field never
/// reports a bound term as stale.
pub fn field_shape(field: &pb::FieldSpec) -> Result<pb::ContentDigest, BindingError> {
    let mut shape = field.clone();
    strip_annotations(&mut shape);
    let value = crate::transcode::message_json_value(FIELD_SPEC_MESSAGE, &shape)
        .map_err(|_| BindingError("field shape is not representable".into()))?;
    let hash = crate::content_hash::domain_digest(FIELD_SHAPE_DOMAIN, &value)
        .map_err(|_| BindingError("field shape is not representable".into()))?;
    Ok(pb::ContentDigest {
        sha256: hash.to_hex(),
    })
}

fn exact(id: Option<&pb::Id>) -> bool {
    id.is_some_and(|id| {
        id.version > 0
            && crate::is_safe_id_component(&id.namespace)
            && crate::is_safe_id_component(&id.slug)
    })
}

/// Structural checks that need no store access. `namespace` is the Term's.
pub fn validate_binding(
    namespace: Option<&str>,
    binding: &pb::TermPropertyBinding,
) -> Result<(), BindingError> {
    let Some((_, id)) = owner(binding) else {
        return fail("owner is required");
    };
    if !exact(id) {
        return fail("owner needs an exact id");
    }
    if namespace.is_some_and(|namespace| id.is_some_and(|id| id.namespace != namespace)) {
        return fail("owner must be in the term's namespace");
    }
    let Some(path) = binding.path.as_ref() else {
        return fail("path is required");
    };
    if path.segments.is_empty() || path.segments.len() > business_data::MAX_SEGMENTS {
        return fail("path must contain 1 to 32 segments");
    }
    if path.segments.iter().any(|segment| {
        segment.name.is_empty() || segment.name.len() > business_data::MAX_SEGMENT_BYTES
    }) {
        return fail("path segment names must be 1 to 256 UTF-8 bytes");
    }
    if binding.owner_uid.trim().is_empty() || binding.owner_uid.len() > 128 {
        return fail("owner_uid must be 1 to 128 bytes");
    }
    if let Some(shape) = binding.field_shape.as_ref() {
        if shape.sha256.parse::<crate::ContentHash>().is_err() {
            return fail("field_shape must be a SHA-256 digest");
        }
    }
    Ok(())
}

/// [`validate_binding`] over every binding, plus the count bound and
/// uniqueness of each owner and path pair.
pub fn validate_properties(term: &pb::Term) -> Result<(), BindingError> {
    if term.properties.len() > MAX_PROPERTIES {
        return fail("a term carries at most 64 property bindings");
    }
    let namespace = term.id.as_ref().map(|id| id.namespace.as_str());
    let mut seen = HashSet::new();
    for (index, binding) in term.properties.iter().enumerate() {
        validate_binding(namespace, binding)
            .map_err(|error| BindingError(format!("properties[{index}]: {error}")))?;
        let key = (
            owner(binding).and_then(|(kind, id)| id.map(|id| pb::EntityKey::new(kind, id))),
            binding.path.as_ref().map(prost::Message::encode_to_vec),
        );
        if !seen.insert(key) {
            return fail(format!(
                "properties[{index}]: duplicates an earlier binding"
            ));
        }
    }
    Ok(())
}

/// What a binding resolves to against its current owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// The path resolves; `stale` holds the current shape when the pinned
    /// `field_shape` differs from it.
    Resolved {
        shape: pb::ContentDigest,
        stale: Option<pb::ContentDigest>,
    },
    /// The owner's shape is a message type that cannot be resolved here,
    /// so neither the path nor the shape can be checked.
    Unevaluable,
}

/// Check a binding against the stored owner it names.
pub fn resolve(
    binding: &pb::TermPropertyBinding,
    entity: &pb::Entity,
    pool: Option<&TranscodePool>,
) -> Result<Resolution, BindingError> {
    let Some((kind, id)) = owner(binding) else {
        return fail("owner is required");
    };
    if crate::entity_kind(entity) != Some(kind) || crate::entity_id(entity) != id {
        return fail("owner is not the bound entity");
    }
    let uid = entity
        .system
        .as_ref()
        .map(|system| system.uid.as_str())
        .unwrap_or_default();
    if uid.is_empty() || uid != binding.owner_uid {
        return fail("owner_uid does not match the owner's current incarnation");
    }
    let Some(path) = binding.path.as_ref() else {
        return fail("path is required");
    };
    let Some(fields) = owner_fields(entity, pool) else {
        return Ok(Resolution::Unevaluable);
    };
    let field =
        business_data::resolve_path(&fields, path).map_err(|error| BindingError(error.0))?;
    let shape = field_shape(field)?;
    let stale = binding
        .field_shape
        .as_ref()
        .filter(|pinned| **pinned != shape)
        .map(|_| shape.clone());
    Ok(Resolution::Resolved { shape, stale })
}

/// A binding to `path` on `entity` with the owner incarnation and, when
/// `pin_shape`, the current field shape filled in.
pub fn bind(
    entity: &pb::Entity,
    path: pb::PropertyPath,
    pin_shape: bool,
    pool: Option<&TranscodePool>,
) -> Result<pb::TermPropertyBinding, BindingError> {
    let kind =
        crate::entity_kind(entity).ok_or_else(|| BindingError("owner kind is required".into()))?;
    let id = crate::entity_id(entity)
        .cloned()
        .ok_or_else(|| BindingError("owner id is required".into()))?;
    let owner =
        owner_for(kind, id).ok_or_else(|| BindingError("owner kind carries no fields".into()))?;
    let mut binding = pb::TermPropertyBinding {
        owner: Some(owner),
        path: Some(path),
        owner_uid: entity
            .system
            .as_ref()
            .map(|system| system.uid.clone())
            .unwrap_or_default(),
        field_shape: None,
    };
    match resolve(&binding, entity, pool)? {
        Resolution::Resolved { shape, .. } => {
            if pin_shape {
                binding.field_shape = Some(shape);
            }
        }
        Resolution::Unevaluable if pin_shape => {
            return fail("owner shape cannot be resolved, so its field shape cannot be pinned");
        }
        Resolution::Unevaluable => {}
    }
    Ok(binding)
}

/// Move every binding owned by `from_id` to `target`, refreshing the pinned
/// incarnation and, where one was pinned, the field shape. Returns the
/// rewritten paths. A path that no longer resolves on `target` refuses the
/// move rather than leaving a binding that points at nothing.
pub fn retarget_properties(
    term: &mut pb::Term,
    from_kind: pb::EntityKind,
    from_id: &pb::Id,
    target: &pb::Entity,
    pool: Option<&TranscodePool>,
) -> Result<Vec<String>, BindingError> {
    let to_id = crate::entity_id(target);
    if to_id == Some(from_id) || crate::entity_kind(target) != Some(from_kind) {
        return Ok(Vec::new());
    }
    let mut updated = term.properties.clone();
    let mut rewritten = Vec::new();
    for (index, binding) in updated.iter_mut().enumerate() {
        if owner(binding) != Some((from_kind, Some(from_id))) {
            continue;
        }
        let path = binding.path.clone().unwrap_or_default();
        let moved = bind(target, path, binding.field_shape.is_some(), pool)
            .map_err(|error| BindingError(format!("properties[{index}]: {error}")))?;
        rewritten.push(format!(
            "properties[{index}].{}",
            moved.owner.as_ref().map_or("owner", owner_field)
        ));
        *binding = moved;
    }
    if !rewritten.is_empty() {
        term.properties = updated;
    }
    Ok(rewritten)
}
