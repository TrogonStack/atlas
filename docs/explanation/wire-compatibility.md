# Wire compatibility and mixed-version operation

The trogon-atlas CLI, the Studio gateway and the server ship from one tree,
but they are not upgraded at the same instant. An agent's CLI can be a
release ahead of the server it talks to, or a release behind. The MCP tools
are served by the server itself, so they always match it. This page
explains what keeps those combinations safe: a breaking-change gate on the
protobuf contract, and a discovery handshake that runs before any mutation.

## Current development policy

Atlas is currently greenfield. Breaking schema and API changes are acceptable;
development data can be recreated. Prefer the intended model directly over
compatibility aliases, duplicate representations or migration layers added only
to preserve unreleased contracts. A change still needs a coherent contract,
generated clients, validation and tests.

The mixed-version handshake prevents incompatible tools from making unsafe
writes. It does not promise support for historical development data. Record
intentional breaks through the existing baseline procedure so checks distinguish
an accepted change from accidental drift.

## Protobuf package ownership

When a client reads a Team, it calls
`/trogonatlas.api.v1alpha1.AtlasService/GetEntity`. The request identifies
the entity with an `identity.EntityKind` and a `type.Id`. The response carries a
`model.Entity` whose selected payload is a `responsibility.Team`. The
Team's namespace, slug and version still identify the same catalog entry.
The protobuf package tells a decoder which message describes the payload.

Each name below expands to `trogonatlas.<name>.v1alpha1` in the
[canonical proto tree](../../proto/trogonatlas/).

| Package | Owns |
| --- | --- |
| `type` | Leaf values such as `Id`, `SystemMeta`, `ConnectionId` and `CalendarDate` |
| `identity` | Entity kinds, exact references, shared selectors and the values those selectors need |
| `schema` | Field shapes, enumerations, libraries, property paths and field annotations |
| `eventmodel` | Moments, edges, slices, scenarios, storyboards, Event Models and behavioral annotations |
| `strategic` | Projects, domains, bounded contexts, terms, ambiguities and glossary evidence |
| `architecture` | Systems, channels, stores, contracts, data products, design graphs, reliability and agent metadata |
| `responsibility` | Teams, people, contacts and assignments |
| `decision` | Decisions, documents, anchors and document collections |
| `annotation` | Shared metadata such as questions, links and lifecycle information |
| `adr` | Record metadata that a Decision can carry |
| `model` | The [Entity union](../../proto/trogonatlas/model/v1alpha1/entity.proto) |
| `catalog` | Artifact metadata, branches, changesets, namespaces, protections, snapshots and shared query records |
| `graph` | [References and traversal paths](../../proto/trogonatlas/graph/v1alpha1/graph.proto) used by the reverse index and impact analysis |
| `analysis` | [Analysis scopes, inferred mappings and findings](../../proto/trogonatlas/analysis/v1alpha1/analysis.proto) |
| `validation` | [Rules, findings, coverage and change assessments](../../proto/trogonatlas/validation/v1alpha1/validation.proto) |
| `attestation` | [Bundles and signatures](../../proto/trogonatlas/attestation/v1alpha1/bundle.proto) that a reader can verify offline |
| `source` | [Registrations, snapshots, mappings, run plans and commit markers](../../proto/trogonatlas/source/v1alpha1/source_integration.proto) used in reconciliation and recovery |
| `api` | [AtlasService](../../proto/trogonatlas/api/v1alpha1/service.proto) and its request and response messages |
| `api.adr` | [DecisionLogService](../../proto/trogonatlas/api/adr/v1alpha1/decision_log.proto) and its queries |

Put each new payload with the domain that defines its meaning. If another
domain needs to point to it, give that domain an exact reference from
`identity`. For example, a reliability objective can name a particular
slice without importing its behavior. When a domain needs an embedded
value, import its owner directly. A Domain embeds architecture message
claims and memberships.

For example, a checkout UI can keep the cart visible when the connection
drops and refresh it on reconnect. Its [`FailureModeAnnotation`](../../proto/trogonatlas/eventmodel/v1alpha1/annotations.proto)
describes that behavior in the UI's metadata. A [`DerivedFieldAnnotation`](../../proto/trogonatlas/schema/v1alpha1/annotations.proto)
on an order field describes where its value comes from. A slice validator
can use that information while the field definition stays in `schema`.
Likewise, `architecture.UiHosting` records which component hosts the UI.
The UI can move to a different component without changing its behavior.

