use std::collections::{HashMap, HashSet};

use futures::{stream, StreamExt};
use serde_json::{json, Value};
use tonic::Status;
use trogon_atlas_proto::{
    canonical::parse_kind, EntityKey, EntityKind, GetEntityRequest, GetEventModelProjectionRequest,
    Id, ListEntitiesRequest,
};

use crate::api::Reads;

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}
fn key(kind: EntityKind, id: &Value) -> Option<EntityKey> {
    Some(EntityKey {
        kind,
        namespace: id["namespace"].as_str()?.into(),
        slug: id["slug"].as_str()?.into(),
        version: id["version"].as_str()?.parse().ok()?,
    })
}
fn reference(r: &Value) -> Option<EntityKey> {
    key(parse_kind(r["kind"].as_str()?)?, &r["id"])
}
fn envelope(e: &Value) -> Option<EntityKey> {
    e.as_object()?
        .iter()
        .find_map(|(field, body)| key(parse_kind(field)?, &body["id"]))
}
fn external<'a>(entities: &'a [Value], ns: &'a str) -> impl Iterator<Item = &'a Value> {
    entities
        .iter()
        .flat_map(|e| items(&e["readModel"]["sourceEvents"]))
        .map(|r| &r["id"])
        .filter(move |id| id["namespace"] != ns && !id.is_null())
}
fn historical(data: &Value, ns: &str) -> Result<Value, Status> {
    let projection = &data["projection"];
    let model = &projection["eventModel"];
    if model.is_null() {
        return Err(Status::not_found("event model not found"));
    }
    let index: HashMap<_, _> = projection["entities"]
        .as_object()
        .into_iter()
        .flat_map(|map| map.values())
        .filter_map(|e| Some((envelope(e)?, e)))
        .collect();
    let mut rows = vec![json!({"eventModel":model})];
    let mut missing = false;
    for member in items(&model["members"]) {
        if let Some(row) = reference(member).and_then(|k| index.get(&k)) {
            rows.push((*row).clone());
        } else {
            missing = true;
        }
    }
    let mut seen = HashSet::new();
    let mut halo = vec![];
    for id in external(&rows, ns) {
        if let Some(k) = key(EntityKind::Event, id) {
            if !seen.insert(k.clone()) {
                continue;
            }
            if let Some(event) = index.get(&k) {
                halo.push((*event).clone());
            } else {
                missing = true;
            }
        }
    }
    rows.extend(halo);
    let mut output = json!({"entities":rows});
    if missing && data["truncated"] == true {
        output["incomplete"] = json!(true);
    }
    Ok(output)
}

fn lookup(reference: &Value) -> Option<GetEntityRequest> {
    let id = &reference["id"];
    Some(GetEntityRequest {
        kind: i32::try_from(reference["kind"].as_i64()?).ok()?,
        id: Some(Id {
            namespace: id["namespace"].as_str()?.to_owned(),
            slug: id["slug"].as_str()?.to_owned(),
            version: id["version"].as_str()?.parse().ok()?,
        }),
    })
}

