// Manifest loading: YAML CRD-style documents → typed `pb::Entity`.
//
// A document looks like:
//
//   apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
//   kind: CommandSlice
//   metadata:
//     namespace: shop
//     name: place-order-slice
//     version: 1            # optional, defaults to 1
//   spec:
//     title: Place order
//     command: place-order            # ref shorthand
//     emittedEvents: [order.placed]   # edge shorthand
//
// `spec` is the proto3-JSON body of the entity message named by `kind`
// (minus `id`, which comes from metadata). Before transcoding, the spec is
// normalized AGAINST THE PROTO SCHEMA so authors get ergonomics without a
// hand-maintained parallel schema:
//
//   * wherever the proto expects an Id, a Ref, an Edge, or an Example
//     wrapper, a bare string "slug", "ns/slug", or "ns/slug@version" is
//     expanded to the full object;
//   * Id objects missing `namespace` inherit the manifest's namespace and
//     missing `version` defaults to 1;
//   * EntityKind enum values accept the short form ("storyboard") in
//     addition to the proto name ("ENTITY_KIND_STORYBOARD").
//
// Schema-awareness is load-bearing: scenario messages carry a plain-string
// `id` field of their own, so a purely structural "expand things under an
// id key" walk would corrupt them.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use prost_reflect::{Kind as FieldKind, MessageDescriptor};
use serde_json::{Map, Value};
use trogon_atlas_core::transcode::TranscodePool;
// The transcode primitive lives in trogon-atlas-core: one descriptor pool,
// one JSON implementation, shared by every surface. Re-exported here so
// callers of this crate keep working.
pub use trogon_atlas_core::transcode::{entity_descriptor, entity_json_value, entity_to_json};
use trogon_atlas_proto as pb;

use crate::{
    client::Client,
    failure::invalid_input,
    tenant_types::{self, TypeScope},
};

pub(crate) const EVENTMODEL_API_VERSION: &str = "eventmodel.atlas.trogonstack.com/v1alpha1";

/// The public manifest group and version for a stored Atlas resource.
pub fn api_version(kind: pb::EntityKind) -> Result<&'static str> {
    use pb::EntityKind as K;
    Ok(match kind {
        K::Event
        | K::Command
        | K::ReadModel
        | K::Processor
        | K::Ui
        | K::Persona
        | K::Swimlane
        | K::CommandSlice
        | K::ReadModelSlice
        | K::AutomationSlice
        | K::UiSlice
        | K::Storyboard
        | K::EventModel
        | K::Screen => EVENTMODEL_API_VERSION,
        K::Component
        | K::ExternalSystem
        | K::Tracker
        | K::ServiceLevelIndicator
        | K::ServiceLevelObjective
        | K::AlertPolicy
        | K::AlertNotificationTarget
        | K::Channel
        | K::DataStore
        | K::Specification
        | K::DataProduct
        | K::DesignGraph
        | K::SystemGroup => "architecture.atlas.trogonstack.com/v1alpha1",
        K::BoundedContext | K::Domain | K::Subdomain | K::Project | K::Term | K::Ambiguity => {
            "strategic.atlas.trogonstack.com/v1alpha1"
        }
        K::Schema | K::TypeLibrary | K::Enumeration => "schema.atlas.trogonstack.com/v1alpha1",
        K::Team | K::Person => "responsibility.atlas.trogonstack.com/v1alpha1",
        K::Decision | K::Document => "decision.atlas.trogonstack.com/v1alpha1",
        K::Unspecified => crate::invalid_input!("a manifest requires a concrete entity kind"),
    })
}

pub(crate) const ID_MESSAGE: &str = "trogonatlas.type.v1alpha1.Id";
const ENTITY_MESSAGE: &str = "trogonatlas.model.v1alpha1.Entity";
pub(crate) const ENTITY_KIND_ENUM: &str = "trogonatlas.identity.v1alpha1.EntityKind";

/// One parsed manifest document, ready to apply.
#[derive(Debug, Clone)]
pub struct LoadedManifest {
    /// Where the document came from, for error messages: `path#docN`.
    pub source: String,
    pub kind: pb::EntityKind,
    pub id: pb::Id,
    pub entity: pb::Entity,
}

/// One manifest document read and normalized, whose spec has not yet been
/// transcoded: a spec may name tenant types that only the server, or a
/// type library elsewhere in the same set, can describe.
#[derive(Debug, Clone)]
pub struct ManifestDocument {
    pub source: String,
    pub kind: pb::EntityKind,
    pub id: pb::Id,
    entity_json: Value,
}

impl ManifestDocument {
    /// Transcode the spec with `types`, which must know every message its
    /// `Any` values name.
    pub fn load(&self, types: &TranscodePool) -> Result<LoadedManifest> {
        let entity: pb::Entity = types
            .message_from_json_value(ENTITY_MESSAGE, &self.entity_json)
            .map_err(|e| invalid_input(format!("{}: parsing manifest: {e:#}", self.source)))?;
        Ok(LoadedManifest {
            source: self.source.clone(),
            kind: self.kind,
            id: self.id.clone(),
            entity,
        })
    }

    #[must_use]
    pub fn is_type_library(&self) -> bool {
        self.kind == pb::EntityKind::TypeLibrary
    }
}

/// Manifests transcoded with the tenant types they reach, and the pool that
/// did it, so diffs and exports render the same `Any` values back.
#[derive(Debug, Clone)]
pub struct ResolvedManifests {
    pub manifests: Vec<LoadedManifest>,
    pub types: TranscodePool,
}

