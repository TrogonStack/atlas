use serde::Deserialize;
use trogon_atlas_proto as pb;

fn default_page_size() -> u32 {
    100
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntitySpecDe {
    kind: String,
    namespace: String,
    slug: String,
    version: u64,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntitySpec {
    #[schemars(
        description = "Entity kind in snake_case, e.g. event, read_model, event_model or specification. Call list_entity_kinds for every kind."
    )]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "Schema version number (>0), e.g. 1")]
    pub version: u64,
}

impl<'de> Deserialize<'de> for EntitySpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = EntitySpecDe::deserialize(deserializer)?;
        if raw.version == 0 {
            return Err(serde::de::Error::custom("version must be > 0"));
        }
        Ok(Self {
            kind: raw.kind,
            namespace: raw.namespace,
            slug: raw.slug,
            version: raw.version,
        })
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EmptyParams {}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExploreVocabulariesParams {
    /// Optional sample ID from the catalog returned by an empty request. Description overrides its text.
    #[serde(default)]
    pub sample: String,
    /// Hide unmatched terms even when browsing a vocabulary or concept.
    #[serde(default)]
    pub matches_only: bool,
    /// Keep vocabularies and terms in catalog order.
    #[serde(default)]
    pub catalog_order: bool,
    /// Domain description, exact compact term ID, or full term IRI (up to 16 KiB). Omit to browse.
    #[serde(default)]
    pub description: String,
    /// Vocabulary prefix to inspect, such as skos. Includes every curated term for that prefix.
    #[serde(default)]
    pub vocabulary: String,
    /// Browse a concept across vocabularies. An empty request lists the available concept names.
    #[serde(default)]
    pub concept: String,
    /// Compact term IDs to export as Turtle and a JSON basket, such as schema:Person.
    #[serde(default)]
    #[schemars(length(max = 256))]
    pub selected_terms: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListEntitiesParams {
    #[schemars(description = "Restrict by entity kind (optional)")]
    pub kind: Option<String>,
    pub namespace: Option<String>,
    #[schemars(
        description = "Return only the highest stored version per identity. This does not imply review or publication. Defaults to false."
    )]
    #[serde(default)]
    pub latest_versions_only: bool,
    #[schemars(description = "Page size (1-500). Defaults to 100.", range(max = 500))]
    #[serde(default = "default_page_size")]
    pub page_size: u32,
    pub page_token: Option<String>,
    #[schemars(
        description = "Include only entities whose LifecycleAnnotation status (lowercased, trimmed) is in this list. Use the empty string \"\" to match entities with no annotation. Omit to skip lifecycle filtering."
    )]
    #[serde(default)]
    pub lifecycle_status_in: Option<Vec<String>>,
    #[schemars(
        description = "Exclude entities whose LifecycleAnnotation status (lowercased, trimmed) is in this list. Use \"\" to exclude entities with no annotation. Composes with lifecycle_status_in as AND."
    )]
    #[serde(default)]
    pub lifecycle_status_not_in: Option<Vec<String>>,
    #[schemars(description = "Further entity kinds to include, besides kind.")]
    #[serde(default)]
    pub kinds: Vec<String>,
    #[schemars(description = "Further namespaces to include, besides namespace.")]
    #[serde(default)]
    pub namespaces: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchGetParams {
    #[schemars(description = "Entity refs to fetch. Maximum 100 refs per request.")]
    pub refs: Vec<EntitySpec>,
    #[schemars(
        description = "Return one entry per ref in request order, with found[i] false and an empty entity where nothing is stored. Defaults to false, which omits missing entities."
    )]
    #[serde(default)]
    pub dense: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntitySchemaParams {
    #[schemars(
        description = "Entity kind in snake_case, e.g. event, read_model or event_model. Call list_entity_kinds for every kind."
    )]
    pub kind: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListVersionsParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "Results per page. Omit for the server's default.")]
    #[serde(default)]
    pub page_size: Option<u32>,
    #[schemars(description = "next_page_token from the previous page.")]
    #[serde(default)]
    pub page_token: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetLatestVersionParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SupersessionDirection {
    Ancestors,
    Descendants,
    Both,
}

impl From<SupersessionDirection> for pb::get_supersession_chain_request::Direction {
    fn from(direction: SupersessionDirection) -> Self {
        match direction {
            SupersessionDirection::Ancestors => Self::Ancestors,
            SupersessionDirection::Descendants => Self::Descendants,
            SupersessionDirection::Both => Self::Both,
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SupersessionChainParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[serde(default)]
    pub include_descendants: bool,
    #[schemars(
        description = "Which side of the chain to walk: ancestors (default), descendants or both. Leave include_descendants unset when you use it."
    )]
    #[serde(default)]
    pub direction: Option<SupersessionDirection>,
    #[schemars(description = "Results per page. Omit for the server's default.")]
    #[serde(default)]
    pub page_size: Option<u32>,
    #[schemars(description = "next_page_token from the previous page.")]
    #[serde(default)]
    pub page_token: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferencesParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[schemars(description = "Restrict referrers/referents to these kinds (optional list)")]
    pub filter_kinds: Option<Vec<String>>,
    #[schemars(
        description = "Page size (1-500). Omit to use the server default.",
        range(min = 1, max = 500)
    )]
    pub page_size: Option<i32>,
    pub page_token: Option<String>,
    #[schemars(description = "Return the response as proto3 JSON.")]
    #[serde(default)]
    pub json: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImpactParamsDe {
    kind: String,
    namespace: String,
    slug: String,
    version: u64,
    #[serde(default)]
    max_depth: u32,
    #[serde(default)]
    filter_kinds: Option<Vec<String>>,
    #[serde(default)]
    include_containers: bool,
    #[serde(default)]
    page_size: Option<u32>,
    #[serde(default)]
    page_token: Option<String>,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImpactParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    /// Schema version (>0). Version 0 is never a valid entity id.
    pub version: u64,
    #[schemars(
        description = "Max BFS depth from root. 0 = server default (16). Values above 16 are capped at 16."
    )]
    #[serde(default)]
    pub max_depth: u32,
    pub filter_kinds: Option<Vec<String>>,
    #[schemars(
        description = "Also walk down through every member of event models and components reached. Default false, so unrelated sibling members are not reported."
    )]
    #[serde(default)]
    pub include_containers: bool,
    #[schemars(description = "Results per page. Omit for the server's default.")]
    #[serde(default)]
    pub page_size: Option<u32>,
    #[schemars(description = "next_page_token from the previous page.")]
    #[serde(default)]
    pub page_token: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClassifyImpactParams {
    #[schemars(description = "The exact version dependents pin today.")]
    pub current: EntitySpec,
    #[schemars(description = "The exact version of the same kind that would replace it.")]
    pub candidate: EntitySpec,
    #[schemars(
        description = "Max referrer hops from current. 0 = server default (16). Values above 16 are capped at 16."
    )]
    #[serde(default)]
    pub max_depth: u32,
}

