use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{ensure, Context as _, Result};
use serde_json::{json, Value};
use trogon_atlas_client::{client::Client, failure::invalid_input, manifest::entity_json_value};
use trogon_atlas_core::{entity_id, entity_kind, is_safe_id_component, schema};
use trogon_atlas_proto::{self as pb, branch_diff_entry::Status, entity::Kind, EntityKind};

use super::ModelPins;

pub(super) async fn load(
    baseline: &mut Client,
    candidate: &mut Client,
    domain: &pb::Id,
    model: &pb::Id,
    pins: &ModelPins,
) -> Result<Value> {
    let (before, after) = tokio::try_join!(
        read_board(baseline, domain, model, pins, Side::Baseline),
        read_board(candidate, domain, model, pins, Side::Proposal),
    )?;
    compare(&before, &after, pins)
}

#[derive(Clone, Copy)]
enum Side {
    Baseline,
    Proposal,
}

fn delta_status(pins: &ModelPins, key: &str) -> Option<Status> {
    pins.deltas
        .get(key)
        .and_then(|pin| Status::try_from(pin.status).ok())
}

async fn read_board(
    client: &mut Client,
    domain: &pb::Id,
    model: &pb::Id,
    pins: &ModelPins,
    side: Side,
) -> Result<Board> {
    let mut page_token = String::new();
    let mut seen = HashSet::new();
    let mut selected = None;
    loop {
        let page = client
            .list_entities_by_domain(pb::ListEntitiesByDomainRequest {
                domain_id: Some(domain.clone()),
                kinds: vec![EntityKind::EventModel as i32],
                page_token,
                latest_versions_only: false,
                ..Default::default()
            })
            .await
            .context("ListEntitiesByDomain failed")?
            .into_inner();
        ensure!(!page.snapshot_truncated, "Incomplete domain listing");
        for entity in page.entities {
            let Some(Kind::EventModel(em)) = entity.kind else {
                anyhow::bail!("Expected only Event Models in domain listing");
            };
            if em.id.as_ref() == Some(model) {
                ensure!(
                    selected.is_none(),
                    "Duplicate Event Model in domain listing"
                );
                selected = Some(em);
            }
        }
        page_token = page.next_page_token;
        if page_token.is_empty() {
            break;
        }
        ensure!(
            seen.insert(page_token.clone()),
            "Repeated domain page token"
        );
    }
    let Some(selected) = selected else {
        return Ok(Board::default());
    };
    let response = client
        .get_event_model_projection(pb::GetEventModelProjectionRequest {
            id: Some(model.clone()),
            include_cross_model: false,
            ..Default::default()
        })
        .await
        .context("GetEventModelProjection failed")?
        .into_inner();
    ensure!(!response.truncated, "Incomplete Event Model projection");
    let projection = response
        .projection
        .context("Missing Event Model projection")?;
    if projection.event_model.as_ref() != Some(&selected) {
        return Err(super::StalePreview.into());
    }
    project(selected, projection.entities, pins, side)
}

#[derive(Default)]
struct Board {
    entities: Vec<Value>,
    // Branch revisions use canonical snake_case kinds. Studio keys use the
    // proto JSON oneof field, including the same exact numeric version.
    keys: BTreeMap<String, String>,
}

impl Board {
    fn push(&mut self, kind: Kind) -> Result<()> {
        let entity = pb::Entity {
            kind: Some(kind),
            system: None,
        };
        let id = entity_id(&entity).context("Missing board entity ID")?;
        let kind = entity_kind(&entity).context("Missing board entity kind")?;
        let wire = entity_json_value(&entity)?;
        let field = wire
            .as_object()
            .and_then(|obj| obj.keys().next())
            .context("Missing board payload")?;
        let key = format!("{field}:{}/{}@{}", id.namespace, id.slug, id.version);
        self.keys.insert(pb::canonical::id_string(kind, id), key);
        self.entities.push(wire);
        Ok(())
    }
}