/// Transcode `documents` with the live type libraries of every namespace
/// they touch, plus the libraries they define themselves. Type libraries
/// come first so one apply can introduce a type and its first users.
pub async fn load_with_tenant_types(
    client: &mut Client,
    mut documents: Vec<ManifestDocument>,
) -> Result<ResolvedManifests> {
    let mut scope = TypeScope::default();
    for document in &documents {
        scope.add_namespace(document.id.namespace.clone());
        scope.merge(TypeScope::of_json(&document.entity_json));
    }
    let types = tenant_types::transcode_pool(client, &scope).await?;
    documents.sort_by_key(|document| !document.is_type_library());
    let manifests = documents
        .iter()
        .map(|document| document.load(&types))
        .collect::<Result<_>>()?;
    Ok(ResolvedManifests { manifests, types })
}

/// Manifest documents read from files, with the external ones a board file
/// bundles kept apart.
#[derive(Debug, Clone, Default)]
pub struct ManifestFiles {
    pub documents: Vec<ManifestDocument>,
    /// Foreign entities a board references directly. Their own namespace
    /// owns them, so an import checks that they exist and never writes them.
    pub external: Vec<ManifestDocument>,
}

/// Collect manifest files from files/directories into a sorted, deduped
/// list, so callers (apply, fmt) see a stable order regardless of
/// filesystem iteration order. Directories are walked recursively for
/// `.yaml`/`.yml`.
pub(crate) fn collect_yaml_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    collect_manifest_files(paths, false)
}

/// Like `collect_yaml_files`, and with `html` also takes a board `.html`
/// file named explicitly. `fmt` passes false: it would rewrite the file as YAML.
fn collect_manifest_files(paths: &[PathBuf], html: bool) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        collect_files(path, &mut files, true, html)?;
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        crate::invalid_input!("no .yaml/.yml manifest files found under the given paths");
    }
    Ok(files)
}

/// Collect manifest files from files/directories and parse every document
/// in each one.
pub fn load_paths(paths: &[PathBuf]) -> Result<Vec<LoadedManifest>> {
    load_builtin(&read_paths(paths)?.documents)
}

/// Collect manifest files from files/directories and read every document
/// in each one, leaving their specs for `load_with_tenant_types`.
pub fn read_paths(paths: &[PathBuf]) -> Result<ManifestFiles> {
    let mut out = ManifestFiles::default();
    for file in &collect_manifest_files(paths, true)? {
        if is_html(file) {
            let board = read_board_html(&read_text(file)?, &file.display().to_string())?;
            out.documents.extend(board.documents);
            out.external.extend(board.external);
        } else {
            out.documents.extend(read_file(file)?);
        }
    }
    Ok(out)
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn is_html(path: &Path) -> bool {
    has_extension(path, &["html"])
}

/// Read the manifests a board file saved by Studio's Export HTML carries in
/// its `atlas-snapshot` data block. The block's JSON writes every `<` as
/// `\u003c`, so its first `</script` is its end.
fn read_board_html(html: &str, source: &str) -> Result<ManifestFiles> {
    let data = html
        .find("id=\"atlas-snapshot\"")
        .and_then(|at| html[at..].find('>').map(|end| &html[at + end + 1..]))
        .and_then(|rest| rest.find("</script").map(|end| &rest[..end]))
        .ok_or_else(|| {
            invalid_input(format!(
                "{source}: no atlas-snapshot data block; save the board with Studio's Export HTML"
            ))
        })?;
    let snapshot: Value = serde_json::from_str(data)
        .map_err(|e| invalid_input(format!("{source}: invalid atlas-snapshot JSON: {e}")))?;
    let manifests = snapshot.get("manifests");
    let field = |name: &str| manifests.and_then(|m| m.get(name)).and_then(Value::as_str);
    let (Some(model), Some(external)) = (field("model"), field("external")) else {
        crate::invalid_input!(
            "{source}: this snapshot has no manifests; export it again from a newer Studio"
        );
    };
    Ok(ManifestFiles {
        documents: read_str(model, source)?,
        external: if external.trim().is_empty() {
            Vec::new()
        } else {
            read_str(external, &format!("{source} (external)"))?
        },
    })
}

fn load_builtin(documents: &[ManifestDocument]) -> Result<Vec<LoadedManifest>> {
    let types = TranscodePool::builtin()?;
    documents
        .iter()
        .map(|document| document.load(&types))
        .collect()
}

/// Walk `path` into `out`. When `explicit` is true (a path the user named
/// with `-f`), non-yaml files are errors; when walking a directory they are
/// skipped, matching kubectl's directory walk. A board `.html` file is only
/// taken when named, so a saved board next to its YAML is not read twice.
fn collect_files(path: &Path, out: &mut Vec<PathBuf>, explicit: bool, html: bool) -> Result<()> {
    let meta = std::fs::metadata(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            invalid_input(format!("reading {}: {err}", path.display()))
        } else {
            anyhow::Error::new(err).context(format!("reading {}", path.display()))
        }
    })?;
    if meta.is_dir() {
        for entry in
            std::fs::read_dir(path).with_context(|| format!("listing {}", path.display()))?
        {
            collect_files(&entry?.path(), out, false, html)?;
        }
        return Ok(());
    }
    if has_extension(path, &["yaml", "yml"]) || (explicit && html && is_html(path)) {
        out.push(path.to_path_buf());
    } else if explicit {
        crate::invalid_input!(
            "{}: not a .yaml/.yml manifest file{} (unsupported)",
            path.display(),
            if html { " or .html board file" } else { "" }
        );
    }
    Ok(())
}

