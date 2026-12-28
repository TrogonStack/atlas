use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{
    extract::{Path, Request, State},
    http::{HeaderMap, Method, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    Json,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tonic::{Code, Status};

use crate::{
    bridge::{self, Bridge},
    login::{SessionError, REFRESH_BACKOFF},
    safe,
    web::StreamSlot,
    App,
};

pub struct Reads {
    bridge: Bridge,
    token: Option<String>,
    branch: Option<String>,
    pub max_pages: usize,
}
type Params = HashMap<String, String>;
type Result<T> = std::result::Result<T, Status>;

fn bad() -> Status {
    Status::invalid_argument("invalid request")
}
fn error(status: &Status) -> Response {
    let http = match status.code() {
        Code::InvalidArgument => 400,
        Code::DeadlineExceeded => 504,
        Code::NotFound => 404,
        Code::AlreadyExists | Code::Aborted => 409,
        Code::PermissionDenied => 403,
        Code::ResourceExhausted => 429,
        Code::FailedPrecondition => 412,
        Code::Unimplemented => 501,
        Code::Unavailable => 503,
        Code::Unauthenticated => 401,
        Code::DataLoss => 502,
        _ => 500,
    };
    let message = match status.code() {
        Code::Unauthenticated => "unauthenticated",
        _ if http == 500 => "upstream request failed",
        _ if status.message().to_ascii_lowercase().contains("bearer ")
            || status.message().contains("://") =>
        {
            "request failed"
        }
        _ => status.message(),
    };
    (
        StatusCode::from_u16(http).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(json!({"error":message})),
    )
        .into_response()
}
fn valid_branch(raw: &str) -> bool {
    let name = if let Some(owned) = raw.strip_prefix('@') {
        let Some((owner, name)) = owned.split_once(':') else {
            return false;
        };
        if !safe(owner) {
            return false;
        }
        name
    } else {
        raw
    };
    !name.eq_ignore_ascii_case("meta") && name.split('/').count() <= 2 && name.split('/').all(safe)
}
fn changeset_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|v| v.to_string() == id)
}
fn component(raw: &str) -> Result<&str> {
    safe(raw).then_some(raw).ok_or_else(bad)
}
fn positive(raw: &str) -> Result<u64> {
    raw.parse()
        .ok()
        .filter(|n| {
            *n > 0
                && raw
                    .as_bytes()
                    .first()
                    .is_some_and(|b| matches!(b, b'1'..=b'9'))
        })
        .ok_or_else(bad)
}
fn namespaces(raw: &str) -> Result<Vec<&str>> {
    if raw.len() > 4096 {
        return Err(bad());
    }
    raw.split(',')
        .filter(|v| !v.is_empty())
        .map(component)
        .collect()
}
fn parse_params(query: &str) -> Result<Params> {
    let mut map = Params::new();
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if name.contains('[') || map.insert(name.into_owned(), value.into_owned()).is_some() {
            return Err(bad());
        }
    }
    Ok(map)
}
async fn credential(app: &App, headers: &HeaderMap) -> Result<Option<String>> {
    let denied = || Status::unauthenticated("unauthenticated");
    if let Some(login) = &app.login {
        return login
            .bearer(headers)
            .await
            .map(Some)
            .map_err(|error| match error {
                SessionError::Unauthenticated => denied(),
                SessionError::Unavailable => Status::unavailable("sign-in provider unavailable"),
            });
    }
    if headers.get_all("authorization").iter().count() > 1 {
        return Err(denied());
    }
    let provided = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if app.passthrough {
        return provided.map(|v| Some(v.to_owned())).ok_or_else(denied);
    }
    if let Some(expected) = &app.probe {
        if !bool::from(
            Sha256::digest(expected).ct_eq(&Sha256::digest(provided.ok_or_else(denied)?)),
        ) {
            return Err(denied());
        }
    }
    Ok(app.probe.clone())
}

