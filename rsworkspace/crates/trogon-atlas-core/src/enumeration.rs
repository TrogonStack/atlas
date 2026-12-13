//! Named Enumeration entities and EnumType.ref resolution.
//!
//! Inline `EnumType.values` stay valid when `ref` is unset. When `ref` is
//! set, `values` must be empty and the named Enumeration supplies the set.

use std::collections::HashSet;

use trogon_atlas_proto::{entity, field_type, Entity, Enumeration, FieldSpec, Id};

use crate::schema;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("{0}")]
pub struct EnumerationError(pub String);

/// A FieldSpec enumeration occurrence, including nested object fields.
#[derive(Debug, Clone)]
pub struct EnumOccurrence {
    pub path: String,
    pub enum_type: field_type::EnumType,
}

/// Write-time shape: named Enumerations declare a non-empty value set, and
/// a field that names an Enumeration does not also carry inline values.
pub fn validate_values(entity: &Entity) -> Result<(), EnumerationError> {
    if let Some(entity::Kind::Enumeration(enumeration)) = entity.kind.as_ref() {
        if enumeration.values.is_empty() {
            return Err(EnumerationError(
                "enumeration.values must declare at least one value".into(),
            ));
        }
        if enumeration
            .values
            .iter()
            .any(|value| value.trim().is_empty())
        {
            return Err(EnumerationError(
                "enumeration.values entries must be non-empty".into(),
            ));
        }
        let unique: HashSet<&str> = enumeration.values.iter().map(String::as_str).collect();
        if unique.len() != enumeration.values.len() {
            return Err(EnumerationError("enumeration.values must be unique".into()));
        }
    }
    for occurrence in entity_enum_occurrences(entity) {
        validate_enum_type(&occurrence.enum_type)
            .map_err(|error| EnumerationError(format!("{}: {error}", occurrence.path)))?;
    }
    Ok(())
}

pub fn validate_enum_type(enum_type: &field_type::EnumType) -> Result<(), EnumerationError> {
    if enum_type.r#ref.is_some() && !enum_type.values.is_empty() {
        return Err(EnumerationError(
            "enum values must be empty when ref is set".into(),
        ));
    }
    if let Some(enumeration_ref) = enum_type.r#ref.as_ref() {
        if enumeration_ref.id.is_none() {
            return Err(EnumerationError("enum ref id is required".into()));
        }
    }
    Ok(())
}

/// Values an EnumType claims. Inline lists return `values`. Named refs
/// resolve through `lookup`; a missing target yields `None`.
pub fn resolved_values<'a>(
    enum_type: &'a field_type::EnumType,
    lookup: impl Fn(&Id) -> Option<&'a Enumeration>,
) -> Option<&'a [String]> {
    if let Some(id) = enum_type.r#ref.as_ref().and_then(|r| r.id.as_ref()) {
        return lookup(id).map(|enumeration| enumeration.values.as_slice());
    }
    Some(enum_type.values.as_slice())
}

pub fn entity_enum_occurrences(entity: &Entity) -> Vec<EnumOccurrence> {
    let mut out = Vec::new();
    match entity.kind.as_ref() {
        Some(entity::Kind::Event(x)) => {
            collect_fields(
                &schema::schema_fields(x.schema.as_ref()),
                "schema.fields",
                &mut out,
            );
        }
        Some(entity::Kind::Command(x)) => {
            collect_fields(
                &schema::schema_fields(x.schema.as_ref()),
                "schema.fields",
                &mut out,
            );
        }
        Some(entity::Kind::ReadModel(x)) => {
            collect_fields(
                &schema::schema_fields(x.schema.as_ref()),
                "schema.fields",
                &mut out,
            );
        }
        Some(entity::Kind::Schema(x)) => collect_fields(&x.fields, "fields", &mut out),
        Some(entity::Kind::Swimlane(x)) => collect_fields(&x.state, "state", &mut out),
        _ => {}
    }
    out
}

fn collect_fields(fields: &[FieldSpec], prefix: &str, out: &mut Vec<EnumOccurrence>) {
    collect_fields_depth(fields, prefix, out, 0);
}

fn collect_fields_depth(
    fields: &[FieldSpec],
    prefix: &str,
    out: &mut Vec<EnumOccurrence>,
    depth: usize,
) {
    if depth >= 32 {
        return;
    }
    for (i, field) in fields.iter().enumerate() {
        let path = format!("{prefix}[{i}]");
        match field.r#type.as_ref().and_then(|t| t.kind.as_ref()) {
            Some(field_type::Kind::Enumeration(enum_type)) => out.push(EnumOccurrence {
                path: format!("{path}.enumeration"),
                enum_type: enum_type.clone(),
            }),
            Some(field_type::Kind::Object(object)) => {
                collect_fields_depth(
                    &object.fields,
                    &format!("{path}.type.object.fields"),
                    out,
                    depth + 1,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use trogon_atlas_proto::{field_type, EnumerationRef, FieldType, Schema};

    use super::*;

    fn id(slug: &str) -> Id {
        Id {
            namespace: "shop".into(),
            slug: slug.into(),
            version: 1,
        }
    }

    #[test]
    fn named_enum_resolves_values_from_enumeration() {
        let enumeration = Enumeration {
            id: Some(id("status")),
            values: vec!["open".into(), "closed".into()],
            ..Default::default()
        };
        let enum_type = field_type::EnumType {
            values: Vec::new(),
            r#ref: Some(EnumerationRef {
                id: Some(id("status")),
            }),
        };
        assert_eq!(
            resolved_values(&enum_type, |target| {
                (target == enumeration.id.as_ref().unwrap()).then_some(&enumeration)
            }),
            Some(&["open".to_string(), "closed".to_string()][..])
        );
    }

    #[test]
    fn inline_enum_keeps_its_values() {
        let enum_type = field_type::EnumType {
            values: vec!["a".into(), "b".into()],
            r#ref: None,
        };
        assert_eq!(
            resolved_values(&enum_type, |_| None),
            Some(&["a".to_string(), "b".to_string()][..])
        );
    }

    #[test]
    fn ref_with_inline_values_is_rejected() {
        let enum_type = field_type::EnumType {
            values: vec!["open".into()],
            r#ref: Some(EnumerationRef {
                id: Some(id("status")),
            }),
        };
        assert!(validate_enum_type(&enum_type).is_err());
    }

    #[test]
    fn schema_enum_ref_is_an_occurrence() {
        let entity = Entity {
            system: None,
            kind: Some(entity::Kind::Schema(Schema {
                id: Some(id("order")),
                fields: vec![FieldSpec {
                    name: "status".into(),
                    r#type: Some(FieldType {
                        kind: Some(field_type::Kind::Enumeration(field_type::EnumType {
                            values: Vec::new(),
                            r#ref: Some(EnumerationRef {
                                id: Some(id("status")),
                            }),
                        })),
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            })),
        };
        let occurrences = entity_enum_occurrences(&entity);
        assert_eq!(occurrences.len(), 1);
        assert_eq!(occurrences[0].path, "fields[0].enumeration");
        assert!(validate_values(&entity).is_ok());
    }
}