/// Parse every YAML document in one file.
pub fn parse_file(path: &Path) -> Result<Vec<LoadedManifest>> {
    load_builtin(&read_file(path)?)
}

fn read_file(path: &Path) -> Result<Vec<ManifestDocument>> {
    read_str(&read_text(path)?, &path.display().to_string())
}

pub(crate) fn read_text(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            invalid_input(format!("reading {}: {err}", path.display()))
        } else {
            anyhow::Error::new(err).context(format!("reading {}", path.display()))
        }
    })
}

/// Parse every YAML document in a string. `source` labels errors.
///
/// Documents deserialize straight into `serde_json::Value` (YAML is a JSON
/// superset for our purposes; non-string keys are rejected by serde_json).
pub fn parse_str(text: &str, source: &str) -> Result<Vec<LoadedManifest>> {
    load_builtin(&read_str(text, source)?)
}

/// Read every YAML document in a string without transcoding its spec.
pub fn read_str(text: &str, source: &str) -> Result<Vec<ManifestDocument>> {
    use serde::Deserialize as _;
    let mut out = Vec::new();
    for (i, doc) in serde_norway::Deserializer::from_str(text).enumerate() {
        let value = Value::deserialize(doc)
            .map_err(|e| invalid_input(format!("{source}#doc{i}: invalid YAML: {e}")))?;
        if value.is_null() {
            continue; // empty document (e.g. trailing `---`)
        }
        let label = format!("{source}#doc{i}");
        out.push(parse_document(value, &label).with_context(|| label.clone())?);
    }
    if out.is_empty() {
        crate::invalid_input!("{source}: no manifest documents found");
    }
    Ok(out)
}

fn parse_document(value: Value, source: &str) -> Result<ManifestDocument> {
    let Value::Object(mut root) = value else {
        crate::invalid_input!("manifest document must be a mapping");
    };
    for key in root.keys() {
        if !matches!(key.as_str(), "apiVersion" | "kind" | "metadata" | "spec") {
            crate::invalid_input!(
                "unknown top-level key {key:?} (expected apiVersion, kind, metadata, spec)"
            );
        }
    }

    let version_label = str_field(&root, "apiVersion")?;
    let kind_str = str_field(&root, "kind")?;
    let kind = pb::canonical::parse_kind(&kind_str)
        .ok_or_else(|| invalid_input(format!("unknown kind {kind_str:?}")))?;
    let expected = api_version(kind)?;
    if version_label != expected {
        crate::invalid_input!(
            "unsupported apiVersion {version_label:?} for kind {kind_str:?} (expected {expected:?})"
        );
    }

    let Some(Value::Object(metadata)) = root.remove("metadata") else {
        crate::invalid_input!("metadata must be a mapping");
    };
    for key in metadata.keys() {
        if !matches!(key.as_str(), "namespace" | "name" | "version") {
            crate::invalid_input!(
                "unknown metadata key {key:?} (expected namespace, name, version)"
            );
        }
    }
    let namespace = metadata
        .get("namespace")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid_input("metadata.namespace is required"))?
        .to_string();
    let name = metadata
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid_input("metadata.name is required"))?
        .to_string();
    let version = match metadata.get("version") {
        None => 1,
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .filter(|v| *v >= 1)
            .ok_or_else(|| invalid_input("metadata.version must be a positive integer"))?,
    };

    let spec = match root.remove("spec") {
        None => Map::new(),
        Some(Value::Object(m)) => m,
        Some(_) => crate::invalid_input!("spec must be a mapping"),
    };
    if spec.contains_key("id") {
        crate::invalid_input!("spec must not contain `id`: identity comes from metadata");
    }
    if spec.contains_key("system") {
        crate::invalid_input!("spec must not contain `system`: it is server-owned");
    }

    let entity_desc = entity_descriptor().context("Entity descriptor not found")?;
    let body_field = entity_desc
        .fields()
        .find(|f| f.name() == pb::canonical::kind_short(kind))
        .ok_or_else(|| anyhow!("Entity has no field for kind {kind_str:?}"))?;
    let FieldKind::Message(body_desc) = body_field.kind() else {
        anyhow::bail!("Entity field for {kind_str:?} is not a message");
    };

    let mut spec_value = Value::Object(spec);
    normalize_message(&mut spec_value, &body_desc, &namespace)?;
    let Value::Object(spec) = &mut spec_value else {
        unreachable!("spec stays an object through normalization");
    };
    spec.insert(
        "id".to_string(),
        serde_json::json!({
            "namespace": namespace,
            "slug": name,
            "version": version.to_string(),
        }),
    );

    let mut entity_json = Map::new();
    entity_json.insert(body_field.json_name().to_string(), spec_value);

    Ok(ManifestDocument {
        source: source.to_string(),
        kind,
        id: pb::Id {
            namespace,
            slug: name,
            version,
        },
        entity_json: Value::Object(entity_json),
    })
}

fn str_field(map: &Map<String, Value>, key: &str) -> Result<String> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| invalid_input(format!("{key} is required and must be a non-empty string")))
}

// ---------------------------------------------------------------------------
// Schema-aware normalization
// ---------------------------------------------------------------------------

