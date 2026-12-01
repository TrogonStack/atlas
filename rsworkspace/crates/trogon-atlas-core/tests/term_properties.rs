#![allow(clippy::unwrap_used)]

use trogon_atlas_core::{
    outbound_refs,
    refs::{retarget_refs, try_outbound_refs, try_retarget_refs},
    schema::pack_fields,
    term_properties::{
        bind, field_shape, resolve, retarget_properties, validate_properties, Resolution,
        MAX_PROPERTIES,
    },
};
use trogon_atlas_proto::{self as pb, entity, field_type, term_property_binding::Owner};

const OWNER_UID: &str = "019a0000-0000-7000-8000-000000000010";
const TARGET_UID: &str = "019a0000-0000-7000-8000-000000000011";

fn id(namespace: &str, slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: namespace.into(),
        slug: slug.into(),
        version,
    }
}

fn field(name: &str, kind: field_type::Kind) -> pb::FieldSpec {
    pb::FieldSpec {
        name: name.into(),
        r#type: Some(pb::FieldType { kind: Some(kind) }),
        ..Default::default()
    }
}

fn order_fields() -> Vec<pb::FieldSpec> {
    vec![
        field("total", field_type::Kind::Int(field_type::IntType {})),
        pb::FieldSpec {
            repeated: true,
            ..field(
                "lines",
                field_type::Kind::Object(field_type::ObjectType {
                    fields: vec![field(
                        "sku",
                        field_type::Kind::String(field_type::StringType {}),
                    )],
                }),
            )
        },
    ]
}

fn system(uid: &str) -> pb::SystemMeta {
    pb::SystemMeta {
        uid: uid.into(),
        ..Default::default()
    }
}

fn schema(version: u64, uid: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
    pb::Entity {
        kind: Some(entity::Kind::Schema(pb::Schema {
            id: Some(id("store", "order", version)),
            fields,
            ..Default::default()
        })),
        system: Some(system(uid)),
    }
}

fn event(schema: Option<prost_types::Any>) -> pb::Entity {
    pb::Entity {
        kind: Some(entity::Kind::Event(pb::Event {
            id: Some(id("store", "order-placed", 1)),
            schema,
            ..Default::default()
        })),
        system: Some(system(OWNER_UID)),
    }
}

fn path(segments: &[(&str, bool)]) -> pb::PropertyPath {
    pb::PropertyPath {
        segments: segments
            .iter()
            .map(|(name, repeated)| pb::PropertySegment {
                name: (*name).into(),
                repeated: *repeated,
            })
            .collect(),
    }
}

fn sku() -> pb::PropertyPath {
    path(&[("lines", true), ("sku", false)])
}

fn term(properties: Vec<pb::TermPropertyBinding>) -> pb::Term {
    pb::Term {
        id: Some(id("store", "stock-keeping-unit", 1)),
        title: "Stock keeping unit".into(),
        properties,
        ..Default::default()
    }
}

#[test]
fn bind_pins_owner_incarnation_and_field_shape_of_a_nested_path() {
    let owner = schema(1, OWNER_UID, order_fields());
    let binding = bind(&owner, sku(), true, None).unwrap();
    assert_eq!(binding.owner_uid, OWNER_UID);
    assert_eq!(
        binding.owner,
        Some(Owner::Schema(pb::SchemaRef {
            id: Some(id("store", "order", 1))
        }))
    );
    let expected = field_shape(&field(
        "sku",
        field_type::Kind::String(field_type::StringType {}),
    ))
    .unwrap();
    assert_eq!(binding.field_shape, Some(expected.clone()));
    assert_eq!(
        resolve(&binding, &owner, None).unwrap(),
        Resolution::Resolved {
            shape: expected,
            stale: None
        }
    );
    let unpinned = bind(&owner, sku(), false, None).unwrap();
    assert_eq!(unpinned.field_shape, None);
}

#[test]
fn field_shape_tracks_name_type_and_cardinality_but_not_descriptions() {
    let base = field("total", field_type::Kind::Int(field_type::IntType {}));
    let shape = field_shape(&base).unwrap();
    let described = pb::FieldSpec {
        doc: "Order total in minor units.".into(),
        metadata: vec![prost_types::Any {
            type_url: "type.googleapis.com/acme.Note".into(),
            value: vec![1, 2, 3],
        }],
        ..base.clone()
    };
    assert_eq!(field_shape(&described).unwrap(), shape);
    for changed in [
        pb::FieldSpec {
            name: "amount".into(),
            ..base.clone()
        },
        field("total", field_type::Kind::Float(field_type::FloatType {})),
        pb::FieldSpec {
            repeated: true,
            ..base.clone()
        },
        pb::FieldSpec {
            optional: true,
            ..base.clone()
        },
    ] {
        assert_ne!(field_shape(&changed).unwrap(), shape);
    }
    let nested = |doc: &str| {
        field(
            "lines",
            field_type::Kind::Object(field_type::ObjectType {
                fields: vec![pb::FieldSpec {
                    doc: doc.into(),
                    ..base.clone()
                }],
            }),
        )
    };
    assert_eq!(
        field_shape(&nested("first")).unwrap(),
        field_shape(&nested("second")).unwrap()
    );
}