fn compare(before: &Board, after: &Board, pins: &ModelPins) -> Result<Value> {
    if before.entities.is_empty() && after.entities.is_empty() {
        return Err(invalid_input(
            "The selected Event Model is outside the selected domain or unavailable",
        ));
    }
    let mut changes = Vec::new();
    for (canonical, key) in before.keys.iter().chain(
        after
            .keys
            .iter()
            .filter(|(k, _)| !before.keys.contains_key(*k)),
    ) {
        let status = match delta_status(pins, canonical) {
            Some(
                Status::ConflictEditEdit | Status::ConflictDeleteEdit | Status::ConflictEditDelete,
            ) => "conflict",
            _ if !before.keys.contains_key(canonical) => "added",
            _ if !after.keys.contains_key(canonical) => "deleted",
            Some(Status::Changed) => "changed",
            _ => continue,
        };
        changes.push(json!({"key": key, "status": status}));
    }
    if changes.is_empty() {
        return Err(invalid_input(
            "No changes affect this Event Model in the selected domain",
        ));
    }
    Ok(json!({"before": before.entities, "after": after.entities, "changes": changes}))
}

fn project(
    root: pb::EventModel,
    mut entities: HashMap<String, pb::Entity>,
    pins: &ModelPins,
    side: Side,
) -> Result<Board> {
    let id = root.id.context("Missing Event Model ID")?;
    let mut included = HashSet::new();
    let mut members = Vec::new();
    let mut payloads = Vec::new();
    // A projection can also contain transitive references. Only a declared,
    // local board member authorizes rendering its title and structure.
    for member in root.members {
        let kind = member.kind();
        let target = member
            .id
            .as_ref()
            .context("Missing Event Model member ID")?;
        if target.namespace != id.namespace
            || !matches!(
                kind,
                EntityKind::Event
                    | EntityKind::Command
                    | EntityKind::ReadModel
                    | EntityKind::Processor
                    | EntityKind::Ui
                    | EntityKind::Persona
                    | EntityKind::Swimlane
                    | EntityKind::CommandSlice
                    | EntityKind::ReadModelSlice
                    | EntityKind::AutomationSlice
                    | EntityKind::UiSlice
                    | EntityKind::Storyboard
                    | EntityKind::Screen
            )
        {
            continue;
        }
        ensure!(
            is_safe_id_component(&target.slug) && target.version > 0,
            "Invalid Event Model member ID"
        );
        let identity = pb::EntityKey::new(kind, target);
        if !included.contains(&identity) {
            let key = identity.to_string();
            let Some(entity) = entities.remove(&key) else {
                // A branch can delete an entity before updating its model's
                // member list. Only the exact pinned delta explains a gap.
                if matches!(
                    (side, delta_status(pins, &key)),
                    (
                        Side::Proposal,
                        Some(Status::Deleted | Status::ConflictEditDelete)
                    ) | (
                        Side::Baseline,
                        Some(Status::Added | Status::ConflictDeleteEdit)
                    )
                ) {
                    continue;
                }
                return Err(invalid_input(format!(
                    "Missing declared Event Model member {key}"
                )));
            };
            ensure!(
                entity_id(&entity) == Some(target) && entity_kind(&entity) == Some(kind),
                "Unexpected Event Model member"
            );
            included.insert(identity);
            payloads.push(entity.kind.context("Missing member kind")?);
        }
        members.push(member);
    }
    let mut board = Board::default();
    board.push(Kind::EventModel(pb::EventModel {
        id: Some(id),
        title: root.title,
        members,
        ..Default::default()
    }))?;
    for payload in payloads {
        board.push(board_member(payload, &included)?)?;
    }
    Ok(board)
}

fn field_names(fields: Vec<pb::FieldSpec>) -> Vec<pb::FieldSpec> {
    fields
        .into_iter()
        .map(|field| pb::FieldSpec {
            name: field.name,
            ..Default::default()
        })
        .collect()
}