/// True when `md` is a Ref-style wrapper: a single `id` field of type Id
/// (EventRef, CommandRef, ..., and EntityRef which adds a `kind` field).
pub(crate) fn is_ref_like(md: &MessageDescriptor) -> bool {
    // An EntityRef without its kind names no exact target.
    if md.full_name() == "trogonatlas.identity.v1alpha1.EntityRef" {
        return false;
    }
    md.get_field_by_name("id").is_some_and(|f| match f.kind() {
        FieldKind::Message(inner) => inner.full_name() == ID_MESSAGE,
        _ => false,
    })
}

/// The field to route a bare-string shorthand into, for Edge/Example
/// wrappers: the first field whose type is a Ref-like message.
pub(crate) fn shorthand_ref_field(
    md: &MessageDescriptor,
) -> Option<prost_reflect::FieldDescriptor> {
    if matches!(
        md.full_name(),
        "trogonatlas.architecture.v1alpha1.ArchitecturalEndpoint"
            | "trogonatlas.architecture.v1alpha1.SystemGroupMember"
            | "trogonatlas.architecture.v1alpha1.DomainMember"
            | "trogonatlas.architecture.v1alpha1.SystemActorTarget"
            | "trogonatlas.identity.v1alpha1.ContractMemberRef"
            | "trogonatlas.architecture.v1alpha1.ChannelAccess"
            | "trogonatlas.architecture.v1alpha1.StoreAccess"
            | "trogonatlas.identity.v1alpha1.ConnectionRef"
            | "trogonatlas.identity.v1alpha1.ResponsibilitySubject"
            | "trogonatlas.identity.v1alpha1.CatalogSubject"
            | "trogonatlas.decision.v1alpha1.DocumentSelection"
            | "trogonatlas.architecture.v1alpha1.TopologyStepTarget"
            | "trogonatlas.decision.v1alpha1.DecisionMaker"
            | "trogonatlas.architecture.v1alpha1.UiHosting"
    ) {
        return None;
    }
    md.fields().find(|f| match f.kind() {
        FieldKind::Message(inner) => is_ref_like(&inner),
        _ => false,
    })
}

/// Expand "slug", "ns/slug", or "ns/slug@version" into an Id object.
/// Version must be a positive integer (same rule as `metadata.version`).
/// Empty slug is invalid (proto identity contract).
fn expand_id_string(s: &str, default_ns: &str) -> Result<Value> {
    let (rest, version) = match s.rsplit_once('@') {
        Some((rest, v)) if v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty() => (rest, v),
        _ => (s, "1"),
    };
    let version_num: u64 = version.parse().map_err(|_| {
        invalid_input(format!(
            "id version must be a positive integer, got {version:?}"
        ))
    })?;
    if version_num < 1 {
        crate::invalid_input!("id version must be a positive integer, got {version_num}");
    }
    let (namespace, slug) = match rest.split_once('/') {
        Some((ns, slug)) if !ns.is_empty() => (ns, slug),
        _ => (default_ns, rest),
    };
    if slug.is_empty() {
        crate::invalid_input!("id slug is required and must be a non-empty string");
    }
    Ok(serde_json::json!({
        "namespace": namespace,
        "slug": slug,
        "version": version_num.to_string(),
    }))
}

fn parse_positive_version(value: &Value) -> Result<u64> {
    let n = value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| invalid_input("id version must be a positive integer"))?;
    if n < 1 {
        crate::invalid_input!("id version must be a positive integer, got {n}");
    }
    Ok(n)
}

fn normalize_id(value: &mut Value, default_ns: &str) -> Result<()> {
    if let Value::String(s) = value {
        *value = expand_id_string(s, default_ns)?;
        return Ok(());
    }
    if let Value::Object(map) = value {
        for key in map.keys() {
            if !matches!(key.as_str(), "namespace" | "slug" | "version") {
                crate::invalid_input!("unknown id key {key:?} (expected namespace, slug, version)");
            }
        }
        let ns_present = map
            .get("namespace")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        if !ns_present {
            map.insert(
                "namespace".to_string(),
                Value::String(default_ns.to_string()),
            );
        }
        if map
            .get("slug")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            crate::invalid_input!("id slug is required and must be a non-empty string");
        }
        match map.get("version") {
            None => {
                map.insert("version".to_string(), Value::String("1".to_string()));
            }
            Some(v) => {
                let n = parse_positive_version(v)?;
                map.insert("version".to_string(), Value::String(n.to_string()));
            }
        }
    }
    Ok(())
}

/// Recursively normalize a JSON value expected to be message `desc`.
fn normalize_message(value: &mut Value, desc: &MessageDescriptor, default_ns: &str) -> Result<()> {
    if desc.full_name() == ID_MESSAGE {
        return normalize_id(value, default_ns);
    }
    // Any-packed annotations are opaque to the schema walk.
    if desc.full_name().starts_with("google.protobuf.") {
        return Ok(());
    }
    if value.is_string() {
        if is_ref_like(desc) {
            let s = std::mem::take(value);
            *value = serde_json::json!({ "id": s });
        } else if let Some(ref_field) = shorthand_ref_field(desc) {
            let s = std::mem::take(value);
            let mut map = Map::new();
            map.insert(ref_field.json_name().to_string(), s);
            *value = Value::Object(map);
        } else {
            return Ok(());
        }
    }
    let Value::Object(map) = value else {
        return Ok(());
    };
    if desc.full_name() == "trogonatlas.architecture.v1alpha1.ClaimFieldSelector"
        && !map.contains_key("path")
        && !map.contains_key("opaque")
    {
        crate::invalid_input!("a field selector requires exactly one of path or opaque");
    }
    for (key, val) in map.iter_mut() {
        let Some(field) = desc
            .fields()
            .find(|f| f.json_name() == key || f.name() == key)
        else {
            continue; // unknown key: the transcoder rejects it with context
        };
        if field.is_map() {
            continue; // no map fields carry Ids in this schema
        }
        if field.is_list() {
            if let Value::Array(items) = val {
                for item in items {
                    normalize_field_value(item, &field, default_ns)?;
                }
            }
            continue;
        }
        normalize_field_value(val, &field, default_ns)?;
    }
    Ok(())
}