The Entity union imports the payloads it can hold. Keeping the union out
of `identity` lets payloads use shared references without creating a
cycle.

Reserve `api` for services, their requests and responses, and views specific
to those calls. For example, `api.ExportAttestedModelResponse` carries an
`attestation.AttestedModelBundle`. An offline verifier can load the bundle
and its validation rules without importing a service. Atlas owns these
records under `trogonatlas`. The shared `trogon.*` root belongs to
`trogon-proto`.

Run `mise run proto:check-imports` to check the
[permitted dependencies](../../.config/mise/tasks/proto/check-imports).
The check follows imports through external files. A domain file cannot
reach a product's `api` package or any package that declares a service,
even through a file that contains only messages. Shared annotations such
as `google.api.http` remain usable.

Register metadata carried only in `Any` with the relevant decoders, since
the enclosing message need not import the metadata file.

## Manifest API groups

Each manifest document pairs its `kind` with the `apiVersion` of the
domain that owns its payload. A file can mix groups by separating
documents with `---`. For example, a read model in the fulfillment
namespace uses the Event Modeling group.

```yaml
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: ReadModel
metadata:
  name: fulfillment-queue
  namespace: acme-fulfillment
```

| `apiVersion` | Stored kinds |
| --- | --- |
| `eventmodel.atlas.trogonstack.com/v1alpha1` | `Event`, `Command`, `ReadModel`, `Processor`, `Ui`, `Persona`, `Swimlane`, `CommandSlice`, `ReadModelSlice`, `AutomationSlice`, `UiSlice`, `Storyboard`, `EventModel`, `Screen` |
| `architecture.atlas.trogonstack.com/v1alpha1` | `Component`, `ExternalSystem`, `Tracker`, `ServiceLevelIndicator`, `ServiceLevelObjective`, `AlertPolicy`, `AlertNotificationTarget`, `Channel`, `DataStore`, `Specification`, `DataProduct`, `DesignGraph`, `SystemGroup` |
| `strategic.atlas.trogonstack.com/v1alpha1` | `BoundedContext`, `Domain`, `Subdomain`, `Project`, `Term`, `Ambiguity` |
| `schema.atlas.trogonstack.com/v1alpha1` | `Schema`, `TypeLibrary`, `Enumeration` |
| `responsibility.atlas.trogonstack.com/v1alpha1` | `Team`, `Person` |
| `decision.atlas.trogonstack.com/v1alpha1` | `Decision`, `Document` |

The CLI and MCP reject a mismatched group and export each document with
its own group. All six groups use the same `AtlasService`. The
`metadata.namespace` field identifies where the entity lives, so a
Team and a ReadModel can share a namespace while using different groups.