#[test]
fn a_changed_field_reports_the_current_shape_as_stale() {
    let binding = bind(&schema(1, OWNER_UID, order_fields()), sku(), true, None).unwrap();
    let mut fields = order_fields();
    let Some(field_type::Kind::Object(lines)) = fields[1]
        .r#type
        .as_mut()
        .and_then(|value| value.kind.as_mut())
    else {
        panic!("object field");
    };
    lines.fields[0].r#type = Some(pb::FieldType {
        kind: Some(field_type::Kind::Uuid(field_type::UuidType { version: 7 })),
    });
    let changed = schema(1, OWNER_UID, fields);
    let Resolution::Resolved { shape, stale } = resolve(&binding, &changed, None).unwrap() else {
        panic!("resolved");
    };
    assert_eq!(stale, Some(shape.clone()));
    assert_ne!(Some(shape), binding.field_shape);
}

#[test]
fn resolution_refuses_another_incarnation_owner_or_an_unresolved_path() {
    let owner = schema(1, OWNER_UID, order_fields());
    let binding = bind(&owner, sku(), false, None).unwrap();
    let recreated = schema(1, TARGET_UID, order_fields());
    assert!(resolve(&binding, &recreated, None)
        .unwrap_err()
        .0
        .contains("owner_uid"));
    assert!(resolve(&binding, &schema(2, OWNER_UID, order_fields()), None).is_err());
    assert!(resolve(&binding, &event(None), None).is_err());
    let missing = pb::TermPropertyBinding {
        path: Some(path(&[("lines", true), ("price", false)])),
        ..binding.clone()
    };
    assert!(resolve(&missing, &owner, None).is_err());
    let cardinality = pb::TermPropertyBinding {
        path: Some(path(&[("lines", false), ("sku", false)])),
        ..binding.clone()
    };
    assert!(resolve(&cardinality, &owner, None).is_err());
    assert!(bind(&owner, path(&[("price", false)]), false, None).is_err());
}

#[test]
fn inline_event_shapes_and_swimlane_state_resolve() {
    let placed = event(Some(pack_fields(order_fields())));
    let binding = bind(&placed, path(&[("total", false)]), true, None).unwrap();
    assert!(matches!(binding.owner, Some(Owner::Event(_))));
    assert!(matches!(
        resolve(&binding, &placed, None).unwrap(),
        Resolution::Resolved { stale: None, .. }
    ));
    let lane = pb::Entity {
        kind: Some(entity::Kind::Swimlane(pb::Swimlane {
            id: Some(id("store", "orders", 1)),
            state: order_fields(),
            ..Default::default()
        })),
        system: Some(system(OWNER_UID)),
    };
    let binding = bind(&lane, sku(), true, None).unwrap();
    assert!(matches!(binding.owner, Some(Owner::Swimlane(_))));
    assert!(bind(&event(None), path(&[("total", false)]), false, None).is_err());
}

#[test]
fn type_library_shapes_are_unevaluable_without_a_resolver() {
    let placed = event(Some(prost_types::Any {
        type_url: "type.googleapis.com/acme.orders.v1.OrderPlaced".into(),
        value: Vec::new(),
    }));
    assert!(bind(&placed, path(&[("total", false)]), true, None).is_err());
    let binding = bind(&placed, path(&[("total", false)]), false, None).unwrap();
    assert_eq!(binding.owner_uid, OWNER_UID);
    assert_eq!(
        resolve(&binding, &placed, None).unwrap(),
        Resolution::Unevaluable
    );
}

#[test]
fn structural_validation_rejects_unbound_foreign_and_duplicate_bindings() {
    let valid = bind(&schema(1, OWNER_UID, order_fields()), sku(), true, None).unwrap();
    assert!(validate_properties(&term(vec![valid.clone()])).is_ok());
    let invalid = [
        pb::TermPropertyBinding {
            owner: None,
            ..valid.clone()
        },
        pb::TermPropertyBinding {
            owner: Some(Owner::Schema(pb::SchemaRef {
                id: Some(id("billing", "order", 1)),
            })),
            ..valid.clone()
        },
        pb::TermPropertyBinding {
            owner: Some(Owner::Schema(pb::SchemaRef {
                id: Some(id("store", "order", 0)),
            })),
            ..valid.clone()
        },
        pb::TermPropertyBinding {
            path: None,
            ..valid.clone()
        },
        pb::TermPropertyBinding {
            path: Some(pb::PropertyPath::default()),
            ..valid.clone()
        },
        pb::TermPropertyBinding {
            owner_uid: " ".into(),
            ..valid.clone()
        },
        pb::TermPropertyBinding {
            field_shape: Some(pb::ContentDigest {
                sha256: "not-a-digest".into(),
            }),
            ..valid.clone()
        },
    ];
    for binding in invalid {
        let error = validate_properties(&term(vec![binding])).unwrap_err();
        assert!(error.0.starts_with("properties[0]: "), "{error}");
    }
    let duplicate = validate_properties(&term(vec![valid.clone(), valid.clone()])).unwrap_err();
    assert!(duplicate.0.starts_with("properties[1]: "), "{duplicate}");
    let distinct = pb::TermPropertyBinding {
        path: Some(path(&[("total", false)])),
        ..valid.clone()
    };
    assert!(validate_properties(&term(vec![valid.clone(), distinct])).is_ok());
    let too_many = (0..=MAX_PROPERTIES)
        .map(|index| pb::TermPropertyBinding {
            path: Some(path(&[(&format!("field{index}"), false)])),
            ..valid.clone()
        })
        .collect();
    assert!(validate_properties(&term(too_many)).is_err());
}