impl<'de> Deserialize<'de> for ImpactParams {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = ImpactParamsDe::deserialize(deserializer)?;
        if raw.version == 0 {
            return Err(serde::de::Error::custom("version must be > 0"));
        }
        Ok(Self {
            kind: raw.kind,
            namespace: raw.namespace,
            slug: raw.slug,
            version: raw.version,
            max_depth: raw.max_depth,
            filter_kinds: raw.filter_kinds,
            include_containers: raw.include_containers,
            page_size: raw.page_size,
            page_token: raw.page_token,
        })
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionParams {
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[serde(default)]
    pub include_cross_model: bool,
    #[schemars(description = "Return the response as proto3 JSON.")]
    #[serde(default)]
    pub json: bool,
}

/// Its own type rather than [`ProjectionParams`] so the storyboard tool does
/// not advertise an as-of field its RPC has no way to honour.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventModelProjectionParams {
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[serde(default)]
    pub include_cross_model: bool,
    #[schemars(
        description = "Changeset id from list_changesets. Returns the model as it was right after that baseline changeset landed. Not allowed with a branch."
    )]
    #[serde(default)]
    pub as_of_changeset: Option<String>,
    #[schemars(
        description = "RFC 3339 instant. Returns the baseline model as of the newest changeset recorded at or before it, at millisecond precision; the response names that changeset. Not allowed with as_of_changeset or a branch, or later than the server clock."
    )]
    #[serde(default)]
    pub as_of_time: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SliceProjectionParams {
    #[schemars(
        description = "Slice kind: command_slice, read_model_slice, automation_slice, ui_slice"
    )]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExtractSubgraphParams {
    /// Root entity that scopes the subgraph extraction. The closure of
    /// references from this root becomes the new (unpersisted) `EventModel`.
    /// The underlying RPC accepts a single `AnalysisScope`, so this tool
    /// takes a single root rather than a list.
    pub root: EntitySpec,
    #[schemars(
        description = "Id for the new EventModel. Omit to let the server derive one from the root."
    )]
    #[serde(default)]
    pub new_event_model: Option<PinnedId>,
    #[schemars(
        description = "Also pull in the entities other namespaces own that the closure references, with their own ids. Defaults to false, which leaves those references pointing outside the new model."
    )]
    #[serde(default)]
    pub include_cross_model: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffEntitiesParams {
    pub a: EntitySpec,
    pub b: EntitySpec,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchParams {
    #[schemars(description = "Full-text search query. Maximum 2048 bytes.")]
    pub q: String,
    pub kinds: Option<Vec<String>>,
    #[schemars(
        description = "Restrict search to these exact namespaces. Omit or pass an empty list for every namespace visible to the caller."
    )]
    pub namespaces: Option<Vec<String>>,
    #[schemars(description = "Page size (1-500). Defaults to 100.", range(max = 500))]
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListChangesParams {
    pub since_token: Option<String>,
    #[schemars(description = "Page size (1-500). Defaults to 100.", range(max = 500))]
    #[serde(default = "default_page_size")]
    pub page_size: u32,
    #[schemars(
        description = "Only changes within these slices, storyboards or event models. Omit for every change."
    )]
    #[serde(default)]
    pub scopes: Vec<EntitySpec>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListChangesetsParams {
    #[schemars(description = "Id of the oldest changeset already seen. Omit for the newest page.")]
    pub page_token: Option<String>,
    #[schemars(description = "Restrict to changesets recorded on this branch. Omit for all.")]
    pub branch: Option<String>,
    #[schemars(
        description = "Restrict to changesets with at least one op in this namespace. Omit for all."
    )]
    pub namespace: Option<String>,
    #[schemars(description = "Page size (1-500). Defaults to 100.", range(max = 500))]
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetChangesetParams {
    #[schemars(description = "Changeset id, as returned by list_changesets or a change event.")]
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetEntityHistoryParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[schemars(
        description = "Changeset id of the oldest revision already seen. Omit for the newest page."
    )]
    pub page_token: Option<String>,
    #[schemars(description = "Page size (1-500). Defaults to 100.", range(max = 500))]
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetReferenceHistoryParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[schemars(
        description = "Referrers in this namespace. Set this or the project_* fields, not both."
    )]
    pub scope_namespace: Option<String>,
    #[schemars(description = "Project id namespace. Requires project_slug and project_version.")]
    pub project_namespace: Option<String>,
    pub project_slug: Option<String>,
    pub project_version: Option<u64>,
    #[schemars(
        description = "Cursor from the previous page's next_page_token. Omit for the newest page."
    )]
    pub page_token: Option<String>,
    #[schemars(description = "Page size (1-500). Defaults to 100.", range(max = 500))]
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevertChangesetParams {
    #[schemars(description = "Changeset id to undo, as returned by list_changesets.")]
    pub id: String,
    #[schemars(description = "Report the inverse ops without writing them.")]
    #[serde(default)]
    pub dry_run: bool,
    #[schemars(
        description = "Idempotency key: replaying the same operation_id with the same arguments returns the original outcome instead of reverting twice. Look its status up with get_operation. Must not be set together with dry_run."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValidateEventModelParams {
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    /// When true, return the response as proto3-rendered JSON inside a
    /// `{ "json": "..." }` envelope instead of the default
    /// `{ "binpb_base64": "..." }`. Lets clients skip a varint decoder.
    #[serde(default)]
    pub json: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JsonOpts {
    /// When true, return the response as proto3-rendered JSON inside a
    /// `{ "json": "..." }` envelope instead of the default
    /// `{ "binpb_base64": "..." }`.
    #[serde(default)]
    pub json: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ValidateProjectParamsDe {
    #[serde(default)]
    project_namespace: Option<String>,
    #[serde(default)]
    project_slug: Option<String>,
    #[serde(default)]
    project_version: Option<u64>,
    #[serde(default)]
    domain_namespace: Option<String>,
    #[serde(default)]
    domain_slug: Option<String>,
    #[serde(default)]
    domain_version: Option<u64>,
    #[serde(default)]
    namespace: Option<String>,
    #[serde(default)]
    json: Option<bool>,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValidateProjectParams {
    #[serde(default)]
    pub project_namespace: Option<String>,
    #[serde(default)]
    pub project_slug: Option<String>,
    /// Required (>0) when project_namespace+project_slug are set. Omitted must not become 0.
    pub project_version: Option<u64>,
    #[serde(default)]
    pub domain_namespace: Option<String>,
    #[serde(default)]
    pub domain_slug: Option<String>,
    /// Required (>0) when domain_namespace+domain_slug are set. Omitted must not become 0.
    pub domain_version: Option<u64>,
    /// Validate every EventModel in this namespace. Exclusive with the project and domain scopes.
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default)]
    pub json: Option<bool>,
}

impl<'de> Deserialize<'de> for ValidateProjectParams {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = ValidateProjectParamsDe::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<ValidateProjectParamsDe> for ValidateProjectParams {
    type Error = &'static str;

    fn try_from(raw: ValidateProjectParamsDe) -> Result<Self, Self::Error> {
        let has_project = raw.project_namespace.is_some() || raw.project_slug.is_some();
        let has_domain = raw.domain_namespace.is_some() || raw.domain_slug.is_some();
        let has_namespace = raw.namespace.is_some();
        if [has_project, has_domain, has_namespace]
            .into_iter()
            .filter(|set| *set)
            .count()
            > 1
        {
            return Err(
                "scope is exclusive: set project_namespace+project_slug, domain_namespace+domain_slug OR namespace, not several",
            );
        }
        if has_project {
            match raw.project_version {
                Some(v) if v > 0 => {}
                _ => {
                    return Err(
                        "project_version is required and must be > 0 when project scope is set",
                    );
                }
            }
        } else if let Some(0) = raw.project_version {
            return Err("project_version must be > 0");
        }
        if has_domain {
            match raw.domain_version {
                Some(v) if v > 0 => {}
                _ => {
                    return Err(
                        "domain_version is required and must be > 0 when domain scope is set",
                    );
                }
            }
        } else if let Some(0) = raw.domain_version {
            return Err("domain_version must be > 0");
        }
        Ok(Self {
            project_namespace: raw.project_namespace,
            project_slug: raw.project_slug,
            project_version: raw.project_version,
            domain_namespace: raw.domain_namespace,
            domain_slug: raw.domain_slug,
            domain_version: raw.domain_version,
            namespace: raw.namespace,
            json: raw.json,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetectLatentTypeCouplingsParamsDe {
    #[serde(default)]
    project_namespace: Option<String>,
    #[serde(default)]
    project_slug: Option<String>,
    #[serde(default)]
    project_version: Option<u64>,
    #[serde(default)]
    domain_namespace: Option<String>,
    #[serde(default)]
    domain_slug: Option<String>,
    #[serde(default)]
    domain_version: Option<u64>,
    #[serde(default)]
    namespace: Option<String>,
    #[serde(default)]
    min_partial_similarity: Option<f32>,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DetectLatentTypeCouplingsParams {
    #[serde(default)]
    pub project_namespace: Option<String>,
    #[serde(default)]
    pub project_slug: Option<String>,
    /// Required (>0) when project_namespace+project_slug are set. Omitted must not become 0.
    pub project_version: Option<u64>,
    #[serde(default)]
    pub domain_namespace: Option<String>,
    #[serde(default)]
    pub domain_slug: Option<String>,
    /// Required (>0) when domain_namespace+domain_slug are set. Omitted must not become 0.
    pub domain_version: Option<u64>,
    /// Scan every field-bearing entity in this namespace. Exclusive with the project and domain scopes.
    #[serde(default)]
    pub namespace: Option<String>,
    /// Minimum Jaccard score for partial enum-set matches. Omit or 0 to use the server default (0.8).
    #[serde(default)]
    pub min_partial_similarity: Option<f32>,
}

impl<'de> Deserialize<'de> for DetectLatentTypeCouplingsParams {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = DetectLatentTypeCouplingsParamsDe::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<DetectLatentTypeCouplingsParamsDe> for DetectLatentTypeCouplingsParams {
    type Error = &'static str;

    fn try_from(raw: DetectLatentTypeCouplingsParamsDe) -> Result<Self, Self::Error> {
        let has_project = raw.project_namespace.is_some() || raw.project_slug.is_some();
        let has_domain = raw.domain_namespace.is_some() || raw.domain_slug.is_some();
        let has_namespace = raw.namespace.is_some();
        if [has_project, has_domain, has_namespace]
            .into_iter()
            .filter(|set| *set)
            .count()
            > 1
        {
            return Err(
                "scope is exclusive: set project_namespace+project_slug, domain_namespace+domain_slug OR namespace, not several",
            );
        }
        if has_project {
            match raw.project_version {
                Some(v) if v > 0 => {}
                _ => {
                    return Err(
                        "project_version is required and must be > 0 when project scope is set",
                    );
                }
            }
        } else if let Some(0) = raw.project_version {
            return Err("project_version must be > 0");
        }
        if has_domain {
            match raw.domain_version {
                Some(v) if v > 0 => {}
                _ => {
                    return Err(
                        "domain_version is required and must be > 0 when domain scope is set",
                    );
                }
            }
        } else if let Some(0) = raw.domain_version {
            return Err("domain_version must be > 0");
        }
        if let Some(score) = raw.min_partial_similarity {
            if score != 0.0 && !(score.is_finite() && score > 0.0 && score <= 1.0) {
                return Err("min_partial_similarity must be 0 or a value in (0, 1]");
            }
        }
        Ok(Self {
            project_namespace: raw.project_namespace,
            project_slug: raw.project_slug,
            project_version: raw.project_version,
            domain_namespace: raw.domain_namespace,
            domain_slug: raw.domain_slug,
            domain_version: raw.domain_version,
            namespace: raw.namespace,
            min_partial_similarity: raw.min_partial_similarity,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteByQueryParamsDe {
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    namespace: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_deletes: Option<u32>,
    #[serde(default)]
    json: Option<bool>,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteByQueryParams {
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[schemars(
        description = "Required safety cap: refuse to delete more than this many entities. Must be > 0 (server rejects uncapped deletes)."
    )]
    pub max_deletes: u32,
    #[serde(default)]
    pub json: Option<bool>,
}

impl<'de> Deserialize<'de> for DeleteByQueryParams {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = DeleteByQueryParamsDe::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<DeleteByQueryParamsDe> for DeleteByQueryParams {
    type Error = &'static str;

    fn try_from(raw: DeleteByQueryParamsDe) -> Result<Self, Self::Error> {
        let max_deletes = match raw.max_deletes {
            Some(v) if v > 0 => v,
            Some(0) => {
                return Err("max_deletes must be > 0 (server refuses uncapped deletes)");
            }
            None | Some(_) => {
                return Err(
                    "max_deletes is required and must be > 0 (server refuses uncapped deletes)",
                );
            }
        };
        Ok(Self {
            project: raw.project,
            namespace: raw.namespace,
            kind: raw.kind,
            slug: raw.slug,
            mode: raw.mode,
            max_deletes,
            json: raw.json,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListEntitiesByDomainParamsDe {
    namespace: String,
    slug: String,
    #[serde(default)]
    version: Option<u64>,
    #[serde(default)]
    kinds: Option<Vec<String>>,
    #[serde(default)]
    page_size: Option<u32>,
    #[serde(default)]
    page_token: Option<String>,
    #[serde(default)]
    latest_versions_only: Option<bool>,
    #[serde(default)]
    json: Option<bool>,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListEntitiesByDomainParams {
    pub namespace: String,
    pub slug: String,
    /// Required schema version (>0). Omitted must not become 0.
    pub version: u64,
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    #[schemars(
        description = "Page size (1-500, 0 = backend default).",
        range(max = 500)
    )]
    #[serde(default)]
    pub page_size: Option<u32>,
    #[serde(default)]
    pub page_token: Option<String>,
    #[serde(default)]
    pub latest_versions_only: Option<bool>,
    #[serde(default)]
    pub json: Option<bool>,
}

impl<'de> Deserialize<'de> for ListEntitiesByDomainParams {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = ListEntitiesByDomainParamsDe::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<ListEntitiesByDomainParamsDe> for ListEntitiesByDomainParams {
    type Error = &'static str;

    fn try_from(raw: ListEntitiesByDomainParamsDe) -> Result<Self, Self::Error> {
        let version = match raw.version {
            Some(v) if v > 0 => v,
            Some(0) => return Err("version must be > 0"),
            None | Some(_) => return Err("version is required and must be > 0"),
        };
        Ok(Self {
            namespace: raw.namespace,
            slug: raw.slug,
            version,
            kinds: raw.kinds,
            page_size: raw.page_size,
            page_token: raw.page_token,
            latest_versions_only: raw.latest_versions_only,
            json: raw.json,
        })
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisScopeParams {
    #[schemars(
        description = "Scope kind: command_slice, read_model_slice, automation_slice, ui_slice, storyboard, event_model"
    )]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PutEntityParams {
    #[schemars(description = "Base64-encoded prost binpb of a fully-constructed Entity message")]
    pub entity_b64: String,
    #[serde(default)]
    pub create_only: bool,
    #[serde(default)]
    pub if_match: String,
    #[serde(default)]
    pub validate_only: bool,
    #[serde(default)]
    #[schemars(
        description = "Overwrite even when the stored entity is semantically identical; by default such writes are skipped (response no_op=true)"
    )]
    pub force: bool,
    #[schemars(
        description = "Idempotency key: replaying the same operation_id with the same arguments returns the original outcome instead of writing twice. Look its status up with get_operation. Must not be set together with validate_only."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct JsonPayload(serde_json::Value);

impl schemars::JsonSchema for JsonPayload {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "JsonPayload".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": ["object", "string"] })
    }

    fn inline_schema() -> bool {
        true
    }
}

impl JsonPayload {
    pub fn to_json_text(&self) -> String {
        match &self.0 {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PutEntityJsonParams {
    #[schemars(
        description = "proto3 JSON of an Entity message as a JSON object (a JSON-encoded string is also accepted), e.g. {\"event\": {\"id\": {\"namespace\": \"shop\", \"slug\": \"order-placed\", \"version\": 1}, \"title\": \"Order placed\"}}"
    )]
    pub entity_json: JsonPayload,
    #[serde(default)]
    pub create_only: bool,
    #[serde(default)]
    pub if_match: String,
    #[serde(default)]
    pub validate_only: bool,
    #[serde(default)]
    #[schemars(
        description = "Overwrite even when the stored entity is semantically identical; by default such writes are skipped (response no_op=true)"
    )]
    pub force: bool,
    #[schemars(
        description = "Idempotency key: replaying the same operation_id with the same arguments returns the original outcome instead of writing twice. Look its status up with get_operation. Must not be set together with validate_only."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchMutateJsonParams {
    #[schemars(
        description = "proto3 JSON of a BatchMutateRequest message as a JSON object (a JSON-encoded string is also accepted)"
    )]
    pub request_json: JsonPayload,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteEntityParams {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
    #[serde(default)]
    pub if_match: String,
    #[schemars(description = "Mode: fail_if_referenced (default), force, dry_run")]
    pub mode: Option<String>,
    #[schemars(
        description = "Idempotency key: replaying the same operation_id with the same arguments returns the original outcome instead of deleting twice. Look its status up with get_operation. Must not be set together with mode=dry_run."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchMutateOpJson {
    #[schemars(description = "Either 'put' or 'delete'")]
    pub op: String,
    pub entity_b64: Option<String>,
    pub kind: Option<String>,
    pub namespace: Option<String>,
    pub slug: Option<String>,
    pub version: Option<u64>,
    #[serde(default)]
    pub create_only: bool,
    #[serde(default)]
    pub if_match: String,
    #[serde(default)]
    pub force: bool,
    pub mode: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchMutateParams {
    #[schemars(
        description = "Mutation operations to execute atomically. Maximum 50 ops per request."
    )]
    pub ops: Vec<BatchMutateOpJson>,
    #[serde(default)]
    pub validate_only: bool,
    #[schemars(
        description = "Idempotency key for the whole batch: replaying the same operation_id with the same ops returns the original outcome instead of applying twice. Look its status up with get_operation. Must not be set together with validate_only, and never set per-op."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RetargetReferencesParamsDe {
    from_kind: String,
    from_namespace: String,
    from_slug: String,
    from_version: u64,
    #[serde(default)]
    to_namespace: Option<String>,
    #[serde(default)]
    to_slug: Option<String>,
    to_version: u64,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    filter_kinds: Option<Vec<String>>,
}

#[derive(Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RetargetReferencesParams {
    /// Kind of the entity being replaced (e.g. "event", "command").
    pub from_kind: String,
    pub from_namespace: String,
    pub from_slug: String,
    /// Schema version of the entity being replaced (>0).
    pub from_version: u64,
    /// Namespace of the replacement. Defaults to from_namespace when omitted.
    #[serde(default)]
    pub to_namespace: Option<String>,
    /// Slug of the replacement. Defaults to from_slug when omitted.
    #[serde(default)]
    pub to_slug: Option<String>,
    /// Schema version of the replacement (>0).
    pub to_version: u64,
    /// When true, return what would change without writing.
    #[serde(default)]
    pub dry_run: bool,
    /// Restrict which referrer kinds are rewritten. Empty = all.
    #[serde(default)]
    pub filter_kinds: Option<Vec<String>>,
}

impl<'de> Deserialize<'de> for RetargetReferencesParams {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RetargetReferencesParamsDe::deserialize(deserializer)?;
        if raw.from_version == 0 {
            return Err(serde::de::Error::custom("from_version must be > 0"));
        }
        if raw.to_version == 0 {
            return Err(serde::de::Error::custom("to_version must be > 0"));
        }
        Ok(Self {
            from_kind: raw.from_kind,
            from_namespace: raw.from_namespace,
            from_slug: raw.from_slug,
            from_version: raw.from_version,
            to_namespace: raw.to_namespace,
            to_slug: raw.to_slug,
            to_version: raw.to_version,
            dry_run: raw.dry_run,
            filter_kinds: raw.filter_kinds,
        })
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyManifestsParams {
    #[schemars(
        description = "One or more YAML manifest documents (separated by `---`), each with apiVersion/kind/metadata/spec, as accepted by trogon-atlas apply. Use the apiVersion from the get_entity_schema skeleton for each kind."
    )]
    pub manifests_yaml: String,
    #[schemars(description = "Run server-side validation for every change without persisting.")]
    #[serde(default)]
    pub dry_run: bool,
    #[schemars(
        description = "Idempotency key for the batch this call sends: replaying the same operation_id with the same manifests returns the original outcome instead of applying twice. Look its status up with get_operation. Must not be set together with dry_run."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PruneManifestsParams {
    #[schemars(
        description = "One or more YAML manifest documents (separated by `---`), each with apiVersion/kind/metadata/spec, as accepted by trogon-atlas apply. Use the apiVersion from the get_entity_schema skeleton for each kind. These documents are applied first, then every live entity they no longer declare in their namespaces is deleted in the same atomic batch."
    )]
    pub manifests_yaml: String,
    #[schemars(
        description = "Run server-side validation for the apply and prune batch without persisting."
    )]
    #[serde(default)]
    pub dry_run: bool,
    #[schemars(
        description = "Idempotency key for the batch this call sends: replaying the same operation_id with the same manifests returns the original outcome instead of applying twice. Look its status up with get_operation. Must not be set together with dry_run."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffManifestsParams {
    #[schemars(
        description = "One or more YAML manifest documents (separated by `---`) to diff against live state. Use the apiVersion from the get_entity_schema skeleton for each kind."
    )]
    pub manifests_yaml: String,
    #[schemars(
        description = "Also show the deletes prune_manifests would make: live entities in the covered namespaces these manifests no longer declare."
    )]
    #[serde(default)]
    pub prune: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportNamespaceParams {
    #[schemars(
        description = "Namespace to export every entity from, rendered back as manifest YAML."
    )]
    pub namespace: String,
    #[schemars(
        description = "kinds: one file per entity kind (default). slices: one self-contained file per slice, plus unsliced.yaml for what no slice reaches; an entity several slices use is repeated in each."
    )]
    #[serde(default)]
    pub layout: ExportLayout,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportEventModelManifestsParams {
    pub namespace: String,
    pub slug: String,
    #[schemars(
        description = "EventModel version (>0). Call list_entities for the stored versions."
    )]
    pub version: u64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaitForChangesParams {
    #[schemars(
        description = "next_token from an earlier wait_for_changes or list_changes call. Omit to wait for changes from now on."
    )]
    #[serde(default)]
    pub since_token: Option<String>,
    #[schemars(description = "Only changes in this namespace.")]
    #[serde(default)]
    pub namespace: Option<String>,
    #[schemars(description = "Only changes to this entity kind, in snake_case.")]
    #[serde(default)]
    pub kind: Option<String>,
    #[schemars(
        description = "How long to wait for the first change (1-50 seconds). Defaults to 25.",
        range(min = 1, max = 50)
    )]
    #[serde(default = "default_wait_seconds")]
    pub wait_seconds: u32,
}

fn default_wait_seconds() -> u32 {
    25
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArtifactContentParams {
    pub namespace: String,
    pub artifact_id: String,
    #[schemars(description = "Byte to start at: next_offset from the previous call.")]
    #[serde(default)]
    pub offset: Option<usize>,
    #[schemars(
        description = "Most bytes to return (1-4194304). Defaults to 262144.",
        range(min = 1, max = 4_194_304)
    )]
    #[serde(default)]
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListTypeLibraryMessagesParams {
    #[schemars(description = "Namespace whose live type libraries are listed.")]
    pub namespace: String,
    #[schemars(description = "Also return the encoded FileDescriptorSet. Defaults to false.")]
    #[serde(default)]
    pub include_descriptor_set: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportLayout {
    #[default]
    Kinds,
    Slices,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityLookupParams {
    #[schemars(description = "Entity kind in snake_case, e.g. event or command_slice.")]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "Version number (>0). Omit for the latest.")]
    #[serde(default)]
    pub version: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamespaceTreeParams {
    #[schemars(description = "Namespace id, as list_namespaces reports it. Omit for all.")]
    #[serde(default)]
    pub namespace: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormatManifestsParams {
    #[schemars(description = "One or more manifest documents separated by `---`.")]
    pub manifests_yaml: String,
    #[schemars(description = "Format even though comments are lost. Defaults to false.")]
    #[serde(default)]
    pub drop_comments: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderDecisionRecordsParams {
    #[schemars(
        description = "The layout file kept in the repository: version, log, namespace, directory, and optional revision_url, states, tag_fields and complete."
    )]
    pub layout_yaml: String,
    #[schemars(description = "Only these records. Omit for the whole log.")]
    #[serde(default)]
    pub record_ids: Vec<String>,
    #[schemars(
        description = "Set to false to receive sizes and digests without the text. Defaults to true."
    )]
    #[serde(default = "default_true")]
    pub include_content: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionApprovalParams {
    #[schemars(description = "The branch whose records a merged pull request would approve.")]
    pub branch: String,
    #[schemars(description = "The layout file kept in the repository.")]
    pub layout_yaml: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinnedId {
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "Version number (>0), e.g. 1")]
    pub version: u64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompareEventModelParams {
    #[schemars(description = "The branch to compare with baseline.")]
    pub branch: String,
    #[schemars(description = "The Domain the model belongs to.")]
    pub domain: PinnedId,
    pub event_model: PinnedId,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeAssessmentParams {
    #[schemars(description = "The model branch to assess.")]
    pub branch: String,
    #[schemars(
        description = "Full lowercase commit id the code change starts from, printed in the report."
    )]
    pub git_base: String,
    #[schemars(description = "Full lowercase commit id of the reviewed code change.")]
    pub git_head: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckPrArtifactParams {
    #[schemars(
        description = "Full pull request URL, https://github.com/<owner>/<repo>/pull/<number>."
    )]
    pub pull_request: String,
    #[schemars(description = "Full lowercase id of the commit the artifact must be for.")]
    pub git_head: String,
    #[schemars(description = "The artifact's number on the pull request.")]
    pub number: std::num::NonZeroU64,
    #[schemars(
        description = "The `artifact` object GitHub returned: id, number, name, type, commit_oid, creator and updated_by_actor. Other keys are ignored, so leave out body."
    )]
    pub artifact: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WalkScenariosParams {
    #[schemars(
        description = "One or more `Specification` case documents (separated by `---`, apiVersion eventmodel.atlas.trogonstack.com/v1alpha1, kind Specification). Each spec has `given` (initial `events` with payloads and external `readModels` rows), ordered `steps` (`command`, optional `via` automation or UI slice, `answer` with the external values the command receives, and `expect` with `emit` event refs or a `reject` reason code plus `readModels` rows), and `then.readModels` rows expected at the end. Refs are `slug`, `namespace/slug` or `namespace/slug@version`."
    )]
    pub cases_yaml: String,
    #[schemars(
        description = "Namespaces to load in addition to the ones the cases name, for example an upstream namespace whose events feed local projections. Ignored when manifests_yaml is set."
    )]
    #[serde(default)]
    pub namespaces: Vec<String>,
    #[schemars(
        description = "Walk these manifest documents (as accepted by apply_manifests) instead of the stored model, e.g. to check a proposed change before applying it. Nothing is written, but the server is still called to resolve the tenant type libraries the manifests' namespaces declare."
    )]
    #[serde(default)]
    pub manifests_yaml: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportOpensloParams {
    #[schemars(
        description = "Namespace to export: its ServiceLevelIndicators, ServiceLevelObjectives, AlertPolicies, AlertNotificationTargets, and referenced Components, rendered as OpenSLO v1 multi-document YAML."
    )]
    pub namespace: String,
    #[schemars(
        description = "openslo-bindings.yaml content: maps each SLI's Signal to the DataSource and the per-role metricSource query templates (threshold/good/bad/total) OpenSLO needs but the model does not carry."
    )]
    pub bindings_yaml: String,
    #[serde(default)]
    #[schemars(
        description = "Emit a documented placeholder metricSource (type Unbound) for any SLI whose signal has no entry in bindings_yaml, instead of failing the export."
    )]
    pub allow_placeholder_metrics: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterNamespaceParams {
    #[schemars(
        description = "Human label to claim. Unique within the owner, not globally: two owners can each have an `orders`."
    )]
    pub name: String,
    #[schemars(
        description = "Owner to register under. Leave empty for your own, which is the only value a non-admin caller may use."
    )]
    #[serde(default)]
    pub parent: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveNamespaceParams {
    #[schemars(
        description = "Namespace id, not name. A move crosses an ownership boundary and names are only unique inside one; list_namespaces reports the id."
    )]
    pub id: String,
    #[schemars(description = "Owner to move it to.")]
    pub parent: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteNamespaceParams {
    #[schemars(
        description = "Namespace id, not name; list_namespaces reports the id. The namespace must hold no entity on baseline or on any branch."
    )]
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetBackingReportParams {
    #[schemars(
        description = "Count only subjects in these namespace ids. Omit for every visible namespace. Evidence is read from the whole visible model either way."
    )]
    #[serde(default)]
    pub namespaces: Option<Vec<String>>,
    #[schemars(
        description = "Also return an ENTITY_UNBACKED Info finding per subject settled as unbacked. Off by default."
    )]
    #[serde(default)]
    pub include_unbacked_findings: bool,
    /// When true, return the response as proto3-rendered JSON inside a
    /// `{ "json": "..." }` envelope instead of `{ "binpb_base64": "..." }`.
    #[serde(default)]
    pub json: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetSnapshotIdParams {
    #[schemars(
        description = "Restrict the snapshot to these namespaces. Omit for every namespace. Two snapshot ids are comparable only when taken over the same scope."
    )]
    #[serde(default)]
    pub namespaces: Option<Vec<String>>,
    #[schemars(
        description = "Include the per-entity content hashes. Off by default; turn on to locate which entities differ between two snapshot ids."
    )]
    #[serde(default)]
    pub include_entries: bool,
    #[schemars(description = "Return the response as proto3 JSON.")]
    #[serde(default)]
    pub json: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBranchParams {
    #[schemars(
        description = "Branch name: ASCII alphanumeric, '-', '_', '.', max 200 chars per segment, no leading '.', at most one '/' to express an owner prefix, e.g. \"alex/retention-rework\"."
    )]
    pub name: String,
    #[serde(default)]
    #[schemars(description = "Free-form description stored with the branch.")]
    pub doc: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteBranchParams {
    #[schemars(description = "Name of the branch to delete.")]
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffBranchParams {
    #[schemars(description = "Name of the branch to diff against baseline.")]
    pub name: String,
    /// When true, return the response as proto3-rendered JSON inside a
    /// `{ "json": "..." }` envelope instead of the default
    /// `{ "binpb_base64": "..." }`.
    #[serde(default)]
    pub json: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeBranchParams {
    #[schemars(description = "Name of the branch to merge onto baseline.")]
    pub name: String,
    #[serde(default)]
    #[schemars(
        description = "Run full conflict detection and post-merge validation without persisting anything, even on success."
    )]
    pub dry_run: bool,
    #[serde(default)]
    #[schemars(
        description = "Keep the branch (now empty of deltas) after a successful merge instead of deleting it. Ignored when dry_run is true or the merge does not apply."
    )]
    pub keep_branch: bool,
    #[serde(default)]
    #[schemars(
        description = "Land the combined result for edit/edit conflicts whose two sides changed different field paths, instead of reporting them as conflicts. Conflicts where both sides changed the same field path still block, as do edit/delete and delete/edit conflicts."
    )]
    pub auto_merge: bool,
    #[serde(default)]
    #[schemars(
        description = "Why these decision records land without an approver. Set it only when the user asked to skip approval, and only when who_am_i lists the namespace in bypasses_approval. The changeset keeps the reason and records a bypass, not an approval."
    )]
    pub approval_bypass_reason: Option<String>,
    #[serde(default)]
    pub json: Option<bool>,
    #[schemars(
        description = "Idempotency key: replaying the same operation_id with the same arguments returns the original outcome instead of merging twice. Look its status up with get_operation. Must not be set together with dry_run."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
    #[schemars(
        description = "Approve the decision records this merge lands, by the digest a dry run returned in approval. Set it only after the user has read what lands and told you to approve it. The server accepts it only from a principal who_am_i lists as an approver, and never from an agent principal. Not together with approval_bypass_reason."
    )]
    #[serde(default)]
    pub approval_digest: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateBranchParams {
    #[schemars(
        description = "Name of the branch to rebase forward: advances non-conflicting deltas' recorded base to the current baseline; conflicting entries are left untouched and returned for resolve_branch_entry."
    )]
    pub name: String,
    #[serde(default)]
    pub json: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveBranchEntryParams {
    #[schemars(description = "Name of the branch holding the conflicting entry.")]
    pub name: String,
    #[schemars(description = "Entity kind of the conflicting entry.")]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "Schema version number, e.g. 1")]
    pub version: u64,
    #[schemars(
        description = "\"take_theirs\" overwrites the branch's delta with the current baseline content (or removes the delta entirely if baseline no longer has the key). \"keep_ours\" keeps the branch's current value, rebasing base/base_etag forward to the current baseline so the conflict clears."
    )]
    pub resolution: String,
    #[schemars(
        description = "The entry state the decision was made from: copy the `state` object of this entry from diff_branch or update_branch unchanged. The resolution is refused as stale (data.category \"stale_state\") if any side moved since; diff again and decide from the fresh entry."
    )]
    pub expected_state: ExpectedBranchEntryState,
    #[schemars(
        description = "Idempotency key: replaying the same operation_id with the same arguments returns the original outcome instead of resolving twice. Look its status up with get_operation."
    )]
    #[serde(default)]
    pub operation_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetOperationParams {
    #[schemars(
        description = "The operation_id a prior mutating tool call was given. Status is pending (claimed, not yet settled), applied (persisted; a receipt exists), rejected/not_applied (did not persist; safe to retry under a new operation_id), or unknown (never claimed, settled long enough ago to be forgotten, or belongs to a branch-scoped mutation, which keeps no durable receipt)."
    )]
    pub operation_id: String,
}

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExpectedBranchEntryState {
    #[serde(default, alias = "baseEtag")]
    pub base_etag: String,
    #[serde(default, alias = "oursEtag")]
    pub ours_etag: String,
    #[serde(default, alias = "theirsEtag")]
    pub theirs_etag: String,
}