pub async fn handle(State(app): State<App>, Path(path): Path<String>, req: Request) -> Response {
    match dispatch(app, &path, req).await {
        Ok(response) => response,
        Err(status) => error(&status),
    }
}
async fn dispatch(app: App, path: &str, req: Request) -> Result<Response> {
    let post = matches!(path, "type-libraries/compile" | "vocabularies/explore");
    if !(matches!(*req.method(), Method::GET | Method::HEAD)
        || post && req.method() == Method::POST && req.uri().path() == format!("/api/{path}"))
    {
        return Err(Status::permission_denied("Studio is read-only"));
    }
    if req.uri().path().to_ascii_lowercase().contains("%2f") {
        return Err(bad());
    }
    let headers = req.headers().clone();
    let token = if path == "info" {
        app.probe.clone()
    } else {
        credential(&app, &headers).await?
    };
    if post && req.method() != Method::POST {
        return Err(Status::not_found("not found"));
    }
    let q = parse_params(req.uri().query().unwrap_or_default())?;
    let header = |key: &str| headers.get(key).and_then(|v| v.to_str().ok());
    let branch = if matches!(
        path,
        "info"
            | "validation-rules"
            | "entity-kinds"
            | "namespaces/registry"
            | "branches"
            | "branch-diff"
            | "nats-auth"
    ) || path.starts_with("changesets/")
    {
        None
    } else {
        q.get("branch")
            .map(String::as_str)
            .or_else(|| header("x-trogon-atlas-branch"))
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    if branch.as_deref().is_some_and(|v| !valid_branch(v)) {
        return Err(bad());
    }
    let reads = Reads {
        bridge: app
            .bridge
            .with_request_id(header("x-request-id").unwrap_or_default()),
        token,
        branch,
        max_pages: app.max_pages,
    };
    if matches!(path, "nats-auth" | "changes/stream") {
        if app.passthrough {
            reads.call("getServerInfo", json!({})).await?;
        }
        if path == "nats-auth" {
            return Ok(
                Json(json!({"token":null,"transport":if app.sse{"sse"}else{"nats"}}))
                    .into_response(),
            );
        }
        let cursor = header("last-event-id")
            .or_else(|| q.get("after").map(String::as_str))
            .unwrap_or_default()
            .to_owned();
        let slot = req
            .extensions()
            .get::<Arc<StreamSlot>>()
            .cloned()
            .ok_or_else(|| Status::internal("missing slot"))?;
        return Ok(stream(app, reads, cursor, slot, headers));
    }
    let data = if post {
        let limit = if path == "type-libraries/compile" {
            4 * 1024 * 1024
        } else {
            128 * 1024
        };
        let Ok(bytes) = axum::body::to_bytes(req.into_body(), limit).await else {
            return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
        };
        let input = serde_json::from_slice(&bytes).map_err(|_| bad())?;
        reads.post(path, input).await?
    } else {
        reads.get(path, &q).await?
    };
    Ok(Json(data).into_response())
}

fn stream(
    app: App,
    mut reads: Reads,
    mut cursor: String,
    slot: Arc<StreamSlot>,
    headers: HeaderMap,
) -> Response {
    let mut stop = app.stop.clone();
    let events = async_stream::stream! {
        let _slot = slot;
        // Flush through buffering proxies even when the first change page is empty.
        yield Ok::<_,std::convert::Infallible>(Event::default().comment("connected"));
        let mut failures = 0;
        while !*stop.borrow() {
            if let Some(login) = &app.login {
                match login.bearer(&headers).await {
                    Ok(token) => reads.token = Some(token),
                    Err(SessionError::Unauthenticated) => break,
                    Err(SessionError::Unavailable) => {
                        yield Ok(Event::default().event("error").data(r#"{"message":"sign-in provider unavailable"}"#));
                        tokio::select! {
                            _ = stop.changed() => break,
                            () = tokio::time::sleep(REFRESH_BACKOFF) => continue,
                        }
                    }
                }
            }
            let next = tokio::select! {
                _ = stop.changed() => break,
                result = reads.call("listChanges", json!({"sinceToken":cursor,"pageSize":100})) => result,
            };
            let delay = match next {
                Ok(page) => {
                    failures = 0;
                    if let Some(token) = page["nextToken"].as_str() {
                        if token.contains(['\r','\n','\0']) { break; }
                        cursor = token.to_owned();
                    }
                    if page["events"].as_array().is_some_and(|v|!v.is_empty()) {
                        let data = json!({"events":page["events"],"nextToken":cursor});
                        yield Ok(Event::default().id(&cursor).data(data.to_string()));
                    }
                    Duration::from_millis(750)
                }
                Err(e) => {
                    failures += 1;
                    let fatal = failures >= 10 || matches!(e.code(), Code::Unauthenticated | Code::PermissionDenied);
                    let event = if fatal { "fatal" } else { "error" };
                    yield Ok(Event::default().event(event).data(r#"{"message":"upstream unavailable"}"#));
                    if fatal { break; }
                    Duration::from_secs((1u64 << (failures - 1)).min(30))
                }
            };
            tokio::select! { _ = stop.changed() => break, () = tokio::time::sleep(delay) => {} }
        }
    };
    Sse::new(events)
        .keep_alive(KeepAlive::default())
        .into_response()
}

impl Reads {
    pub async fn call(&self, method: &str, request: Value) -> Result<Value> {
        self.bridge
            .call(
                method,
                request,
                self.token.as_deref(),
                self.branch.as_deref(),
            )
            .await
    }

    async fn post(&self, path: &str, input: Value) -> Result<Value> {
        if path == "type-libraries/compile" {
            let result = self
                .call("compileTypeLibrary", library(&input["library"])?)
                .await?;
            return Ok(json!({
                "diagnostics": result["diagnostics"].as_array().cloned().unwrap_or_default(),
                "compatibilityViolations": result["compatibilityViolations"].as_array().cloned().unwrap_or_default()
            }));
        }
        bridge::validate_vocabulary(&input)?;
        if !self.call("getServerInfo", json!({})).await?["features"]["exploreVocabularies"]
            .as_bool()
            .unwrap_or(false)
        {
            return Err(Status::unimplemented(
                "This Atlas server does not support vocabulary exploration.",
            ));
        }
        self.call("exploreVocabularies", input).await
    }

    async fn get(&self, path: &str, q: &Params) -> Result<Value> {
        let param = |name: &str| q.get(name).map_or("", String::as_str);
        let version = q.get("version").map_or("1", String::as_str);
        let namespace = param("namespace");
        let parts = path.split('/').collect::<Vec<_>>();
        let (method, input) = match parts.as_slice() {
            ["info"] => ("getServerInfo", json!({})),
            ["validation-rules"] => ("listValidationRules", json!({})),
            ["entity-kinds"] => ("listEntityKinds", json!({})),
            ["branches"] => ("listBranches", json!({})),
            ["branch-diff"] if valid_branch(param("name")) => {
                ("diffBranch", json!({"name":param("name")}))
            }
            ["branch-diff"] => return Err(bad()),
            ["namespaces"] | ["namespaces", "registry"] => {
                return Ok(namespace_view(
                    self.call("listNamespaces", json!({})).await?,
                    parts.len() > 1,
                ))
            }
            ["validate-project"] => ("validateProject", scope(q)?),
            ["validate"] => (
                "validateEventModel",
                json!({"eventModelId":id(namespace,param("slug"),version)?}),
            ),
            ["search"] => {
                if param("q").len() > 1024 {
                    return Err(bad());
                }
                (
                    "searchEntities",
                    json!({"query":param("q"),"limit":25,"namespaces":namespaces(namespace)?}),
                )
            }
            ["model" | "overview" | "event-models"] => {
                return self.list_view(path, namespaces(namespace)?).await
            }
            ["event-model", ns, slug, "manifests"] => {
                ("exportEventModelManifests", json!({"id":id(ns,slug,"1")?}))
            }
            ["event-model", ns, slug] => {
                let at = param("asOf");
                if !at.is_empty() && self.branch.is_some() {
                    return Err(Status::invalid_argument(
                        "asOf reads baseline history only; drop branch",
                    ));
                }
                if !at.is_empty() && !changeset_id(at) {
                    return Err(bad());
                }
                return self.board(id(ns, slug, "1")?, at).await;
            }
            ["data-product", ns, slug, "inspect"] => (
                "inspectDataProduct",
                json!({"product":{"id":id(ns,slug,param("version"))?}}),
            ),
            ["by-domain", ns, slug] => {
                let kinds = param("kinds")
                    .split(',')
                    .filter(|k| !k.is_empty())
                    .map(|v| bridge::kind(v).ok_or_else(bad))
                    .collect::<Result<Vec<_>>>()?;
                let latest = q
                    .get("latestVersionsOnly")
                    .map_or(Ok(true), |v| v.parse::<bool>().map_err(|_| bad()))?;
                let mut input = json!({"domainId":id(ns,slug,version)?, "kinds":kinds, "latestVersionsOnly":latest});
                if let Some(size) = q.get("pageSize") {
                    input["pageSize"] = json!(i32::try_from(positive(size)?).map_err(|_| bad())?);
                }
                if let Some(token) = q.get("pageToken") {
                    input["pageToken"] = json!(token);
                }
                ("listEntitiesByDomain", input)
            }
            ["entity-history"] => {
                let kind = bridge::kind(param("kind")).ok_or_else(bad)?;
                let mut request =
                    json!({"ref":{"kind":kind,"id":id(namespace,param("slug"),version)?}});
                if let Some(token) = q.get("pageToken") {
                    request["pageToken"] = json!(component(token)?);
                }
                ("getEntityHistory", request)
            }
            ["changesets"] => {
                let mut request = json!({"namespace":component(namespace)?});
                if let Some(token) = q.get("pageToken").filter(|s| !s.is_empty()) {
                    if !changeset_id(token) {
                        return Err(bad());
                    }
                    request["pageToken"] = json!(token);
                }
                if let Some(size) = q.get("pageSize").filter(|s| !s.is_empty()) {
                    request["pageSize"] = json!(positive(size)?.min(500));
                }
                if let Some(branch) = &self.branch {
                    request["branch"] = json!(branch);
                }
                ("listChangesets", request)
            }
            ["changesets", key] => {
                if !changeset_id(key) {
                    return Err(bad());
                }
                ("getChangeset", json!({"id":key}))
            }
            ["changes"] => {
                let size = q
                    .get("pageSize")
                    .or_else(|| q.get("page_size"))
                    .and_then(|s| s.parse::<u32>().ok())
                    .filter(|v| *v > 0)
                    .unwrap_or(100)
                    .min(500);
                (
                    "listChanges",
                    json!({"sinceToken":param("after"),"pageSize":size}),
                )
            }
            ["type-libraries", "messages"] => {
                let response = self
                    .call(
                        "getTypeLibraryDescriptorSet",
                        json!({"namespace":component(namespace)?}),
                    )
                    .await?;
                return Ok(
                    json!({"messages":response["messages"].as_array().cloned().unwrap_or_default()}),
                );
            }
            [family @ ("catalog" | "glossary" | "source" | "responsibility" | "decision-log"), name] =>
            {
                let (method, input) = bridge::query(family, name, q)?;
                if method == "listGlossaryEntries"
                    && input.get("exactLabel").is_some()
                    && self.call("getServerInfo", json!({})).await?["contractRevision"]
                        .as_u64()
                        .unwrap_or(0)
                        < 30
                {
                    return Err(Status::aborted(
                        "Exact label search requires Atlas contract revision 30 or newer.",
                    ));
                }
                (method, input)
            }
            _ => return Err(Status::not_found("not found")),
        };
        let mut data = self.call(method, input).await?;
        match method {
            "listBranches" => defaults(&mut data, json!({"branches":[]})),
            "diffBranch" => defaults(&mut data, json!({"entries":[]})),
            "getEntityHistory" => defaults(&mut data, json!({"revisions":[],"nextPageToken":""})),
            "listChangesets" => defaults(&mut data, json!({"changesets":[],"nextPageToken":""})),
            "listEntitiesByDomain" => defaults(&mut data, json!({"entities":[]})),
            "validateEventModel" => defaults(&mut data, json!({"issues":[]})),
            "validateProject" => defaults(
                &mut data,
                json!({"reports":[],"totalErrors":0,"totalWarnings":0,"totalInfo":0}),
            ),
            _ => {}
        }
        let row_defaults = match method {
            "diffBranch" => Some((
                "entries",
                json!({
                    "ref":null, "status":"STATUS_UNSPECIFIED", "base":null, "baseEtag":"",
                    "ours":null, "theirs":null, "conflictFieldPaths":[]
                }),
            )),
            "listBranches" => Some(("branches", json!({"doc":"","createdAt":"","deltaCount":0}))),
            "getEntityHistory" => Some((
                "revisions",
                json!({
                    "branch":"","before":null,"after":null,"author":"","rpc":"","kind":"KIND_UNSPECIFIED"
                }),
            )),
            _ => None,
        };
        if let Some((field, empty)) = row_defaults {
            for item in data
                .get_mut(field)
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                defaults(item, empty.clone());
            }
        }
        match method {
            "getChangeset" => flatten(&mut data["changeset"]),
            "listChangesets" => {
                for entry in data["changesets"].as_array_mut().into_iter().flatten() {
                    flatten(entry);
                }
            }
            _ => {}
        }
        Ok(data)
    }
}
fn id(ns: &str, slug: &str, version: &str) -> Result<Value> {
    positive(version).map_err(|_| Status::invalid_argument("invalid version"))?;
    Ok(json!({"namespace":component(ns)?,"slug":component(slug)?,"version":version}))
}
fn scope(q: &Params) -> Result<Value> {
    let mut scope = None;
    for prefix in ["project", "domain"] {
        let field = |key: &str| q.get(&format!("{prefix}{key}")).map(String::as_str);
        match (field("Namespace"), field("Slug"), field("Version")) {
            (Some(ns), Some(slug), version) if scope.is_none() => {
                if let Some(v) = version {
                    positive(v).map_err(|_| {
                        Status::invalid_argument(format!("invalid {prefix}Version"))
                    })?;
                }
                scope = Some(json!({format!("{prefix}Id"):id(ns,slug,version.unwrap_or("1"))?}));
            }
            (None, None, None) => {}
            _ => return Err(bad()),
        }
    }
    match (scope, q.get("namespace")) {
        (Some(value), None) => Ok(value),
        (None, Some(ns)) => Ok(json!({"namespace":component(ns)?})),
        _ => Err(Status::invalid_argument(
            "set exactly one project, domain, or namespace",
        )),
    }
}
fn library(raw: &Value) -> Result<Value> {
    fn library_id(id: &Value) -> Result<Value> {
        let version = match &id["version"] {
            Value::Null => "0".to_owned(),
            Value::Number(n) => n.to_string(),
            Value::String(v) => v.clone(),
            _ => return Err(bad()),
        };
        if version.len() > 20
            || !version.bytes().all(|b| b.is_ascii_digit())
            || version.parse::<u64>().is_err()
        {
            return Err(bad());
        }
        Ok(json!({
            "namespace": component(id["namespace"].as_str().ok_or_else(bad)?)?,
            "slug": component(id["slug"].as_str().ok_or_else(bad)?)?,
            "version": version
        }))
    }
    let files = raw["files"]
        .as_array()
        .filter(|v| v.len() <= 256)
        .ok_or_else(bad)?;
    let files = files
        .iter()
        .map(|file| {
            let path = file["path"].as_str().ok_or_else(bad)?;
            let content = file["content"].as_str().ok_or_else(bad)?;
            Ok(json!({"path":path,"content":content}))
        })
        .collect::<Result<Vec<_>>>()?;
    let deps = match &raw["dependencies"] {
        Value::Null => vec![],
        Value::Array(deps) if deps.len() <= 256 => deps
            .iter()
            .map(|d| Ok(json!({"id":library_id(&d["id"])?})))
            .collect::<Result<Vec<_>>>()?,
        _ => return Err(bad()),
    };
    Ok(json!({"library":{"id":library_id(&raw["id"])?,"files":files,"dependencies":deps}}))
}
fn defaults(data: &mut Value, empty: Value) {
    if let (Some(map), Value::Object(fields)) = (data.as_object_mut(), empty) {
        for (key, value) in fields {
            map.entry(key).or_insert(value);
        }
    }
}
fn flatten(change: &mut Value) {
    defaults(
        change,
        json!({"id":"","author":"","at":"","message":"","branch":"","rpc":"","ops":[]}),
    );
    if let Some(obj) = change.as_object_mut() {
        obj.remove("operationId");
    }
    for op in change
        .get_mut("ops")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let entity = &op["entity"];
        op["entity"] = json!({
            "kind":entity["kind"], "namespace":entity["id"]["namespace"],
            "slug":entity["id"]["slug"], "version":entity["id"]["version"]
        });
    }
}
fn namespace_view(mut data: Value, registry: bool) -> Value {
    let rows = data["namespaces"].as_array_mut();
    let Some(rows) = rows else {
        return if registry {
            json!({"namespaces":[]})
        } else {
            json!({"namespaces":[],"labels":{}})
        };
    };
    if registry {
        for row in &mut *rows {
            defaults(row, json!({"id":"","name":"","parent":"","entityCount":0}));
            row["registered"] = json!(row["id"].as_str().is_some_and(|s| !s.is_empty()));
        }
        rows.sort_by(|a, b| {
            a["name"]
                .as_str()
                .cmp(&b["name"].as_str())
                .then(a["parent"].as_str().cmp(&b["parent"].as_str()))
        });
        return json!({"namespaces":rows});
    }
    let mut names = HashMap::new();
    let mut labels = std::collections::BTreeMap::new();
    for row in rows.iter() {
        *names.entry(row["name"].as_str()).or_insert(0) += 1;
    }
    for row in rows.iter() {
        let id = row["id"].as_str().unwrap_or_default();
        let name = row["name"].as_str().unwrap_or_default();
        let parent = row["parent"].as_str().unwrap_or_default();
        let label = if names.get(&Some(name)).is_some_and(|n| *n > 1) && !parent.is_empty() {
            format!("{name} ({parent})")
        } else if name.is_empty() {
            id.to_owned()
        } else {
            name.to_owned()
        };
        labels.insert(if id.is_empty() { name } else { id }, label);
    }
    json!({"namespaces":labels.keys().collect::<Vec<_>>(),"labels":labels})
}
