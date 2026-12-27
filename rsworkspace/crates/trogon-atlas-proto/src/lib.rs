#[rustfmt::skip]
#[allow(clippy::all, clippy::pedantic, clippy::unwrap_used, clippy::expect_used)]
#[path = "gen/mod.rs"]
mod generated;

pub use generated::trogonatlas::{
    adr::v1alpha1::*,
    analysis::v1alpha1::*,
    annotation::v1alpha1::*,
    api::{adr::v1alpha1 as decision_log, v1alpha1::*},
    architecture::v1alpha1::*,
    attestation::v1alpha1::*,
    catalog::v1alpha1::*,
    decision::v1alpha1::*,
    eventmodel::v1alpha1::*,
    graph::v1alpha1::*,
    identity::v1alpha1::*,
    model::v1alpha1::*,
    r#type::v1alpha1::*,
    responsibility::v1alpha1::*,
    schema::v1alpha1::*,
    source::v1alpha1::*,
    strategic::v1alpha1::*,
    validation::v1alpha1::*,
};

pub const SCHEMA_VERSION: &str = "trogonatlas.api.v1alpha1";

impl ExploreVocabulariesRequest {
    pub fn validate_size(&self) -> Result<(), String> {
        const MAX_DESCRIPTION_BYTES: usize = 16 * 1024;
        const MAX_SELECTED_TERMS: usize = 256;
        if self.description.len() > MAX_DESCRIPTION_BYTES {
            return Err(format!(
                "description exceeds {MAX_DESCRIPTION_BYTES} UTF-8 bytes"
            ));
        }
        if self.selected_terms.len() > MAX_SELECTED_TERMS {
            return Err(format!(
                "provide at most {MAX_SELECTED_TERMS} selected_terms"
            ));
        }
        Ok(())
    }
}

impl AutomationScenario {
    /// The command this scenario issues, or `None` when its outcome is
    /// `no_command` or unset.
    pub fn then_command(&self) -> Option<&CommandRef> {
        match &self.outcome {
            Some(automation_scenario::Outcome::Then(t)) => t.command.as_ref(),
            _ => None,
        }
    }
}

/// Wire contract revision this build speaks, advertised by the server as
/// `GetServerInfoResponse.contract_revision` and checked by clients before
/// mutating. See `docs/explanation/wire-compatibility.md` for when it changes.
pub const CONTRACT_REVISION: u32 = 36;

/// Oldest server contract revision clients built from this tree mutate
/// against.
pub const MIN_SERVER_CONTRACT_REVISION: u32 = 35;

/// Oldest client contract revision a server built from this tree accepts
/// mutations from.
pub const MIN_CLIENT_CONTRACT_REVISION: u32 = 35;

/// Serialized `FileDescriptorSet` for the schema, for reflection-based
/// tooling (textproto/JSON transcoding).
pub const FILE_DESCRIPTOR_SET: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/descriptor.binpb"));

/// Hashable identity newtype carrying the (kind, namespace, slug, version)
/// quadruple. Replaces the ad-hoc `(EntityKind, String, String, u64)` tuple
/// used as a HashMap/HashSet key across the validation and graph passes, and
/// gives misorderings a compile error, equips lookups with a `Display`
/// matching `canonical::id_string`, and concentrates conversion from a
/// `(kind, &Id)` pair in one place.
///
/// The `Id` fields (`namespace`, `slug`) must be valid id components as
/// validated by `trogon_atlas_core::validate_id_component` before key
/// construction. This type does not re-validate; callers are responsible.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntityKey {
    pub kind: EntityKind,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
}

impl EntityKey {
    #[must_use]
    pub fn new(kind: EntityKind, id: &Id) -> Self {
        Self {
            kind,
            namespace: id.namespace.clone(),
            slug: id.slug.clone(),
            version: id.version,
        }
    }

    #[must_use]
    pub fn id(&self) -> Id {
        Id {
            namespace: self.namespace.clone(),
            slug: self.slug.clone(),
            version: self.version,
        }
    }
}

impl std::fmt::Display for EntityKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", canonical::id_string(self.kind, &self.id()))
    }
}

impl From<(EntityKind, &Id)> for EntityKey {
    fn from((kind, id): (EntityKind, &Id)) -> Self {
        Self::new(kind, id)
    }
}