fn normalize_field_value(
    value: &mut Value,
    field: &prost_reflect::FieldDescriptor,
    default_ns: &str,
) -> Result<()> {
    match field.kind() {
        FieldKind::Message(md) => normalize_message(value, &md, default_ns),
        FieldKind::Enum(ed) if ed.full_name() == ENTITY_KIND_ENUM => {
            if let Value::String(s) = value {
                if !s.starts_with("ENTITY_KIND_") {
                    if let Some(kind) = pb::canonical::parse_kind(s) {
                        if let Some(variant) = ed.get_value(kind as i32) {
                            *value = Value::String(variant.name().to_string());
                        }
                    }
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use serde::Deserialize as _;

    use super::*;

    fn one(yaml: &str) -> LoadedManifest {
        let mut all = parse_str(yaml, "test.yaml").expect("parse");
        assert_eq!(all.len(), 1);
        all.remove(0)
    }

    fn assert_ambiguous_target_rejected(
        kind: &str,
        field: &str,
        ambiguous: Value,
        explicit: Value,
    ) {
        let schema = crate::manifest_schema::generate().unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        let mut document = serde_json::json!({
            "apiVersion": api_version(pb::canonical::parse_kind(kind).unwrap()).unwrap(),
            "kind": kind,
            "metadata": {"namespace":"catalog","name":"choice","version":1},
            "spec": {}
        });
        document["spec"][field] = ambiguous;
        assert!(
            parse_str(&document.to_string(), "ambiguous.yaml").is_err(),
            "{kind}.{field} must not choose an arm from a bare string"
        );
        assert!(!validator.is_valid(&document), "{kind}.{field}");

        document["spec"][field] = explicit;
        let parsed = parse_str(&document.to_string(), "explicit.yaml").unwrap();
        assert!(validator.is_valid(&document), "{kind}.{field}");
        match &parsed[0].entity.kind {
            Some(pb::entity::Kind::DesignGraph(graph)) => {
                let Some(pb::topology_step_target::Selection::Subflow(target)) =
                    &graph.steps[0].target.as_ref().unwrap().selection
                else {
                    panic!("expected an explicit subflow");
                };
                let id = target.id.as_ref().unwrap();
                assert_eq!(
                    (&*id.namespace, &*id.slug, id.version),
                    ("catalog", "child", 2)
                );
            }
            Some(pb::entity::Kind::Decision(decision)) => {
                assert!(matches!(
                    decision.decision_makers[0].assignee,
                    Some(pb::decision_maker::Assignee::Person(_))
                ));
                assert!(matches!(
                    decision.decision_makers[1].assignee,
                    Some(pb::decision_maker::Assignee::Team(_))
                ));
            }
            _ => panic!("unexpected owner"),
        }
    }

    #[test]
    fn ambiguous_topology_target_requires_a_typed_arm() {
        assert_ambiguous_target_rejected(
            "DesignGraph",
            "steps",
            serde_json::json!([{"stepId":{"value":"entry"},"target":"child@2"}]),
            serde_json::json!([{"stepId":{"value":"entry"},"target":{"subflow":"child@2"}}]),
        );
    }

    #[test]
    fn ambiguous_decision_maker_requires_a_typed_arm() {
        assert_ambiguous_target_rejected(
            "Decision",
            "decisionMakers",
            serde_json::json!(["reviewer@2"]),
            serde_json::json!([{"person":"reviewer@2"},{"team":"reviewers@3"}]),
        );
    }

    #[test]
    fn architecture_resources_roundtrip_exact_selectors_and_optional_claims() {
        let source = r"
apiVersion: architecture.atlas.trogonstack.com/v1alpha1
kind: Channel
metadata: { namespace: shop, name: delivery, version: 2 }
spec:
  title: Order delivery
  supersedes: delivery@1
  protocols: [{value: nats}]
  externalSystem: broker@3
  bindings:
    - connectionId: {value: '01963410-1000-7000-8000-000000000001'}
      observation:
        owner: {kind: automation_slice, id: observe-orders@4}
        ownerUid: owner-incarnation
        id: {value: '01963410-1000-7000-8000-000000000002'}
      parameterValues: {region: west}
---
apiVersion: architecture.atlas.trogonstack.com/v1alpha1
kind: DataStore
metadata: { namespace: shop, name: order-cache }
spec:
  title: Order cache
  storeClass: {known: KNOWN_CACHE}
  authoritative: false
  attachments:
    - connectionId: {value: '01963410-1000-7000-8000-000000000003'}
      readModel: order-feed@3
";
        let resources = parse_str(source, "resources.yaml").unwrap();
        assert_eq!(resources[0].kind, pb::EntityKind::Channel);
        assert_eq!(resources[1].kind, pb::EntityKind::DataStore);
        let Some(pb::entity::Kind::Channel(channel)) = &resources[0].entity.kind else {
            panic!("expected Channel");
        };
        let selector = channel.bindings[0].observation.as_ref().unwrap();
        assert_eq!(selector.owner_uid, "owner-incarnation");
        assert_eq!(
            selector
                .owner
                .as_ref()
                .unwrap()
                .id
                .as_ref()
                .unwrap()
                .version,
            4
        );
        assert_eq!(channel.supersedes.as_ref().unwrap().version, 1);
        let Some(pb::entity::Kind::DataStore(store)) = &resources[1].entity.kind else {
            panic!("expected DataStore");
        };
        assert_eq!(store.authoritative, Some(false));
        assert_eq!(
            store.attachments[0]
                .read_model
                .as_ref()
                .unwrap()
                .id
                .as_ref()
                .unwrap()
                .version,
            3
        );
        let types = TranscodePool::builtin().unwrap();
        let rendered = crate::export::render_board(
            &resources
                .iter()
                .map(|resource| resource.entity.clone())
                .collect::<Vec<_>>(),
            &[],
            &types,
        )
        .unwrap();
        assert_eq!(rendered.skipped, [] as [pb::SkippedEntity; 0]);
        let roundtrip = parse_str(&rendered.manifests, "export.yaml").unwrap();
        for resource in resources {
            let exported = roundtrip
                .iter()
                .find(|candidate| candidate.kind == resource.kind)
                .unwrap();
            assert_eq!(exported.entity, resource.entity);
        }
    }

    #[test]
    fn ui_failure_mode_roundtrips_through_an_atlas_manifest() {
        let source = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Ui
metadata: { namespace: shop, name: checkout }
spec:
  title: Checkout
  metadata:
    - '@type': type.googleapis.com/trogonatlas.eventmodel.v1alpha1.FailureModeAnnotation
      trigger: Connection lost
      behavior: Keep the cart visible
      recovery: Retry on reconnect
";
        let ui = one(source);
        let types = TranscodePool::builtin().unwrap();
        let exported =
            crate::export::render_board(std::slice::from_ref(&ui.entity), &[], &types).unwrap();
        assert_eq!(exported.skipped, [] as [pb::SkippedEntity; 0]);
        let original: Value = serde_norway::from_str(source).unwrap();
        let rendered: Value = serde_norway::from_str(&exported.manifests).unwrap();
        assert_eq!(rendered["spec"]["metadata"], original["spec"]["metadata"]);
        assert_eq!(one(&exported.manifests).entity, ui.entity);
    }

    #[test]
    fn parses_command_slice_with_shorthand_refs() {
        let m = one(r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: CommandSlice
metadata:
  namespace: shop
  name: place-order-slice
spec:
  title: Place order
  ui: checkout
  command: place-order
  emittedEvents:
    - order.placed
    - upstream/payment.requested@2
");
        assert_eq!(m.kind, pb::EntityKind::CommandSlice);
        assert_eq!(m.id.namespace, "shop");
        assert_eq!(m.id.slug, "place-order-slice");
        assert_eq!(m.id.version, 1);
        let Some(pb::entity::Kind::CommandSlice(slice)) = m.entity.kind else {
            panic!("expected commandSlice");
        };
        assert_eq!(slice.title, "Place order");
        let cmd = slice.command.unwrap().command.unwrap().id.unwrap();
        assert_eq!(
            (cmd.namespace.as_str(), cmd.slug.as_str(), cmd.version),
            ("shop", "place-order", 1)
        );
        let ui = slice.ui.unwrap().ui.unwrap().id.unwrap();
        assert_eq!(ui.slug, "checkout");
        let events: Vec<pb::Id> = slice
            .emitted_events
            .into_iter()
            .map(|e| e.event.unwrap().id.unwrap())
            .collect();
        assert_eq!(
            (
                events[0].namespace.as_str(),
                events[0].slug.as_str(),
                events[0].version
            ),
            ("shop", "order.placed", 1)
        );
        assert_eq!(
            (
                events[1].namespace.as_str(),
                events[1].slug.as_str(),
                events[1].version
            ),
            ("upstream", "payment.requested", 2)
        );
    }

    #[test]
    fn scenario_string_ids_survive_normalization() {
        let m = one(r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: AutomationSlice
metadata:
  namespace: shop
  name: fulfill-auto
spec:
  title: Auto fulfill
  sourceReadModels: [order-queue]
  processor: fulfiller
  emittedCommand: fulfill
  scenarios:
    - id: happy
      title: Row appears
      given: [order-queue]
      whenDoc: poll finds a row
      then: fulfill
    - id: idle
      title: Queue empty
      given: [order-queue]
      whenDoc: poll finds nothing
      noCommand: {doc: nothing to fulfill}
");
        let Some(pb::entity::Kind::AutomationSlice(slice)) = m.entity.kind else {
            panic!("expected automationSlice");
        };
        assert_eq!(slice.scenarios.len(), 2);
        // Scenario id stays the literal string, NOT expanded into an Id.
        assert_eq!(slice.scenarios[0].id, "happy");
        let given = slice.scenarios[0].given[0]
            .read_model
            .clone()
            .unwrap()
            .id
            .unwrap();
        assert_eq!(given.slug, "order-queue");
        assert_eq!(given.namespace, "shop");
        let then = slice.scenarios[0]
            .then_command()
            .unwrap()
            .id
            .clone()
            .unwrap();
        assert_eq!(then.slug, "fulfill");
        assert_eq!(
            slice.scenarios[1].outcome,
            Some(pb::automation_scenario::Outcome::NoCommand(pb::NoCommand {
                doc: "nothing to fulfill".into(),
            }))
        );
        let rms: Vec<pb::Id> = slice
            .source_read_models
            .into_iter()
            .map(|e| e.read_model.unwrap().id.unwrap())
            .collect();
        assert_eq!(rms[0].slug, "order-queue");
    }

    #[test]
    fn event_model_members_accept_kind_aliases() {
        let m = one(r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata:
  namespace: shop
  name: shop-model
spec:
  title: Shop
  members:
    - kind: storyboard
      id: buy-flow
    - kind: read-model
      id: order-status
");
        let Some(pb::entity::Kind::EventModel(em)) = m.entity.kind else {
            panic!("expected eventModel");
        };
        assert_eq!(em.members[0].kind, pb::EntityKind::Storyboard as i32);
        assert_eq!(em.members[0].id.clone().unwrap().slug, "buy-flow");
        assert_eq!(em.members[1].kind, pb::EntityKind::ReadModel as i32);
    }

    #[test]
    fn metadata_version_defaults_and_parses() {
        let m = one(r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: shop, name: order.placed, version: 3 }
spec: { title: Order placed }
");
        assert_eq!(m.id.version, 3);
        let Some(pb::entity::Kind::Event(ev)) = m.entity.kind else {
            panic!("expected event");
        };
        assert_eq!(ev.id.unwrap().version, 3);
    }

    #[test]
    fn rejects_unknown_kind_and_top_level_keys() {
        let err = parse_str(
            "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Widget\nmetadata: {namespace: a, name: b}\n",
            "t",
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("unknown kind"), "{err:#}");

        let err = parse_str(
            "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {namespace: a, name: b}\nstatus: {}\n",
            "t",
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("unknown top-level key"),
            "{err:#}"
        );
    }

    #[test]
    fn rejects_wrong_api_version_and_spec_id() {
        let err = parse_str(
            "apiVersion: v1\nkind: Event\nmetadata: {namespace: a, name: b}\n",
            "t",
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("unsupported apiVersion"),
            "{err:#}"
        );

        let err = parse_str(
            "apiVersion: atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {namespace: a, name: b}\n",
            "t",
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("unsupported apiVersion"),
            "{err:#}"
        );

        let err = parse_str(
            "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {namespace: a, name: b}\nspec: {id: {slug: x}}\n",
            "t",
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("must not contain `id`"),
            "{err:#}"
        );
    }

    #[test]
    fn rejects_unknown_spec_fields_via_transcoder() {
        let err = parse_str(
            "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {namespace: a, name: b}\nspec: {titel: typo}\n",
            "t",
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("titel"), "{err:#}");
    }

    #[test]
    fn multi_document_files_parse_in_order() {
        let all = parse_str(
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: shop, name: a }
spec: { title: A }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Command
metadata: { namespace: shop, name: b }
spec: { title: B }
",
            "t",
        )
        .expect("parse");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, pb::EntityKind::Event);
        assert_eq!(all[1].kind, pb::EntityKind::Command);
    }

    // Compile-time-ish guard that the FromYamlDoc trait stays wired.
    #[test]
    fn yaml_scalar_docs_are_skipped_gracefully() {
        let err = parse_str("---\n", "t").unwrap_err();
        assert!(
            format!("{err:#}").contains("no manifest documents"),
            "{err:#}"
        );
        let _ = serde_json::Value::deserialize(serde_norway::Deserializer::from_str("x: 1"))
            .expect("yaml to json");
    }

    // Regression: metadata.version rejects <1, but Id shorthand `@0` and
    // nested Id objects with version 0 were accepted, producing refs the
    // rest of the toolchain treats as invalid / non-positive.
    #[test]
    fn rejects_zero_version_in_id_shorthand() {
        let err = parse_str(
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: CommandSlice
metadata: { namespace: shop, name: place-order-slice }
spec:
  title: Place order
  command: place-order@0
",
            "t",
        )
        .expect_err("version 0 in @version shorthand must be rejected");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("version") && (msg.contains("positive") || msg.contains('0')),
            "expected a version-rejection error, got: {msg}"
        );
    }

    #[test]
    fn rejects_zero_version_in_nested_id_object() {
        let err = parse_str(
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: shop, name: shop-model }
spec:
  title: Shop
  members:
    - kind: storyboard
      id: { slug: buy-flow, version: 0 }
",
            "t",
        )
        .expect_err("version 0 in nested Id object must be rejected");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("version") && (msg.contains("positive") || msg.contains('0')),
            "expected a version-rejection error, got: {msg}"
        );
    }

    // Proto identity contract: empty slug is invalid. Shorthand refs like
    // "shop/" or nested `{ slug: "" }` must fail at parse time, not only when
    // the server later rejects the put.
    #[test]
    fn rejects_empty_slug_in_id_shorthand() {
        let err = parse_str(
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: CommandSlice
metadata: { namespace: shop, name: place-order-slice }
spec:
  title: Place order
  command: shop/
",
            "t",
        )
        .expect_err("empty slug in ns/slug shorthand must be rejected");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("slug") && (msg.contains("empty") || msg.contains("required")),
            "expected empty-slug rejection, got: {msg}"
        );
    }

    #[test]
    fn rejects_empty_slug_in_nested_id_object() {
        let err = parse_str(
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: shop, name: shop-model }
spec:
  title: Shop
  members:
    - kind: storyboard
      id: { slug: '' }
",
            "t",
        )
        .expect_err("empty slug in nested Id object must be rejected");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("slug") && (msg.contains("empty") || msg.contains("required")),
            "expected empty-slug rejection, got: {msg}"
        );
    }

    #[test]
    fn accepts_entity_kind_prefix_as_manifest_kind() {
        let m = one(r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: ENTITY_KIND_EVENT
metadata: { namespace: shop, name: order.placed }
spec: { title: Order placed }
");
        assert_eq!(m.kind, pb::EntityKind::Event);
    }

    #[test]
    fn rejects_unknown_keys_in_id_object() {
        // EntityRef.id is a real Id message; typo must not be silently dropped.
        let err = parse_str(
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: shop, name: shop-model }
spec:
  title: Shop
  members:
    - kind: storyboard
      id: { namespace: shop, slug: buy-flow, version: 1, typo: oops }
",
            "t",
        )
        .expect_err("unknown Id field must be rejected");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("typo") || msg.contains("unknown"),
            "expected unknown-field rejection mentioning typo, got: {msg}"
        );
    }

    #[test]
    fn load_paths_rejects_explicit_non_yaml_file() {
        let dir = tempfile::Builder::new()
            .prefix("trogon-atlas-manifest-nonyaml-")
            .tempdir()
            .unwrap();
        let yaml_path = dir.path().join("ok.yaml");
        let txt_path = dir.path().join("override.json");
        std::fs::write(
            &yaml_path,
            r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: shop, name: a }
spec: { title: A }
",
        )
        .unwrap();
        std::fs::write(&txt_path, r#"{"not":"a manifest"}"#).unwrap();

        // Explicitly naming a non-yaml file must not silently drop it while
        // still applying the yaml sibling (kubectl errors on -f of a bad type).
        let err = load_paths(&[yaml_path, txt_path])
            .expect_err("explicit non-yaml path must be rejected, not silently skipped");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("override.json")
                || msg.contains("not a")
                || msg.contains(".yaml")
                || msg.contains("unsupported"),
            "error should name the rejected file or reason, got: {msg}"
        );
    }

    /// The data block as Studio's Export HTML writes it: every `<` in the
    /// JSON escaped, so a `</script>` inside a doc cannot end the block.
    fn board_html(snapshot: &Value) -> String {
        let data = serde_json::to_string(snapshot)
            .unwrap()
            .replace('<', "\\u003c");
        format!(
            "<!doctype html>\n<html><body><div id=\"root\"></div>\n\
             <script id=\"atlas-snapshot\" type=\"application/json\">{data}</script>\n\
             <script type=\"module\">console.log('\\x3C/script>')</script>\n</body></html>\n"
        )
    }

    const BOARD_EVENT: &str = "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: acme-checkout, name: order.placed }