#[test]
fn property_owners_participate_in_reference_discovery() {
    let binding = bind(&schema(1, OWNER_UID, order_fields()), sku(), true, None).unwrap();
    let owner = pb::Entity {
        kind: Some(entity::Kind::Term(term(vec![binding]))),
        ..Default::default()
    };
    for references in [outbound_refs(&owner), try_outbound_refs(&owner).unwrap()] {
        assert_eq!(references.len(), 1);
        assert_eq!(references[0].from_field, "properties[0].schema");
        assert_eq!(references[0].to_kind, Some(pb::EntityKind::Schema));
        assert_eq!(references[0].to_id, id("store", "order", 1));
    }
}

#[test]
fn generic_retarget_rewrites_only_the_matching_owner_id() {
    let schema_binding = bind(&schema(1, OWNER_UID, order_fields()), sku(), true, None).unwrap();
    let event_binding = bind(
        &event(Some(pack_fields(order_fields()))),
        path(&[("total", false)]),
        false,
        None,
    )
    .unwrap();
    let mut owner = pb::Entity {
        kind: Some(entity::Kind::Term(term(vec![
            schema_binding.clone(),
            event_binding.clone(),
        ]))),
        ..Default::default()
    };
    let mut attempted = owner.clone();
    let changed = try_retarget_refs(
        &mut attempted,
        pb::EntityKind::Schema,
        &id("store", "order", 1),
        &id("store", "order", 2),
    )
    .unwrap();
    assert_eq!(changed, vec!["properties[0].schema"]);
    let changed = retarget_refs(
        &mut owner,
        pb::EntityKind::Schema,
        &id("store", "order", 1),
        &id("store", "order", 2),
    );
    assert_eq!(changed, vec!["properties[0].schema"]);
    assert_eq!(owner, attempted);
    let Some(entity::Kind::Term(value)) = &owner.kind else {
        panic!("term");
    };
    assert_eq!(
        value.properties[0].owner,
        Some(Owner::Schema(pb::SchemaRef {
            id: Some(id("store", "order", 2))
        }))
    );
    assert_eq!(value.properties[0].owner_uid, schema_binding.owner_uid);
    assert_eq!(value.properties[1], event_binding);
}

#[test]
fn property_retarget_repins_the_target_incarnation_and_shape() {
    let binding = bind(&schema(1, OWNER_UID, order_fields()), sku(), true, None).unwrap();
    let mut value = term(vec![binding.clone()]);
    let mut fields = order_fields();
    fields[0].doc = "Order total.".into();
    let target = schema(2, TARGET_UID, fields);
    let changed = retarget_properties(
        &mut value,
        pb::EntityKind::Schema,
        &id("store", "order", 1),
        &target,
        None,
    )
    .unwrap();
    assert_eq!(changed, vec!["properties[0].schema"]);
    assert_eq!(value.properties[0].owner_uid, TARGET_UID);
    assert_eq!(value.properties[0].field_shape, binding.field_shape);
    assert!(matches!(
        resolve(&value.properties[0], &target, None).unwrap(),
        Resolution::Resolved { stale: None, .. }
    ));

    let mut value = term(vec![binding.clone()]);
    let unrelated = retarget_properties(
        &mut value,
        pb::EntityKind::Schema,
        &id("store", "invoice", 1),
        &target,
        None,
    )
    .unwrap();
    assert_eq!(unrelated, Vec::<String>::new());
    assert_eq!(value.properties[0], binding);

    let without_lines = schema(2, TARGET_UID, order_fields()[..1].to_vec());
    let error = retarget_properties(
        &mut value,
        pb::EntityKind::Schema,
        &id("store", "order", 1),
        &without_lines,
        None,
    )
    .unwrap_err();
    assert!(error.0.starts_with("properties[0]"), "{error}");
    assert_eq!(value.properties[0], binding);
}