The [scenario walker](../reference/walk-scenarios.md#case-format) also
uses the name `Specification` for a local test case with `given` and
`steps`. Those cases belong to `eventmodel`. Only the stored contract
uses `architecture`.

## Revision 35 cutover

Revision 35 raises both mutation floors to 35. The API reports
`trogonatlas.api.v1alpha1` in `GetServerInfo.schema_version` and in the
`ErrorInfo` domain. Choose the [manifest API group](#manifest-api-groups)
for each kind. For example, `kind: Event` selects
`trogonatlas.eventmodel.v1alpha1.Event`. Its embedded Schema uses
`type.googleapis.com/trogonatlas.schema.v1alpha1.Schema`.

Discovery itself moved to `/trogonatlas.api.v1alpha1.AtlasService/GetServerInfo`.
A client using the previous service path can fail before receiving any
revision information. A failed discovery must prevent the write.

Create a new source preview after the cutover. The plan digest includes
the fully qualified name `trogonatlas.source.v1alpha1.SourceRunPlan`.
Artifact publication receipts and attested bundles keep their existing
digest inputs.

Use matching builds and a fresh development store for this change. The
store checks its own layout marker on startup. Changing that marker by hand
cannot update embedded type URLs, snapshots or operation records. Follow
the [cutover procedure](../how-to/ship-a-breaking-proto-change.md#switch-a-development-environment-to-revision-35).

## Why the protobuf contract is checked with the FILE rule set

`buf breaking` offers increasingly strict rule sets: `WIRE`, `WIRE_JSON`,
`PACKAGE` and `FILE`. Each includes the ones before it. The contract uses
`FILE`, configured in `proto/buf.yaml`, because more
than the binary encoding is persisted or exchanged:

- Manifests and the MCP `*_json` tools are proto3 JSON. JSON carries field
  names and enum value names, so renaming either breaks every stored manifest
  and every agent prompt that spells them. `WIRE_JSON` is the minimum that
  catches this.
- Annotations are stored as `google.protobuf.Any`, whose type URL embeds the
  fully qualified message name. Renaming a message or moving it to another
  package strands every stored payload; a prior package rename stranded
  stored payloads this way. `WIRE_JSON` does not catch a message rename;
  `PACKAGE` and `FILE` do.
- Studio loads the canonical `.proto` files at runtime, file by file, and
  the manifest JSON Schema is derived from the descriptors. Moving a
  type between files changes what those consumers see. Only `FILE` catches
  that.

The cost of `FILE` is that purely cosmetic reorganizations, such as moving a
message into another file, need the intentional-break procedure. That is a
deliberate trade: such moves are rare and the procedure is cheap.

## The baseline

The check compares the working tree against a baseline revision of the same
directory. There are no releases yet, so the baseline is `main`: a pull
request may not break what `main` already serves. CI sets the baseline with
`TROGON_ATLAS_PROTO_BASELINE_REF=origin/main`; locally the script defaults to
`main`.

Once releases exist, the supported released contract becomes the baseline.
Tag each release (for example `trogon-atlas-server@v1.2.0`), and point
`TROGON_ATLAS_PROTO_BASELINE_REF` at the oldest release still supported, in a
second CI step next to the `main` comparison. Comparing against `main` alone
would let a break land in two steps that each look compatible with the
previous commit but not with what users run.

Intentional breaks are not handled by disabling the check. They are
acknowledged finding by finding in
`rsworkspace/crates/trogon-atlas-proto/acknowledged-breaking-changes.txt`; see
[ship a breaking proto change](../how-to/ship-a-breaking-proto-change.md).

## The discovery handshake

`GetServerInfo` is the one discovery contract. It already reported the schema
label, optional RPCs and limits; it now also reports what a client needs to
know before mutating:

| Field | Meaning |
| --- | --- |
| `schema_version` | API package implemented by the server, `trogonatlas.api.v1alpha1`. A different value means a different contract. |
| `contract_revision` | Monotonic revision within the schema. Zero means the server predates revisions. |
| `min_client_contract_revision` | Oldest client revision the server accepts mutations from. |
| `features.mutations` | The server accepts writes. A read-only deployment reports false. |
| `features.validate_only` | `validate_only`, `dry_run` and `DRY_RUN` never persist. |
| `features.branch_scoped_requests` | The `x-trogon-atlas-branch` header is honored. |
| `features.state_preconditions` | Lookups report etags and the server enforces the revisions a plan or conflict resolution was made against (see [stale plans](stale-plans.md)). Required by apply and resolve. |

The gating flags exist because proto3 is forgiving in a dangerous way.
A server that does not know a request field drops it silently, and a server
that does not know a metadata header ignores it. A dry run sent to such a
server persists, and a branch write lands on baseline. A server that predates
a flag reports it as false, which is the answer that keeps the client from
sending the request.

The trogon-atlas CLI and the MCP adapter call `GetServerInfo` before every mutation and
refuse with a typed `CompatibilityError` when:

- the schema differs,
- the server's `contract_revision` is below the client's
  `MIN_SERVER_CONTRACT_REVISION` (upgrade the server),
- the client's `CONTRACT_REVISION` is below the server's
  `min_client_contract_revision` (upgrade the client), or
- the mutation needs a capability the server does not advertise.

Reads are not gated, so an agent can still call `get_server_info` and see why
a write was refused. The decision lives in `trogon-atlas-client::compat` so
every surface applies the same rules; the revision constants live next to
`SCHEMA_VERSION` in `trogon-atlas-proto`.

## Stable connection identity

Contract revision 9 introduced the requirement to preserve explicit connection
IDs. Older writers can drop those fields, and older servers can discard them.
Existing stored entities
are not migrated; persisted connections must already carry valid IDs. New
connections may request server-generated IDs by omitting them on creation.
Once assigned, updates preserve an occurrence ID through reordering and content
annotations. Replacing its role or endpoint requires a new ID. Removed IDs are
retired for that stored entity incarnation, and connection references also pin
the owner's system UID so delete and recreate cannot revive a stale reference.

Contract revision 10 adds Channel and DataStore entity kinds with identified
associations and reference admission. That revision raised both mutation
compatibility floors to 10: clients and servers must understand these owners and preserve
their association IDs and pinned observation references. Upgrade the server
and clients together before authoring these resources. Existing revision-9
entities retain their stored identities.

Contract revision 11 raised both mutation compatibility floors to 11.
It adds Specification members, exact member/content pins and
identified API associations. Writers must preserve member IDs as well as
connection IDs, request/response roles and provider selections. Upgrade clients
and server before authoring these resources; an exact entity version alone
does not pin a mutable contract's content or member incarnation.

Contract revision 12 raised both mutation compatibility floors to 12.
DataProduct writers preserve independent port IDs, nested association IDs
and exact selected access and contract pins. Upgrade clients and server
together before authoring DataProducts; older writers cannot preserve the
complete resource contract.

Revisions 13 through 18 raised both floors again as later resources landed.
Each of those releases refuses writers and servers that predate its floor.

Contract revision 19 raises both mutation compatibility floors to 19.
Addressable schemas carry aggregate intent, identifiers, and property
relationships. An older writer would drop those fields. `GetServerInfo`
followed by `compat::check` refuses that writer before any mutation is sent.
Reads stay available.

Contract revision 19 adds Channel links and storage access claims on Component,
ExternalSystem and DataProduct, and raised both mutation compatibility floors to
19. Older writers could drop these occurrences and their IDs, so they are
refused before they can. The shared `CatalogTitle` and `CatalogText` values moved
to `catalog_values.proto` with unchanged names and field numbers; buf reports the
move as an acknowledged FILE break. Upgrade clients and server together before
authoring these associations. Development data may be recreated.

Contract revision 20 adds `Component.ui_hostings`, which records which UIs a
component hosts, and raises both mutation compatibility floors to 20. An older
writer would drop those hostings, so it is refused before any mutation.

Contract revision 21 adds entity protection: `ProtectEntity`,
`UnprotectEntity`, `ListEntityProtections`, and the `entity_protection`
feature flag. The floors stay at 20. A revision 20 client can still write to a
revision 21 server, and protection is enforced on its writes. A client that
relies on protection requires the `entity_protection` feature before it
sends a protection write, so an older server refuses it rather than ignoring
the protection request.

Contract revision 22 adds `ClassifyImpact` and the
`impact_classification` feature flag. The floors stay at 20 because the RPC
is read-only. A client that relies on impact classification requires the
feature before it sends the request, so an older server refuses it rather
than silently substituting a different impact contract.

Contract revision 23 adds `GetEventModelProjection.as_of_time` and the
`as_of_time` feature flag. The floors stay at 20 because the read is
optional. A client that sends the instant requires the feature first, so an
older server refuses it rather than ignoring the field and returning the
current model.

Contract revision 24 lets an automation scenario state that it issues no
command: `AutomationScenario.then` moves into `oneof outcome` beside the new
`no_command`, and a scenario with neither is rejected. Field 6 keeps its number
and JSON name, so stored scenarios and manifests are unchanged. buf reports the
move as an acknowledged FIELD_SAME_ONEOF break. Both mutation compatibility
floors rise to 24: an older writer would drop `no_command` from a slice it
re-puts, so it is refused before any mutation.

## Supported combinations

| Client vs server | Mutations |
| --- | --- |
| Same release | Allowed. |
| Newer server, client revision at or above the server's minimum | Allowed; new server features stay unused. |
| Newer server that raised `min_client_contract_revision` past the client | Refused; upgrade the client. |
| Older server at or above the client's minimum revision | Allowed for every capability it advertises; others are refused. |
| Server that predates contract revisions | Refused; upgrade the server. |

These combinations assume the same service path and schema label. For an
upgrade within that contract, update the server first and check its client
floor before resuming writes. A change to the service path requires a
coordinated switch, as in the [revision 35 cutover](#revision-35-cutover).

The Studio gateway forwards Studio's own requests to the server and does not
mutate on an agent's behalf, so it does not run the handshake. Studio loads
the canonical proto tree directly at runtime, so there is no copy that can
drift.

## When the revision changes

- Add a request field, enum value or header whose silent omission by an older
  server would change what the request does: bump `CONTRACT_REVISION`, add a
  `Features` flag for it, advertise it from the server, and require it in
  `compat::MutationIntent` when the client relies on it.
- Add something an older server may safely ignore, such as a new response
  field or an optional RPC already covered by a feature flag: no bump.
- Make an intentional breaking change: bump `CONTRACT_REVISION` and raise the
  `MIN_*` constants as the how-to describes.

Contract revision 24 raised both mutation compatibility floors to 24. Native
catalog context writers preserve Decision dates, makers and amendments, Term
domain ownership, and Document content and classifications. CalendarDate uses
the shared type package.

Contract revision 27 adds `Term.summary` and raises both mutation compatibility
floors to 27. The summary is part of the stored Term and its glossary review.
Upgrade the server and write clients together so they preserve it on round trips.
Existing Terms with no summary retain their review identity.

Contract revision 29 adds `Term.properties`, field-grain bindings from a Term to
the shapes that carry it, and raises both mutation compatibility floors to 29. Revision 28 was used by incompatible development builds.
Bindings are part of the stored Term and its glossary review, so an older
writer that drops them would also change the review digest. Existing Terms with
no bindings retain their review identity.

Contract revision 30 adds alternate labels and a broader Term reference to
stored Terms. Both mutation compatibility floors are 30 so replacing a Term
preserves these fields. Exact label searches also require revision 30. An
older server would ignore the filter and return an unfiltered page.

Contract revision 31 adds the decision record profile,
`trogonatlas.adr.v1alpha1.RecordAnnotation`, and raises the minimum server
revision for mutations to 31. An older server stores the profile as an unknown
annotation with only a warning, so record identity, the source pin and its
reference would go unenforced. The minimum client revision stays 30: the
profile is annotation bytes that an older client carries unchanged and cannot
author.

The decision log queries, `trogonatlas.api.adr.v1alpha1.DecisionLogService`,
add no revision. They are a separate read-only service, so an older server
answers `UNIMPLEMENTED` instead of silently ignoring anything.

Contract revision 32 adds the `DECISION_STATUS_DEPRECATED` Decision status and
the `KIND_NEUTRAL` consequence kind. It adds no `Features` flag and leaves both
mutation compatibility floors unchanged. An older server rejects either value
explicitly. Decision validation refuses an unknown status or consequence kind,
the status filters answer `INVALID_ARGUMENT`, replacement admission refuses a
chain that ends at an unknown status, and the backing report marks an unknown
status as unrecognized. An older client keeps the values as numbers: binary
round trips carry them unchanged, JSON output writes the number, and a manifest
that names a new value fails to parse. Nothing drops them silently.

Contract revision 33 adds `ReadModelSlice.source_mode` and the matching
`SOURCE_OWNED_FIELD_SOURCE_MODE` ownership unit. Both mutation
compatibility floors are 33. An older server drops the unknown field, so a
one-of projection is stored as an ordinary all-sources slice and
`PROJECTION_MERGES_BRANCHES` treats the fork as merged. An older client that
round-trips a slice would strip the field for the same reason. An older
server also rejects `SOURCE_OWNED_FIELD_SOURCE_MODE` because the ownership
enum is closed. Existing slices with no `source_mode` stay
`PROJECTION_SOURCE_MODE_UNSPECIFIED`, which means every listed source event
belongs to that moment.

Contract revision 34 adds `ENTITY_KIND_ENUMERATION`, `EnumType.ref`, and the
matching `SOURCE_OWNED_FIELD_VALUES` ownership unit. Both mutation
compatibility floors are 34. An older server would drop the unknown entity
oneof and the new enum-ref field, turning a named enum reference into an
empty inline enum. An older server also rejects
`SOURCE_OWNED_FIELD_VALUES` because the ownership enum is closed. Upgrade
the server and write clients together before authoring Enumeration entities
or `EnumType.ref`. Inline `EnumType.values` keep their previous meaning
when `ref` is unset.

Contract revision 36 adds `MergeBranchRequest.approval_digest` and the
`landing_approval` feature flag. The floors stay at 35. An older client can
still write to a revision 36 server, and a namespace that requires approval
refuses its writes. A client that approves a merge requires the feature before
it sends the digest, because an older server would ignore the field and merge
without an approval. `MergeBranchRequest.approval_bypass_reason` came later
without a new revision: a revision 36 server that does not know it refuses the
merge with `APPROVAL_REQUIRED`.

Revision 19 adds descriptive `DataProduct.resource_associations`, independent
`Specification.message_channels`, and `SchemaBinding.environments` /
`is_default`. `CONTRACT_REVISION`, `MIN_CLIENT_CONTRACT_REVISION`, and
`MIN_SERVER_CONTRACT_REVISION` are all 19. Older writers are refused before a
mutation because they would drop these stored fields. `DataProduct` field 9
stays reserved for storage claims and is not part of this revision. Claim-route
and operation-binding inverse discovery are not included.