#[cfg(test)]
mod deny_unknown_params_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    // The adapter must reject parameters it does not understand instead of
    // silently doing something else, such as returning unfiltered results for
    // a misspelled filter.
    #[test]
    fn unknown_parameter_is_rejected() {
        let err = serde_json::from_value::<ListEntitiesParams>(serde_json::json!({
            "entity_kinds": ["event_model"],
            "page_size": 10
        }));
        assert!(
            err.is_err(),
            "unknown field `entity_kinds` must fail deserialization"
        );
        let msg = err.unwrap_err().to_string();
        assert!(msg.contains("unknown field"), "{msg}");
    }

    #[test]
    fn known_parameters_still_parse() {
        let ok = serde_json::from_value::<ListEntitiesParams>(serde_json::json!({
            "kind": "event_model",
            "kinds": ["storyboard"],
            "namespace": "account-deletion",
            "page_size": 10
        }));
        assert!(ok.is_ok(), "{ok:?}");
    }

    #[test]
    fn put_entity_json_accepts_an_object_or_a_json_string() {
        let entity = serde_json::json!({"event": {"title": "Order placed"}});
        let from_object = serde_json::from_value::<PutEntityJsonParams>(
            serde_json::json!({ "entity_json": entity }),
        )
        .unwrap();
        let from_string = serde_json::from_value::<PutEntityJsonParams>(
            serde_json::json!({ "entity_json": entity.to_string() }),
        )
        .unwrap();
        let parse = |p: &PutEntityJsonParams| {
            serde_json::from_str::<serde_json::Value>(&p.entity_json.to_json_text()).unwrap()
        };
        assert_eq!(parse(&from_object), entity);
        assert_eq!(parse(&from_string), entity);
    }

    #[test]
    fn batch_mutate_json_accepts_an_object_or_a_json_string() {
        let request = serde_json::json!({"validateOnly": true, "ops": []});
        let from_object = serde_json::from_value::<BatchMutateJsonParams>(
            serde_json::json!({ "request_json": request }),
        )
        .unwrap();
        let from_string = serde_json::from_value::<BatchMutateJsonParams>(
            serde_json::json!({ "request_json": request.to_string() }),
        )
        .unwrap();
        let parse = |p: &BatchMutateJsonParams| {
            serde_json::from_str::<serde_json::Value>(&p.request_json.to_json_text()).unwrap()
        };
        assert_eq!(parse(&from_object), request);
        assert_eq!(parse(&from_string), request);
    }

    #[test]
    fn json_payload_arguments_advertise_object_and_string() {
        for (schema, field) in [
            (schemars::schema_for!(PutEntityJsonParams), "entity_json"),
            (schemars::schema_for!(BatchMutateJsonParams), "request_json"),
        ] {
            let types = &schema.as_value()["properties"][field]["type"];
            assert_eq!(
                *types,
                serde_json::json!(["object", "string"]),
                "{schema:?}"
            );
        }
    }

    #[test]
    fn apply_manifests_params_reject_unknown_field() {
        let err = serde_json::from_value::<ApplyManifestsParams>(serde_json::json!({
            "manifests_yaml": "...",
            "dryRun": true
        }));
        assert!(
            err.is_err(),
            "unknown field `dryRun` must fail deserialization"
        );
    }

    #[test]
    fn apply_manifests_params_dry_run_defaults_to_false() {
        let ok = serde_json::from_value::<ApplyManifestsParams>(serde_json::json!({
            "manifests_yaml": "..."
        }))
        .unwrap();
        assert!(!ok.dry_run);
    }

    #[test]
    fn prune_manifests_params_dry_run_defaults_to_false() {
        let ok = serde_json::from_value::<PruneManifestsParams>(serde_json::json!({
            "manifests_yaml": "..."
        }))
        .unwrap();
        assert!(!ok.dry_run);
        assert!(ok.operation_id.is_none());
    }

    #[test]
    fn apply_manifests_has_no_prune_parameter() {
        let parsed = serde_json::from_value::<ApplyManifestsParams>(serde_json::json!({
            "manifests_yaml": "...",
            "prune": true
        }));
        assert!(parsed.is_err(), "pruning must use prune_manifests");
    }

    #[test]
    fn diff_manifests_accepts_prune() {
        let diff = serde_json::from_value::<DiffManifestsParams>(serde_json::json!({
            "manifests_yaml": "...",
            "prune": true
        }))
        .unwrap();
        assert!(diff.prune);
    }

    // validate_project tool description: "set exactly one" of project_* or
    // domain_*. Omitting project_version currently defaults to 0 via
    // serde(default), so agents look up project@0 instead of failing fast.
    #[test]
    fn validate_project_omitted_version_must_not_silently_become_zero() {
        let parsed = serde_json::from_value::<ValidateProjectParams>(serde_json::json!({
            "project_namespace": "acme",
            "project_slug": "core"
        }));
        if let Ok(p) = parsed {
            assert_ne!(
                p.project_version,
                Some(0),
                "omitted project_version silently became 0; agents will look up a non-existent @0 id"
            );
        }
    }

    #[test]
    fn validate_project_params_reject_both_project_and_domain_scope() {
        // Handler description says set exactly one scope. Params currently
        // accept both; the handler then silently prefers project.
        let parsed = serde_json::from_value::<ValidateProjectParams>(serde_json::json!({
            "project_namespace": "acme",
            "project_slug": "core",
            "project_version": 1,
            "domain_namespace": "acme",
            "domain_slug": "commerce",
            "domain_version": 1
        }));
        assert!(
            parsed.is_err(),
            "both project and domain scope must be rejected at the schema boundary; got {parsed:?}"
        );
    }

    #[test]
    fn validate_project_params_accept_a_namespace_scope() {
        let parsed = serde_json::from_value::<ValidateProjectParams>(serde_json::json!({
            "namespace": "acme"
        }))
        .unwrap();
        assert_eq!(parsed.namespace.as_deref(), Some("acme"));
    }

    #[test]
    fn validate_project_params_reject_a_namespace_beside_another_scope() {
        let parsed = serde_json::from_value::<ValidateProjectParams>(serde_json::json!({
            "namespace": "acme",
            "domain_namespace": "acme",
            "domain_slug": "commerce",
            "domain_version": 1
        }));
        assert!(parsed.is_err(), "got {parsed:?}");
    }

    #[test]
    fn detect_latent_type_couplings_params_accept_a_namespace_scope() {
        let parsed = serde_json::from_value::<DetectLatentTypeCouplingsParams>(serde_json::json!({
            "namespace": "acme"
        }))
        .unwrap();
        assert_eq!(parsed.namespace.as_deref(), Some("acme"));
    }

    #[test]
    fn detect_latent_type_couplings_params_reject_dual_scope() {
        let parsed = serde_json::from_value::<DetectLatentTypeCouplingsParams>(serde_json::json!({
            "namespace": "acme",
            "domain_namespace": "acme",
            "domain_slug": "commerce",
            "domain_version": 1
        }));
        assert!(parsed.is_err(), "got {parsed:?}");
    }

    // Server DeleteByQuery rejects max_deletes=0 (FailedPrecondition); the MCP
    // schema must not document "0 = unlimited" or let omitted become 0.
    #[test]
    fn delete_by_query_omitted_max_deletes_must_not_silently_become_zero() {
        let parsed = serde_json::from_value::<DeleteByQueryParams>(serde_json::json!({
            "namespace": "shop"
        }));
        if let Ok(p) = parsed {
            assert!(
                p.max_deletes > 0,
                "omitted max_deletes must not become 0 (server rejects 0); got {p:?}"
            );
        }
    }

    #[test]
    fn delete_by_query_zero_max_deletes_must_be_rejected() {
        let parsed = serde_json::from_value::<DeleteByQueryParams>(serde_json::json!({
            "namespace": "shop",
            "max_deletes": 0
        }));
        assert!(
            parsed.is_err(),
            "max_deletes=0 must fail at the schema boundary (server requires >0); got {parsed:?}"
        );
    }

    // Same silent-0 footgun as validate_project: omitted version becomes 0 and
    // the handler looks up domain@0 instead of failing fast.
    #[test]
    fn list_entities_by_domain_omitted_version_must_not_silently_become_zero() {
        let parsed = serde_json::from_value::<ListEntitiesByDomainParams>(serde_json::json!({
            "namespace": "acme",
            "slug": "commerce"
        }));
        if let Ok(p) = parsed {
            assert_ne!(
                p.version, 0,
                "omitted version silently became 0; agents will look up a non-existent domain@0"
            );
        }
    }

    #[test]
    fn search_params_schema_must_advertise_server_query_byte_limit() {
        // Server search_entities rejects queries > 2048 bytes. The MCP tool
        // schema / handler must not claim or accept a higher limit.
        let schema = schemars::schema_for!(SearchParams);
        let text = serde_json::to_string(&schema).unwrap_or_default();
        assert!(
            text.contains("2048"),
            "SearchParams schema must advertise the server 2048-byte query cap; got {text}"
        );
        assert!(
            !text.contains("4096"),
            "SearchParams schema must not advertise the stale 4096-byte cap; got {text}"
        );
    }

    // Server get_impact maps max_depth=0 to ADVERTISED_MAX_IMPACT_DEPTH (16),
    // not an unbounded walk. Advertising "0 = unlimited" misleads agents into
    // thinking they requested a full transitive closure.
    #[test]
    fn impact_params_schema_must_not_claim_max_depth_zero_is_unlimited() {
        let schema = schemars::schema_for!(ImpactParams);
        let text = serde_json::to_string(&schema).unwrap_or_default();
        assert!(
            !text.contains("unlimited"),
            "ImpactParams must not claim max_depth 0 is unlimited (server caps at 16); got {text}"
        );
        assert!(
            text.contains("16"),
            "ImpactParams schema must advertise the server max_depth cap of 16; got {text}"
        );
    }

    // Same silent-0 class as validate_project / list_entities_by_domain:
    // get_impact / retarget / batch_get accept version=0 and look up @0.
    #[test]
    fn impact_params_version_zero_must_be_rejected() {
        let parsed = serde_json::from_value::<ImpactParams>(serde_json::json!({
            "kind": "event",
            "namespace": "shop",
            "slug": "order-placed",
            "version": 0
        }));
        assert!(
            parsed.is_err(),
            "version=0 must fail at the schema boundary; got {parsed:?}"
        );
    }

    #[test]
    fn retarget_params_from_version_zero_must_be_rejected() {
        let parsed = serde_json::from_value::<RetargetReferencesParams>(serde_json::json!({
            "from_kind": "event",
            "from_namespace": "shop",
            "from_slug": "order-placed",
            "from_version": 0,
            "to_version": 2
        }));
        assert!(
            parsed.is_err(),
            "from_version=0 must fail at the schema boundary; got {parsed:?}"
        );
    }

    #[test]
    fn batch_get_entity_spec_version_zero_must_be_rejected() {
        let parsed = serde_json::from_value::<BatchGetParams>(serde_json::json!({
            "refs": [{"kind": "event", "namespace": "shop", "slug": "x", "version": 0}]
        }));
        assert!(
            parsed.is_err(),
            "EntitySpec version=0 must fail at the schema boundary; got {parsed:?}"
        );
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompileTypeLibraryParams {
    #[schemars(
        description = "proto3 JSON of a TypeLibrary message, e.g. {\"id\": {\"namespace\": \"shop\", \"slug\": \"acme.orders\", \"version\": 1}, \"files\": [{\"path\": \"acme/orders/v1/orders.proto\", \"content\": \"syntax = \\\"proto3\\\"; ...\"}]}"
    )]
    pub library_json: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveTypeParams {
    #[schemars(description = "Namespace whose live type libraries are searched.")]
    pub namespace: String,
    #[schemars(
        description = "Any type_url naming the message, e.g. type.googleapis.com/acme.orders.v1.OrderPlaced"
    )]
    pub type_url: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResponsibilityQueryParams {
    #[schemars(
        description = "Exact proto3 JSON request for this query RPC. Preserve typed subject alternatives, owner UID, local IDs, direction and optional digest pins. No shorthand or inferred ownership."
    )]
    pub request_json: JsonPayload,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogQueryParams {
    #[schemars(
        description = "Exact native query request in proto3 JSON. Preserve selector alternatives, UID, local identity, digest pin presence and checked scope. No inferred historical hydration."
    )]
    pub request_json: JsonPayload,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GlossaryRequestParams {
    #[schemars(
        description = "Exact glossary RPC request in proto3 JSON. Preserve context selection, exact versions and evidence pins. Review requires an authenticated User writer, current ifMatch, disposition and reason; review actor/time/digest are server-owned."
    )]
    pub request_json: JsonPayload,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArtifactRequestParams {
    #[schemars(
        description = "Exact artifact gRPC request in proto3 JSON. begin_artifact_upload requires namespace, filename, mediaType, size in bytes and sha256. complete_artifact_upload requires namespace and uploadId. get_artifact and get_artifact_download require namespace and artifactId. get_artifact_storage_info accepts an empty object. Only directUpload=true allows HTTP PUT to a direct S3 presigned URL. When false or omitted, use UploadArtifactContent gRPC through an SDK or the CLI; no Atlas HTTP transfer endpoint exists. Remote MCP cannot read caller-local file paths."
    )]
    pub request_json: JsonPayload,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceRequestParams {
    #[schemars(
        description = "Exact source RPC proto3 JSON request. Supply complete native owners explicitly; preserve typed selectors, adoption, field ownership, guards and branch. Source pointers are inert; no source fetch or execution."
    )]
    pub request_json: JsonPayload,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportAttestedModelParams {
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "EventModel version (>0). Call get_latest_version for the newest.")]
    pub version: u64,
    #[schemars(
        description = "Changeset id from list_changesets. Describes baseline as it stood right after that changeset landed instead of its current state. Not allowed with a branch."
    )]
    #[serde(default)]
    pub as_of_changeset: Option<String>,
    #[schemars(
        description = "Return a bundle that does not cover its whole scope, marked incomplete with its reasons and unresolved entities, instead of refusing with EXPORT_INCOMPLETE. Defaults to false."
    )]
    #[serde(default)]
    pub allow_incomplete: bool,
    #[schemars(
        description = "Include the sealed bundle as proto3 JSON in bundle_json, the input verify_attested_bundle takes. Off by default because a bundle carries every manifest and finding; a bundle over 4 MiB is left out and bundle_omitted says so."
    )]
    #[serde(default)]
    pub include_bundle: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtectEntityParams {
    #[schemars(description = "Entity kind in snake_case, e.g. event or read_model.")]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    #[schemars(description = "Why the identity is frozen; every refused writer is shown it.")]
    pub reason: String,
    #[serde(default)]
    #[schemars(description = "Check the request without protecting anything.")]
    pub validate_only: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyAttestedBundleParams {
    #[schemars(
        description = "The bundle's proto3 JSON, as export_attested_model returns in bundle_json or trogon-atlas export-attested saves. At most 4 MiB."
    )]
    pub bundle_json: String,
    #[schemars(
        description = "SPKI PEM Ed25519 public keys whose signature to accept. When given, an unsigned bundle or one signed by any other key fails. Omit to check integrity only."
    )]
    #[serde(default)]
    pub trusted_public_keys_pem: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDecisionRecordFile {
    #[schemars(
        description = "File name as it appears in links between records, for example 0002-use-postgres.md. Names must be unique."
    )]
    pub name: String,
    #[schemars(description = "The Markdown text of the record.")]
    pub content: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDecisionRecordsParams {
    #[schemars(description = "Decision log name written into every record.")]
    pub log: String,
    #[schemars(description = "Namespace for the planned Documents and Decisions.")]
    pub namespace: String,
    #[schemars(
        description = "The Nygard and MADR Markdown files of the log, at most 500 files and 4 MiB of text together with the mapping."
    )]
    pub files: Vec<PlanDecisionRecordFile>,
    #[serde(default)]
    #[schemars(
        description = "Mapping YAML (version 1): default and per-record subjects, status overrides, consequence kinds, decider names to Person or Team, and external record references. Omit for an empty mapping, which leaves out every record that needs reviewer input."
    )]
    pub mapping: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnprotectEntityParams {
    #[schemars(description = "Entity kind in snake_case, e.g. event or read_model.")]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    #[serde(default)]
    #[schemars(
        description = "Lift only the row at this revision, as get_entity_protection or list_entity_protections report it; refused with STALE_PRECONDITION once the row has moved. Also how an unreadable row is lifted. Omit to lift whatever is current."
    )]
    pub if_match: Option<u64>,
    #[serde(default)]
    #[schemars(description = "Check the request without lifting anything.")]
    pub validate_only: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetEntityProtectionParams {
    #[schemars(description = "Entity kind in snake_case, e.g. event or read_model.")]
    pub kind: String,
    pub namespace: String,
    pub slug: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListEntityProtectionsParams {
    #[serde(default)]
    #[schemars(description = "Only identities in this namespace. Omit for every visible one.")]
    pub namespace: Option<String>,
}