// Construct new messages before transcoding. Arbitrary packed metadata,
// scenario payloads, source links and connection identities never enter JSON.
fn board_member(kind: Kind, included: &HashSet<pb::EntityKey>) -> Result<Kind> {
    use pb::storyboard_entry::{AutomationObserver, HumanObserver, Observer};

    let visible = |kind, id: &Option<pb::Id>| {
        id.as_ref()
            .is_some_and(|id| included.contains(&pb::EntityKey::new(kind, id)))
    };
    let native = schema::kind_schema(&kind).filter(|any| schema::is_schema(any));
    let fields = field_names(schema::schema_fields(native));
    let schema = (!fields.is_empty()).then(|| schema::pack_fields(fields));
    let event = |edge: pb::EventEdge| {
        let target = edge.event.filter(|r| visible(EntityKind::Event, &r.id))?;
        Some(pb::EventEdge {
            event: Some(target),
            ..Default::default()
        })
    };
    let command = |edge: pb::CommandEdge| {
        let target = edge
            .command
            .filter(|r| visible(EntityKind::Command, &r.id))?;
        Some(pb::CommandEdge {
            command: Some(target),
            ..Default::default()
        })
    };
    let read_model = |edge: pb::ReadModelEdge| {
        let target = edge
            .read_model
            .filter(|r| visible(EntityKind::ReadModel, &r.id))?;
        Some(pb::ReadModelEdge {
            read_model: Some(target),
            ..Default::default()
        })
    };
    let persona = |edge: pb::PersonaEdge| {
        let target = edge
            .persona
            .filter(|r| visible(EntityKind::Persona, &r.id))?;
        Some(pb::PersonaEdge {
            persona: Some(target),
            ..Default::default()
        })
    };
    let ui = |edge: pb::UiEdge| {
        let target = edge.ui.filter(|r| visible(EntityKind::Ui, &r.id))?;
        Some(pb::UiEdge {
            ui: Some(target),
            ..Default::default()
        })
    };
    let processor = |edge: pb::ProcessorEdge| {
        let target = edge
            .processor
            .filter(|r| visible(EntityKind::Processor, &r.id))?;
        Some(pb::ProcessorEdge {
            processor: Some(target),
            ..Default::default()
        })
    };
    Ok(match kind {
        Kind::Event(x) => Kind::Event(pb::Event {
            id: x.id,
            title: x.title,
            swimlane: x.swimlane.filter(|r| visible(EntityKind::Swimlane, &r.id)),
            schema,
            ..Default::default()
        }),
        Kind::Command(x) => Kind::Command(pb::Command {
            id: x.id,
            title: x.title,
            swimlane: x.swimlane.filter(|r| visible(EntityKind::Swimlane, &r.id)),
            schema,
            ..Default::default()
        }),
        Kind::ReadModel(x) => Kind::ReadModel(pb::ReadModel {
            id: x.id,
            title: x.title,
            source_events: x
                .source_events
                .into_iter()
                .filter(|r| visible(EntityKind::Event, &r.id))
                .collect(),
            schema,
            ..Default::default()
        }),
        Kind::Processor(x) => Kind::Processor(pb::Processor {
            id: x.id,
            title: x.title,
            ..Default::default()
        }),
        Kind::Persona(x) => Kind::Persona(pb::Persona {
            id: x.id,
            title: x.title,
            ..Default::default()
        }),
        Kind::Ui(x) => Kind::Ui(pb::Ui {
            id: x.id,
            title: x.title,
            slot: x.slot.filter(|s| {
                s.screen
                    .as_ref()
                    .is_some_and(|r| visible(EntityKind::Screen, &r.id))
            }),
            transitions: x
                .transitions
                .into_iter()
                .filter(|t| {
                    t.to.as_ref()
                        .is_some_and(|r| visible(EntityKind::Ui, &r.id))
                })
                .map(|t| pb::ui::Transition {
                    to: t.to,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        Kind::Screen(x) => Kind::Screen(pb::Screen {
            id: x.id,
            title: x.title,
            slots: x
                .slots
                .into_iter()
                .map(|s| pb::Slot {
                    name: s.name,
                    required: s.required,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        Kind::Swimlane(x) => Kind::Swimlane(pb::Swimlane {
            id: x.id,
            title: x.title,
            order: x.order,
            state: field_names(x.state),
            transitions: x
                .transitions
                .into_iter()
                .filter(|t| {
                    t.after
                        .as_ref()
                        .is_some_and(|r| visible(EntityKind::Event, &r.id))
                })
                .map(|t| pb::swimlane::Transition {
                    after: t.after,
                    next: t
                        .next
                        .into_iter()
                        .filter(|next| {
                            next.event
                                .as_ref()
                                .is_some_and(|r| visible(EntityKind::Event, &r.id))
                        })
                        .map(|next| pb::swimlane::transition::Next {
                            event: next.event,
                            ..Default::default()
                        })
                        .collect(),
                })
                .collect(),
            ..Default::default()
        }),
        Kind::CommandSlice(x) => Kind::CommandSlice(pb::CommandSlice {
            id: x.id,
            title: x.title,
            persona: x.persona.and_then(persona),
            ui: x.ui.and_then(ui),
            command: x.command.and_then(command),
            emitted_events: x.emitted_events.into_iter().filter_map(event).collect(),
            ..Default::default()
        }),
        Kind::ReadModelSlice(x) => Kind::ReadModelSlice(pb::ReadModelSlice {
            id: x.id,
            title: x.title,
            source_events: x.source_events.into_iter().filter_map(event).collect(),
            read_model: x.read_model.and_then(read_model),
            projection_role: x.projection_role,
            source_mode: x.source_mode,
            ..Default::default()
        }),
        Kind::AutomationSlice(x) => Kind::AutomationSlice(pb::AutomationSlice {
            id: x.id,
            title: x.title,
            source_read_models: x
                .source_read_models
                .into_iter()
                .filter_map(read_model)
                .collect(),
            processor: x.processor.and_then(processor),
            emitted_command: x.emitted_command.and_then(command),
            ..Default::default()
        }),
        Kind::UiSlice(x) => Kind::UiSlice(pb::UiSlice {
            id: x.id,
            title: x.title,
            source_read_models: x
                .source_read_models
                .into_iter()
                .filter_map(read_model)
                .collect(),
            persona: x.persona.and_then(persona),
            ui: x.ui.and_then(ui),
            ..Default::default()
        }),
        Kind::Storyboard(x) => Kind::Storyboard(pb::Storyboard {
            id: x.id,
            title: x.title,
            slices: x
                .slices
                .into_iter()
                .filter(|r| {
                    [
                        EntityKind::CommandSlice,
                        EntityKind::ReadModelSlice,
                        EntityKind::AutomationSlice,
                        EntityKind::UiSlice,
                    ]
                    .into_iter()
                    .any(|kind| visible(kind, &r.id))
                })
                .collect(),
            entry: x.entry.map(|entry| pb::StoryboardEntry {
                read_model: entry.read_model.and_then(read_model),
                observer: entry.observer.map(|observer| match observer {
                    Observer::Human(h) => Observer::Human(HumanObserver {
                        persona: h.persona.and_then(persona),
                        ui: h.ui.and_then(ui),
                    }),
                    Observer::Automation(a) => Observer::Automation(AutomationObserver {
                        processor: a.processor.and_then(processor),
                    }),
                }),
            }),
            outcome: x.outcome.map(|outcome| pb::StoryboardOutcome {
                events: outcome.events.into_iter().filter_map(event).collect(),
                ui: outcome.ui.and_then(ui),
            }),
            ..Default::default()
        }),
        _ => anyhow::bail!("Unsupported board member"),
    })
}

#[cfg(test)]
mod tests {
    use super::{super::DeltaPin, *};

    fn id(slug: &str, version: u64) -> pb::Id {
        pb::Id {
            namespace: "shop".into(),
            slug: slug.into(),
            version,
        }
    }

    fn pins() -> ModelPins {
        ModelPins {
            baseline: String::new(),
            candidate: String::new(),
            scope: String::new(),
            deltas: BTreeMap::new(),
        }
    }

    fn model(kinds: Vec<Kind>) -> Result<(pb::EventModel, HashMap<String, pb::Entity>)> {
        let mut root = pb::EventModel {
            id: Some(id("checkout", 1)),
            title: "Checkout".into(),
            doc: "omitted root notes".into(),
            ..Default::default()
        };
        let mut entities = HashMap::new();
        for kind in kinds {
            let entity = pb::Entity {
                kind: Some(kind),
                system: None,
            };
            let kind = entity_kind(&entity).context("Expected kind")?;
            let id = entity_id(&entity).context("Expected ID")?;
            root.members.push(pb::EntityRef {
                kind: kind as i32,
                id: Some(id.clone()),
            });
            entities.insert(pb::canonical::id_string(kind, id), entity);
        }
        Ok((root, entities))
    }

    #[test]
    fn only_an_exact_branch_delta_explains_an_absent_member() -> Result<()> {
        let (root, mut entities) = model(
            [1, 2]
                .map(|version| {
                    Kind::ReadModel(pb::ReadModel {
                        id: Some(id("cart", version)),
                        ..Default::default()
                    })
                })
                .into(),
        )?;
        let mut pins = pins();
        let before = project(root.clone(), entities.clone(), &pins, Side::Baseline)?;
        let key = pb::canonical::id_string(EntityKind::ReadModel, &id("cart", 1));
        entities.remove(&key);
        let error = project(root.clone(), entities.clone(), &pins, Side::Proposal)
            .err()
            .context("Expected missing member error")?;
        assert!(error.to_string().contains(&key));
        pins.deltas.insert(
            key.clone(),
            DeltaPin {
                status: Status::Deleted as i32,
                base_etag: String::new(),
                ours_etag: String::new(),
                theirs_etag: String::new(),
            },
        );
        assert!(project(root.clone(), entities.clone(), &pins, Side::Baseline).is_err());
        let after = project(root.clone(), entities.clone(), &pins, Side::Proposal)?;
        assert_eq!(after.entities[1]["readModel"]["id"]["version"], "2");
        assert_eq!(
            compare(&before, &after, &pins)?["changes"],
            json!([{"key":"readModel:shop/cart@1","status":"deleted"}])
        );
        pins.deltas.get_mut(&key).context("Expected delta")?.status =
            Status::ConflictDeleteEdit as i32;
        let baseline = project(root, entities, &pins, Side::Baseline)?;
        assert_eq!(
            compare(&baseline, &before, &pins)?["changes"],
            json!([{"key":"readModel:shop/cart@1","status":"conflict"}])
        );
        Ok(())
    }

    #[test]
    fn keeps_ordered_story_steps_and_only_declared_board_details() -> Result<()> {
        let step = pb::SliceRef {
            id: Some(id("submit", 1)),
        };
        let (mut root, entities) = model(vec![
            Kind::Storyboard(pb::Storyboard {
                id: Some(id("purchase", 1)),
                slices: vec![step.clone(), step],
                ..Default::default()
            }),
            Kind::CommandSlice(pb::CommandSlice {
                id: Some(id("submit", 1)),
                command: Some(pb::CommandEdge {
                    command: Some(pb::CommandRef {
                        id: Some(id("place", 2)),
                    }),
                    doc: "omitted edge notes".into(),
                    ..Default::default()
                }),
                scenarios: vec![pb::CommandScenario {
                    title: "omitted example".into(),
                    ..Default::default()
                }],
                emitted_events: vec![pb::EventEdge {
                    event: Some(pb::EventRef {
                        id: Some(id("omitted-neighbor", 1)),
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            Kind::Command(pb::Command {
                id: Some(id("place", 2)),
                title: "Place order".into(),
                schema: Some(schema::pack_fields(vec![pb::FieldSpec {
                    name: "order_id".into(),
                    doc: "omitted field notes".into(),
                    ..Default::default()
                }])),
                metadata: vec![prost_types::Any {
                    type_url: "omitted-annotation".into(),
                    value: vec![1],
                }],
                ..Default::default()
            }),
            Kind::Event(pb::Event {
                id: Some(pb::Id {
                    namespace: "omitted-foreign".into(),
                    ..id("paid", 1)
                }),
                title: "omitted foreign title".into(),
                ..Default::default()
            }),
            Kind::Event(pb::Event {
                id: Some(id("omitted-neighbor", 1)),
                title: "omitted transitive title".into(),
                ..Default::default()
            }),
        ])?;
        root.members.pop();
        root.members.push(root.members[1].clone());
        let board = project(root, entities, &pins(), Side::Baseline)?;
        let data = Value::Array(board.entities);
        assert!(!data.to_string().contains("omitted"));
        assert_eq!(
            data[0]["eventModel"]["members"].as_array().map(Vec::len),
            Some(4)
        );
        assert_eq!(
            data[1]["storyboard"]["slices"].as_array().map(Vec::len),
            Some(2)
        );
        assert_eq!(
            data[2]["commandSlice"]["command"]["command"]["id"]["version"],
            "2"
        );
        assert_eq!(data[3]["command"]["title"], "Place order");
        assert_eq!(
            data[3]["command"]["schema"]["fields"],
            json!([{"name":"order_id"}])
        );
        Ok(())
    }
}