impl Reads {
    async fn list(
        &self,
        kinds: &[EntityKind],
        namespaces: &[&str],
        page_size: i32,
    ) -> Result<Vec<Value>, Status> {
        let mut rows = vec![];
        let mut request = ListEntitiesRequest {
            kinds: kinds.iter().map(|k| *k as i32).collect(),
            namespaces: namespaces.iter().map(|s| (*s).to_owned()).collect(),
            latest_versions_only: true,
            page_size,
            ..Default::default()
        };
        for _ in 0..self.max_pages {
            let mut page = self.entities(request.clone()).await?;
            if let Some(entities) = page["entities"].as_array_mut() {
                rows.append(entities);
            }
            let next = page["nextPageToken"].as_str().unwrap_or_default();
            if next.is_empty() {
                return Ok(rows);
            }
            if request.page_token == next {
                return Err(Status::data_loss("repeated page token"));
            }
            next.clone_into(&mut request.page_token);
        }
        Err(Status::data_loss("pagination cap reached"))
    }
    pub async fn list_view(&self, path: &str, namespaces: Vec<&str>) -> Result<Value, Status> {
        let rows = match path {
            "overview" => futures::future::try_join_all(
                [
                    EntityKind::ReadModel,
                    EntityKind::EventModel,
                    EntityKind::BoundedContext,
                    EntityKind::Domain,
                    EntityKind::Subdomain,
                ]
                .map(|k| async move { self.list(&[k], &[], 500).await }),
            )
            .await?
            .into_iter()
            .flatten()
            .collect(),
            "event-models" => self.list(&[EntityKind::EventModel], &[], 200).await?,
            _ => self.list(&[], &namespaces, 500).await?,
        };
        Ok(Value::Object(serde_json::Map::from_iter([(
            "entities".to_owned(),
            Value::Array(rows),
        )])))
    }
    async fn fetch(&self, refs: Vec<Value>) -> Vec<Value> {
        stream::iter(refs)
            .map(|r| async move {
                let mut data = self.entity(lookup(&r)?).await.ok()?;
                data.get_mut("entity").map(Value::take)
            })
            .buffered(25)
            .filter_map(futures::future::ready)
            .collect()
            .await
    }
    pub async fn board(&self, id: Id, at: &str) -> Result<Value, Status> {
        let ns = id.namespace.as_str();
        if !at.is_empty() {
            let data = self
                .projection(GetEventModelProjectionRequest {
                    id: Some(id.clone()),
                    include_cross_model: true,
                    as_of_changeset: at.to_owned(),
                    ..Default::default()
                })
                .await?;
            return historical(&data, ns);
        }
        let model = self
            .entity(GetEntityRequest {
                kind: EntityKind::EventModel as i32,
                id: Some(id.clone()),
            })
            .await?["entity"]
            .take();
        if model["eventModel"].is_null() {
            return Err(Status::not_found("event model not found"));
        }
        let mut seen = HashSet::new();
        let members = items(&model["eventModel"]["members"])
            .filter_map(|r| {
                let k = reference(r)?;
                let kind = k.kind as i32;
                seen.insert(k).then(|| json!({"kind":kind,"id":r["id"]}))
            })
            .collect();
        let mut rows = vec![model];
        rows.extend(self.fetch(members).await);
        let mut seen = HashSet::new();
        let refs = external(&rows, ns)
            .filter(|id| seen.insert(key(EntityKind::Event, id)))
            .map(|id| json!({"kind":EntityKind::Event as i32,"id":id}))
            .collect();
        rows.extend(self.fetch(refs).await);
        rows.extend(self.knowledge(ns).await);
        Ok(Value::Object(serde_json::Map::from_iter([(
            "entities".to_owned(),
            Value::Array(rows),
        )])))
    }
    async fn knowledge(&self, ns: &str) -> Vec<Value> {
        let mut rows = self
            .fetch(vec![
                json!({"kind":EntityKind::BoundedContext as i32,"id":{"namespace":ns,"slug":ns,"version":"1"}}),
            ])
            .await;
        let refs = rows
            .iter()
            .flat_map(|e| items(&e["boundedContext"]["realizes"]))
            .filter(|r| !r["id"].is_null())
            .map(|r| json!({"kind":EntityKind::Subdomain as i32,"id":r["id"]}))
            .collect();
        let subdomains = self.fetch(refs).await;
        let slug = |id: &Value| {
            (
                id["namespace"].as_str().unwrap_or_default().to_owned(),
                id["slug"].as_str().unwrap_or_default().to_owned(),
            )
        };
        let keys: HashSet<_> = subdomains
            .iter()
            .map(|e| slug(&e["subdomain"]["id"]))
            .collect();
        let mut seen = HashSet::new();
        let domains = subdomains
            .iter()
            .map(|e| &e["subdomain"]["domain"]["id"])
            .filter(|id| !id.is_null() && seen.insert(slug(id)))
            .map(|id| json!({"kind":EntityKind::Domain as i32,"id":id}))
            .collect();
        rows.extend(subdomains);
        rows.extend(self.fetch(domains).await);
        if !keys.is_empty() {
            let siblings = self
                .list(&[EntityKind::BoundedContext], &[], 500)
                .await
                .unwrap_or_default();
            rows.extend(siblings.into_iter().filter(|e| {
                let bc = &e["boundedContext"];
                bc["id"]["namespace"] != ns
                    && items(&bc["realizes"]).any(|r| keys.contains(&slug(&r["id"])))
            }));
        }
        let mut loaded: HashSet<_> = rows
            .iter()
            .filter_map(envelope)
            .map(|key| (key.kind, key.namespace, key.slug))
            .collect();
        let declared = self
            .list(&[EntityKind::Domain, EntityKind::Subdomain], &[ns], 500)
            .await
            .unwrap_or_default();
        rows.extend(declared.into_iter().filter(|e| {
            envelope(e).is_some_and(|key| loaded.insert((key.kind, key.namespace, key.slug)))
        }));
        let mut seen = HashSet::new();
        let projects = rows
            .iter()
            .map(|e| &e["domain"]["project"]["id"])
            .filter(|id| !id.is_null() && seen.insert(slug(id)))
            .map(|id| {
                let mut id = id.clone();
                if id["version"].is_null() {
                    id["version"] = json!("1");
                }
                json!({"kind":EntityKind::Project as i32,"id":id})
            })
            .collect();
        rows.extend(self.fetch(projects).await);
        rows
    }
}