/// Kind-less identity newtype carrying the (namespace, slug, version) triple.
/// Used when a HashMap/HashSet is keyed by Id regardless of entity kind
/// (e.g. swimlane-by-stream lookups, per-id processor maps).
///
/// The `Id` fields (`namespace`, `slug`) must be valid id components as
/// validated by `trogon_atlas_core::validate_id_component` before key
/// construction. This type does not re-validate; callers are responsible.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdKey {
    pub namespace: String,
    pub slug: String,
    pub version: u64,
}

impl IdKey {
    #[must_use]
    pub fn new(id: &Id) -> Self {
        Self {
            namespace: id.namespace.clone(),
            slug: id.slug.clone(),
            version: id.version,
        }
    }

    #[must_use]
    pub fn id(&self) -> Id {
        Id {
            namespace: self.namespace.clone(),
            slug: self.slug.clone(),
            version: self.version,
        }
    }
}

impl std::fmt::Display for IdKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}@{}", self.namespace, self.slug, self.version)
    }
}

impl From<&Id> for IdKey {
    fn from(id: &Id) -> Self {
        Self::new(id)
    }
}

pub mod canonical {
    use super::{field_type::Kind as FieldTypeKind, EntityKind, Id};

    /// Stable label for a field's kind: what tools print and compare.
    #[must_use]
    pub fn field_type_label(t: &super::FieldType) -> &'static str {
        match t.kind.as_ref() {
            Some(FieldTypeKind::String(_)) => "string",
            Some(FieldTypeKind::Bool(_)) => "bool",
            Some(FieldTypeKind::Int(_)) => "int",
            Some(FieldTypeKind::Float(_)) => "float",
            Some(FieldTypeKind::Timestamp(_)) => "timestamp",
            Some(FieldTypeKind::Uuid(_)) => "uuid",
            Some(FieldTypeKind::Bytes(_)) => "bytes",
            Some(FieldTypeKind::Enumeration(_)) => "enum",
            Some(FieldTypeKind::Object(_)) => "object",
            Some(FieldTypeKind::Ref(_)) => "ref",
            None => "unspecified",
        }
    }

    /// Two field types are flow-compatible when their kinds match; the
    /// per-kind configuration refines, it does not re-type.
    ///
    /// Returns `false` when either argument is `None`.
    #[must_use]
    pub fn field_types_compatible(
        a: Option<&super::FieldType>,
        b: Option<&super::FieldType>,
    ) -> bool {
        match (a, b) {
            (Some(x), Some(y)) => field_type_label(x) == field_type_label(y),
            _ => false,
        }
    }

    /// Canonical Id string used as the key in projection maps and as a
    /// stable hashable identifier for entities. Format:
    ///   `"<kind>:<namespace>/<slug>@<version>"`
    /// `kind` is the lowercase short form of the `EntityKind` enum
    /// (e.g. "event", "`command_slice`"). Callers may construct this from
    /// an Id; do not parse it back; use the entity's own Id field for
    /// semantic decisions.
    pub fn id_string(kind: EntityKind, id: &Id) -> String {
        debug_assert!(
            kind != EntityKind::Unspecified,
            "id_string called with EntityKind::Unspecified; caller must supply a concrete kind"
        );
        if kind == EntityKind::Unspecified {
            tracing::error!(
                namespace = %id.namespace,
                slug = %id.slug,
                version = id.version,
                "id_string called with EntityKind::Unspecified; emitting sentinel key"
            );
        }
        format!(
            "{}:{}/{}@{}",
            kind_short(kind),
            id.namespace,
            id.slug,
            id.version
        )
    }

    #[must_use]
    pub fn kind_short(kind: EntityKind) -> &'static str {
        match kind {
            EntityKind::Unspecified => "unspecified",
            EntityKind::Event => "event",
            EntityKind::Command => "command",
            EntityKind::ReadModel => "read_model",
            EntityKind::Processor => "processor",
            EntityKind::Ui => "ui",
            EntityKind::Persona => "persona",
            EntityKind::Swimlane => "swimlane",
            EntityKind::CommandSlice => "command_slice",
            EntityKind::ReadModelSlice => "read_model_slice",
            EntityKind::AutomationSlice => "automation_slice",
            EntityKind::Storyboard => "storyboard",
            EntityKind::EventModel => "event_model",
            EntityKind::Component => "component",
            EntityKind::ExternalSystem => "external_system",
            EntityKind::Tracker => "tracker",
            EntityKind::BoundedContext => "bounded_context",
            EntityKind::Domain => "domain",
            EntityKind::Subdomain => "subdomain",
            EntityKind::Schema => "schema",
            EntityKind::Project => "project",
            EntityKind::Screen => "screen",
            EntityKind::Term => "term",
            EntityKind::Ambiguity => "ambiguity",
            EntityKind::UiSlice => "ui_slice",
            EntityKind::ServiceLevelIndicator => "service_level_indicator",
            EntityKind::ServiceLevelObjective => "service_level_objective",
            EntityKind::AlertPolicy => "alert_policy",
            EntityKind::AlertNotificationTarget => "alert_notification_target",
            EntityKind::TypeLibrary => "type_library",
            EntityKind::Channel => "channel",
            EntityKind::DataStore => "data_store",
            EntityKind::Specification => "specification",
            EntityKind::DataProduct => "data_product",
            EntityKind::Team => "team",
            EntityKind::Person => "person",
            EntityKind::Decision => "decision",
            EntityKind::Document => "document",
            EntityKind::DesignGraph => "design_graph",
            EntityKind::SystemGroup => "system_group",
            EntityKind::Enumeration => "enumeration",
        }
    }

    /// Every concrete `EntityKind` in declaration order. Single source of
    /// truth for "the set of kinds": extending the proto enum means
    /// extending this list, and downstream code (`parse_kind`, kind
    /// allow-lists, exhaustive iteration) reads it directly.
    pub const ALL_KINDS: &[EntityKind] = &[
        EntityKind::Event,
        EntityKind::Command,
        EntityKind::ReadModel,
        EntityKind::Processor,
        EntityKind::Ui,
        EntityKind::Persona,
        EntityKind::Swimlane,
        EntityKind::CommandSlice,
        EntityKind::ReadModelSlice,
        EntityKind::AutomationSlice,
        EntityKind::Storyboard,
        EntityKind::EventModel,
        EntityKind::Component,
        EntityKind::ExternalSystem,
        EntityKind::Tracker,
        EntityKind::BoundedContext,
        EntityKind::Domain,
        EntityKind::Subdomain,
        EntityKind::Schema,
        EntityKind::Project,
        EntityKind::Screen,
        EntityKind::Term,
        EntityKind::Ambiguity,
        EntityKind::UiSlice,
        EntityKind::ServiceLevelIndicator,
        EntityKind::ServiceLevelObjective,
        EntityKind::AlertPolicy,
        EntityKind::AlertNotificationTarget,
        EntityKind::TypeLibrary,
        EntityKind::Channel,
        EntityKind::DataStore,
        EntityKind::Specification,
        EntityKind::DataProduct,
        EntityKind::Team,
        EntityKind::Person,
        EntityKind::Decision,
        EntityKind::Document,
        EntityKind::DesignGraph,
        EntityKind::SystemGroup,
        EntityKind::Enumeration,
    ];

    /// Parse a kind string into an `EntityKind`. Accepts the canonical
    /// `snake_case` form (`read_model`), the alphanumeric collapse
    /// (`readmodel`), the dash-separated form (`read-model`), and the
    /// proto enum / wire name (`ENTITY_KIND_READ_MODEL`). Case
    /// insensitive. Returns the `EntityKind` on a unique match.
    ///
    /// The lookup uses a precomputed static table; no per-call allocation.
    pub fn parse_kind(s: &str) -> Option<EntityKind> {
        use std::{collections::HashMap, sync::LazyLock};
        static TABLE: LazyLock<HashMap<String, EntityKind>> = LazyLock::new(|| {
            let mut m = HashMap::new();
            for &k in ALL_KINDS {
                let canonical = kind_short(k);
                m.insert(canonical.to_string(), k);
                let collapsed = canonical.replace('_', "");
                m.entry(collapsed).or_insert(k);
                let dashed = canonical.replace('_', "-");
                m.entry(dashed).or_insert(k);
            }
            m
        });
        let lowered = s.trim().to_ascii_lowercase().replace('-', "_");
        // Wire / proto-JSON names are `ENTITY_KIND_EVENT`; strip so the same
        // table serves MCP, CLI, manifests, and studio query strings.
        let normalized = lowered
            .strip_prefix("entity_kind_")
            .unwrap_or(lowered.as_str());
        if let Some(&k) = TABLE.get(normalized) {
            return Some(k);
        }
        let collapsed = normalized.replace('_', "");
        TABLE.get(&collapsed).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::{canonical::*, EntityKind};

    #[test]
    fn all_kinds_length_matches_highest_variant() {
        let max_discriminant = ALL_KINDS.iter().map(|&k| k as i32).max().unwrap_or(0);
        #[allow(clippy::expect_used)]
        let all_kinds_len =
            i32::try_from(ALL_KINDS.len()).expect("ALL_KINDS is too large to fit in i32");
        assert_eq!(
            all_kinds_len, max_discriminant,
            "ALL_KINDS length must equal the highest enum discriminant; \
             add the new kind to ALL_KINDS when extending the proto enum"
        );
    }

    #[test]
    fn all_kinds_contains_no_duplicates() {
        use std::collections::HashSet;
        let discriminants: HashSet<i32> = ALL_KINDS.iter().map(|&k| k as i32).collect();
        assert_eq!(
            discriminants.len(),
            ALL_KINDS.len(),
            "ALL_KINDS contains duplicate discriminants; each kind must appear exactly once"
        );
    }

    // This test validates the release-mode contract: id_string(Unspecified)
    // must not panic and must produce an "unspecified:" prefixed string so
    // miscalled sites are visible in logs. The debug_assert inside
    // id_string fires in debug builds (including `cargo test`), so this
    // test is gated on release semantics only.
    #[test]
    #[cfg(not(debug_assertions))]
    fn id_string_with_unspecified_is_safe_in_release() {
        let id = super::Id {
            namespace: "ns".into(),
            slug: "slug".into(),
            version: 1,
        };
        let s = id_string(EntityKind::Unspecified, &id);
        assert!(
            s.starts_with("unspecified:"),
            "id_string(Unspecified) must produce an 'unspecified:' prefixed string in release, got: {s}"
        );
    }

    #[test]
    fn all_kinds_round_trip_through_kind_short_and_parse_kind() {
        for &k in ALL_KINDS {
            let short = kind_short(k);
            let parsed = parse_kind(short).unwrap_or_else(|| {
                panic!("parse_kind failed to round-trip kind_short({k:?}) = {short:?}")
            });
            assert_eq!(parsed, k, "round-trip mismatch for {k:?}");
        }
    }

    #[test]
    fn parse_kind_accepts_dash_form() {
        assert_eq!(parse_kind("read-model"), Some(EntityKind::ReadModel));
        assert_eq!(parse_kind("command-slice"), Some(EntityKind::CommandSlice));
        assert_eq!(
            parse_kind("automation-slice"),
            Some(EntityKind::AutomationSlice)
        );
    }

    #[test]
    fn parse_kind_accepts_collapsed_form() {
        assert_eq!(parse_kind("readmodel"), Some(EntityKind::ReadModel));
        assert_eq!(parse_kind("commandslice"), Some(EntityKind::CommandSlice));
        assert_eq!(
            parse_kind("boundedcontext"),
            Some(EntityKind::BoundedContext)
        );
    }

    #[test]
    fn parse_kind_is_case_insensitive() {
        assert_eq!(parse_kind("EVENT"), Some(EntityKind::Event));
        assert_eq!(parse_kind("ReadModel"), Some(EntityKind::ReadModel));
    }

    #[test]
    fn parse_kind_returns_none_for_unknown() {
        assert_eq!(parse_kind("not_a_kind"), None);
        assert_eq!(parse_kind(""), None);
    }

    // Wire / proto-enum names (`ENTITY_KIND_EVENT`) are what gRPC JSON and the
    // studio BFF speak. parse_kind already accepts snake/dash/collapsed forms;
    // rejecting the ENTITY_KIND_ prefix forces callers to translate by hand
    // and breaks copy-paste from wire payloads into MCP/CLI/manifests.
    #[test]
    fn parse_kind_accepts_entity_kind_prefix() {
        assert_eq!(parse_kind("ENTITY_KIND_EVENT"), Some(EntityKind::Event));
        assert_eq!(
            parse_kind("ENTITY_KIND_READ_MODEL"),
            Some(EntityKind::ReadModel)
        );
        assert_eq!(
            parse_kind("entity_kind_command_slice"),
            Some(EntityKind::CommandSlice)
        );
        assert_eq!(parse_kind("ENTITY_KIND_UNSPECIFIED"), None);
        assert_eq!(parse_kind("ENTITY_KIND_NOT_A_KIND"), None);
    }

    #[test]
    fn kind_short_covers_all_kinds() {
        for &k in ALL_KINDS {
            let s = kind_short(k);
            assert!(!s.is_empty(), "kind_short returned empty for {k:?}");
            assert_ne!(s, "unspecified", "ALL_KINDS must not contain Unspecified");
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "missing descriptors must fail the contract tests"
)]
mod namespace_contract {
    use std::collections::{BTreeMap, BTreeSet};

    use prost::Message;
    use prost_types::{
        DescriptorProto, EnumDescriptorProto, FileDescriptorProto, FileDescriptorSet,
        MethodDescriptorProto, ServiceDescriptorProto,
    };

    use super::{
        atlas_service_client, atlas_service_server, decision_log, CONTRACT_REVISION,
        FILE_DESCRIPTOR_SET, MIN_CLIENT_CONTRACT_REVISION, MIN_SERVER_CONTRACT_REVISION,
        SCHEMA_VERSION,
    };

    fn descriptor_set() -> FileDescriptorSet {
        FileDescriptorSet::decode(FILE_DESCRIPTOR_SET).expect("FILE_DESCRIPTOR_SET must decode")
    }

    fn collect_messages(
        package: &str,
        prefix: &str,
        messages: &[DescriptorProto],
        names: &mut BTreeSet<String>,
        by_name: &mut BTreeMap<String, DescriptorProto>,
    ) {
        for message in messages {
            let name = message.name.as_deref().expect("message name");
            let full = if prefix.is_empty() {
                format!("{package}.{name}")
            } else {
                format!("{prefix}.{name}")
            };
            names.insert(full.clone());
            by_name.insert(full.clone(), message.clone());
            for nested_enum in &message.enum_type {
                collect_enum(&full, nested_enum, names);
            }
            collect_messages(package, &full, &message.nested_type, names, by_name);
        }
    }

    fn collect_enum(prefix: &str, enumeration: &EnumDescriptorProto, names: &mut BTreeSet<String>) {
        let name = enumeration.name.as_deref().expect("enum name");
        names.insert(format!("{prefix}.{name}"));
    }

    fn collect_service(
        package: &str,
        service: &ServiceDescriptorProto,
        names: &mut BTreeSet<String>,
        methods: &mut BTreeMap<String, MethodDescriptorProto>,
    ) {
        let service_name = service.name.as_deref().expect("service name");
        let full = format!("{package}.{service_name}");
        names.insert(full.clone());
        for method in &service.method {
            let method_name = method.name.as_deref().expect("method name");
            methods.insert(format!("{full}.{method_name}"), method.clone());
        }
    }

    struct Index {
        names: BTreeSet<String>,
        messages: BTreeMap<String, DescriptorProto>,
        methods: BTreeMap<String, MethodDescriptorProto>,
        packages: BTreeSet<String>,
        files: Vec<FileDescriptorProto>,
    }

    fn index() -> Index {
        let set = descriptor_set();
        let mut names = BTreeSet::new();
        let mut messages = BTreeMap::new();
        let mut methods = BTreeMap::new();
        let mut packages = BTreeSet::new();
        for file in &set.file {
            let package = file.package.clone().unwrap_or_default();
            if !package.is_empty() {
                packages.insert(package.clone());
            }
            collect_messages(&package, "", &file.message_type, &mut names, &mut messages);
            for enumeration in &file.enum_type {
                collect_enum(&package, enumeration, &mut names);
            }
            for service in &file.service {
                collect_service(&package, service, &mut names, &mut methods);
            }
        }
        Index {
            names,
            messages,
            methods,
            packages,
            files: set.file,
        }
    }

    #[test]
    fn moved_and_retained_symbols_resolve_from_the_descriptor_pool() {
        let index = index();
        for name in [
            "trogonatlas.model.v1alpha1.Entity",
            "trogonatlas.identity.v1alpha1.EntityKind",
            "trogonatlas.schema.v1alpha1.Schema",
            "trogonatlas.eventmodel.v1alpha1.Event",
            "trogonatlas.strategic.v1alpha1.Term",
            "trogonatlas.architecture.v1alpha1.Channel",
            "trogonatlas.responsibility.v1alpha1.Team",
            "trogonatlas.decision.v1alpha1.Decision",
        ] {
            assert!(
                index.names.contains(name),
                "expected descriptor symbol {name}"
            );
        }
        for name in [
            "trogonatlas.eventmodel.v1alpha1.Entity",
            "trogonatlas.eventmodel.v1alpha1.EntityKind",
            "trogonatlas.eventmodel.v1alpha1.Schema",
            "trogonatlas.eventmodel.v1alpha1.Term",
            "trogonatlas.eventmodel.v1alpha1.Channel",
            "trogonatlas.eventmodel.v1alpha1.Team",
            "trogonatlas.eventmodel.v1alpha1.Decision",
            "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
        ] {
            assert!(
                !index.names.contains(name),
                "old moved descriptor symbol {name} must be absent"
            );
        }
        assert!(
            !index
                .packages
                .contains("trogonatlas.api.eventmodel.v1alpha1"),
            "old api.eventmodel package must be absent"
        );
    }

    #[test]
    fn independent_records_have_one_domain_owner() {
        let index = index();
        for (area, name) in [
            ("analysis", "InferredFieldMapping"),
            ("attestation", "AttestedModelBundle"),
            ("attestation", "SkippedEntity"),
            ("catalog", "Artifact"),
            ("catalog", "CatalogCheckedScope"),
            ("eventmodel", "FailureModeAnnotation"),
            ("graph", "Reference"),
            ("source", "ReconciliationRun"),
            ("source", "SourceCommitMarker"),
            ("source", "SourceRunPlan"),
            ("validation", "ValidationIssue"),
            ("validation", "ValidationRuleCatalog"),
        ] {
            let owners: Vec<_> = index
                .files
                .iter()
                .filter(|file| {
                    file.message_type
                        .iter()
                        .any(|message| message.name() == name)
                })
                .map(FileDescriptorProto::package)
                .collect();
            assert_eq!(owners, [format!("trogonatlas.{area}.v1alpha1")], "{name}");
        }
    }

    #[test]
    fn any_payloads_and_identity_selectors_exist_once() {
        let index = index();
        for name in [
            "google.protobuf.Struct",
            "google.protobuf.Value",
            "google.protobuf.ListValue",
            "trogonatlas.schema.v1alpha1.DerivedFieldAnnotation",
            "trogonatlas.schema.v1alpha1.PersonalDataAnnotation",
            "trogonatlas.schema.v1alpha1.DomainTagAnnotation",
            "trogonatlas.architecture.v1alpha1.AgentAnnotation",
            "trogonatlas.eventmodel.v1alpha1.OrphanAnnotation",
            "trogonatlas.eventmodel.v1alpha1.MixedSurfaceAnnotation",
            "trogonatlas.eventmodel.v1alpha1.SharedConsumersAnnotation",
            "trogonatlas.eventmodel.v1alpha1.Uuidv5IdentityAnnotation",
            "trogonatlas.eventmodel.v1alpha1.PinnedRefAnnotation",
            "trogonatlas.eventmodel.v1alpha1.InvariantAnnotation",
            "trogonatlas.decision.v1alpha1.DocumentCollectionAnnotation",
            "trogonatlas.identity.v1alpha1.LocalValueId",
            "trogonatlas.identity.v1alpha1.SubjectAssociation",
            "trogonatlas.identity.v1alpha1.MediaType",
        ] {
            let count = index
                .files
                .iter()
                .flat_map(|file| {
                    file.message_type
                        .iter()
                        .map(move |message| (file.package.as_deref().unwrap_or(""), message))
                })
                .filter(|(package, message)| {
                    format!("{package}.{}", message.name.as_deref().unwrap_or("")) == name
                })
                .count();
            assert_eq!(count, 1, "{name} must exist exactly once");
        }
    }

    #[test]
    fn entity_union_keeps_baseline_tags_including_system_meta() {
        let index = index();
        let entity = index
            .messages
            .get("trogonatlas.model.v1alpha1.Entity")
            .expect("model Entity");
        let tags: BTreeMap<i32, String> = entity
            .field
            .iter()
            .map(|field| {
                (
                    field.number.expect("field number"),
                    field.name.clone().expect("field name"),
                )
            })
            .collect();
        let expected = [
            (1, "event"),
            (2, "command"),
            (3, "read_model"),
            (4, "processor"),
            (5, "ui"),
            (6, "persona"),
            (7, "swimlane"),
            (8, "command_slice"),
            (9, "read_model_slice"),
            (10, "automation_slice"),
            (11, "storyboard"),
            (12, "event_model"),
            (13, "component"),
            (14, "external_system"),
            (15, "tracker"),
            (16, "bounded_context"),
            (17, "domain"),
            (18, "subdomain"),
            (19, "schema"),
            (20, "project"),
            (21, "screen"),
            (22, "term"),
            (23, "ambiguity"),
            (24, "ui_slice"),
            (25, "service_level_indicator"),
            (26, "service_level_objective"),
            (27, "alert_policy"),
            (28, "alert_notification_target"),
            (29, "system"),
            (30, "type_library"),
            (31, "channel"),
            (32, "data_store"),
            (33, "specification"),
            (34, "data_product"),
            (35, "team"),
            (36, "person"),
            (37, "decision"),
            (38, "document"),
            (39, "design_graph"),
            (40, "system_group"),
            (41, "enumeration"),
        ];
        assert_eq!(tags.len(), expected.len(), "Entity field count drifted");
        for (number, name) in expected {
            assert_eq!(
                tags.get(&number).map(String::as_str),
                Some(name),
                "Entity tag {number} drifted"
            );
        }
    }

    #[test]
    fn atlas_service_replaces_event_model_service_and_keeps_rpc_shapes() {
        let index = index();
        assert!(index
            .names
            .contains("trogonatlas.api.v1alpha1.AtlasService"));
        assert!(!index
            .names
            .contains("trogonatlas.api.v1alpha1.EventModelService"));
        assert!(index
            .names
            .contains("trogonatlas.api.adr.v1alpha1.DecisionLogService"));

        let stream = index
            .methods
            .get("trogonatlas.api.v1alpha1.AtlasService.StreamChanges")
            .expect("StreamChanges");
        assert_eq!(stream.server_streaming, Some(true));
        assert_ne!(stream.client_streaming, Some(true));
        assert_eq!(
            stream.output_type.as_deref(),
            Some(".trogonatlas.catalog.v1alpha1.ChangeEvent")
        );

        let validate = index
            .methods
            .get("trogonatlas.api.v1alpha1.AtlasService.ValidateEventModel")
            .expect("ValidateEventModel remains an Event Modeling operation");
        assert_eq!(
            validate.input_type.as_deref(),
            Some(".trogonatlas.api.v1alpha1.ValidateEventModelRequest")
        );

        for method in [
            "ListDecisionLogs",
            "ListDecisionRecords",
            "GetDecisionRecord",
            "ListDecisionRevisions",
        ] {
            assert!(
                index.methods.contains_key(&format!(
                    "trogonatlas.api.adr.v1alpha1.DecisionLogService.{method}"
                )),
                "DecisionLogService.{method} must remain"
            );
        }

        let atlas_methods = index
            .methods
            .keys()
            .filter(|name| name.starts_with("trogonatlas.api.v1alpha1.AtlasService."))
            .count();
        assert_eq!(atlas_methods, 121, "AtlasService method count drifted");
    }

    #[test]
    fn crate_identity_and_generated_service_modules_match_the_new_contract() {
        assert_eq!(SCHEMA_VERSION, "trogonatlas.api.v1alpha1");
        assert_eq!(CONTRACT_REVISION, 36);
        assert_eq!(MIN_SERVER_CONTRACT_REVISION, 35);
        assert_eq!(MIN_CLIENT_CONTRACT_REVISION, 35);
        let _: Option<atlas_service_client::AtlasServiceClient<()>> = None;
        let _: Option<decision_log::decision_log_service_client::DecisionLogServiceClient<()>> =
            None;
        fn assert_atlas_server_module() {
            let _ = std::any::type_name::<atlas_service_server::AtlasServiceServer<()>>();
        }
        fn assert_decision_log_server_module() {
            let _ = std::any::type_name::<
                decision_log::decision_log_service_server::DecisionLogServiceServer<()>,
            >();
        }
        let _ = (
            assert_atlas_server_module,
            assert_decision_log_server_module,
        );
    }
}