spec: { title: 'ends with </script>' }
";

    const FOREIGN_EVENT: &str = "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: acme-payments, name: payment.captured }
spec: { title: Payment captured }
";

    #[test]
    fn board_html_reads_the_model_and_keeps_external_entities_apart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("board.html");
        let snapshot = serde_json::json!({
            "version": 1,
            "responses": {},
            "manifests": { "model": BOARD_EVENT, "external": FOREIGN_EVENT },
        });
        std::fs::write(&path, board_html(&snapshot)).unwrap();

        let files = read_paths(&[path]).unwrap();
        let loaded = load_builtin(&files.documents).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id.slug, "order.placed");
        let Some(pb::entity::Kind::Event(event)) = loaded[0].entity.kind.as_ref() else {
            panic!("expected an event");
        };
        assert_eq!(event.title, "ends with </script>");
        let external: Vec<_> = files.external.iter().map(|d| d.id.slug.as_str()).collect();
        assert_eq!(external, ["payment.captured"]);
    }

    #[test]
    fn board_html_without_manifests_asks_for_a_new_export() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.html");
        std::fs::write(&path, board_html(&serde_json::json!({ "responses": {} }))).unwrap();
        let err = read_paths(&[path]).unwrap_err();
        assert!(format!("{err:#}").contains("export it again"), "{err:#}");

        let page = dir.path().join("page.html");
        std::fs::write(&page, "<html><body>hello</body></html>").unwrap();
        let err = read_paths(&[page]).unwrap_err();
        assert!(format!("{err:#}").contains("atlas-snapshot"), "{err:#}");
    }

    #[test]
    fn html_is_read_only_when_named_and_never_formatted() {
        let dir = tempfile::tempdir().unwrap();
        let html = dir.path().join("board.html");
        let snapshot = serde_json::json!({ "manifests": { "model": BOARD_EVENT, "external": "" } });
        std::fs::write(&html, board_html(&snapshot)).unwrap();
        std::fs::write(dir.path().join("payments.yaml"), FOREIGN_EVENT).unwrap();

        // A directory walk keeps to YAML, so a saved board next to manifests is not applied twice.
        let walked = read_paths(&[dir.path().to_path_buf()]).unwrap();
        let slugs: Vec<_> = walked
            .documents
            .iter()
            .map(|d| d.id.slug.as_str())
            .collect();
        assert_eq!(slugs, ["payment.captured"]);
        assert!(read_paths(std::slice::from_ref(&html))
            .unwrap()
            .external
            .is_empty());
        assert!(collect_yaml_files(&[html]).is_err());
    }
}
