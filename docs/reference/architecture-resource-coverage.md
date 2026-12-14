# Architecture resource coverage

This reference separates native resource support from connection coverage and
acceptance evidence. A retained field or artifact does not establish a checked
relationship, executable behavior, or a passing client workflow. See the
[roadmap](../explanation/architecture-resource-roadmap.md) for design boundaries.

The [native coverage inventory](eventcatalog-coverage.md) consolidates object,
field and relationship acceptance. Its [native-first scope](eventcatalog-coverage.md#native-first-scope)
defers EventCatalog-specific integration to the final mile; it is not remaining
native work.

## Native resource contracts

| Resource | Supported fields and selections | Contract and executable coverage |
| --- | --- | --- |
| Strategic scope | Project, Domain, Subdomain and BoundedContext records; project/domain references, realized subdomains, directed context agreements and authored Domain membership. | [Strategic schema](../../proto/trogonatlas/strategic/v1alpha1/strategic.proto), [reference extraction](../../rsworkspace/crates/trogon-atlas-core/src/refs.rs). |
| Component and ExternalSystem | Component technology and curated exact entity membership; external boundary descriptions, ReadModel external-source links and Processor calls; identified directed architectural declarations between exact boundaries and Component-owned UI-hosting assertions. | [Infrastructure schema](../../proto/trogonatlas/architecture/v1alpha1/infrastructure.proto), [reference extraction](../../rsworkspace/crates/trogon-atlas-core/src/refs.rs), [relationship contract](system-relationship-contracts.md) and [acceptance](system-relationship-acceptance.md). |
| Channel | Address parameters, protocols, delivery declarations, optional broker and bindings to exact AutomationSlice observation occurrences. Independent message declarations, claim routes and operation bindings remain distinct discovery authorities. | [Contract](channel-and-datastore-contracts.md), [acceptance](channel-and-datastore-acceptance.md). |
| DataStore | Store class, technology, purpose, authority, access mode, classification, residency, retention and identified ReadModel attachments. | [Contract](channel-and-datastore-contracts.md), [acceptance](channel-and-datastore-acceptance.md). |
| Specification | Retained artifacts, schema/message/operation members, individual message mappings, operation roles, provider exposures and usages; schema-binding environments and optional default presence. | [Contract](specification-and-api-contracts.md), [acceptance](specification-and-api-acceptance.md). |
| DataProduct | Input/output ports, output contracts, selected storage/channel/operation access, declared lineage and independent resource associations; inspection reports checked model paths separately. | [Contract](data-product-contracts.md), [acceptance](data-product-acceptance.md). |
| Team and Person | Directory records, identified membership and explicit responsibility for an exact entity, supported connection occurrence, Specification member or DataProduct port. | [Contract](responsibility-contracts.md), [acceptance](responsibility-acceptance.md). |
| Decision | Subjects, disposition, options, rationale, consequences, replacement and supporting Document selections; calendar dates, makers and AMENDS declarations. | [Base contract](decision-and-document-contracts.md), [catalog context](catalog-context-contracts.md) and [acceptance](catalog-context-acceptance.md). |
| Document | Subjects, retained text, exact bytes or link, digest, purpose, filename, categories, anchors, ordered navigation and typed related content. | [Base contract](decision-and-document-contracts.md), [catalog context](catalog-context-contracts.md) and [acceptance](catalog-context-acceptance.md). |
| Term | Exact vocabulary entry identity and optional exact owning Domain. | [Catalog context](catalog-context-contracts.md#vocabulary-ownership), [acceptance](catalog-context-acceptance.md). |
| Schema business declarations | Optional aggregate intent, identified property paths and exact entity/property relationships, distinct from type reuse and payload schemas. | [Contract](business-data-contracts.md), [acceptance](business-data-acceptance.md). |
| SystemGroup | Abstract groups with identified typed memberships, relationships, actors and descriptive scope. Domain membership can select groups and other supported resources. | [Contract](system-structure-contracts.md), [acceptance](system-structure-acceptance.md). |
| DesignGraph | Typed identified steps, transitions, entries, subflows and optional layout Document. FLOW and DIAGRAM profiles remain descriptive. | [Contract](design-topology-contracts.md), [acceptance](design-topology-acceptance.md). |
| Source control | Registrations, immutable supplied snapshots, explicit mappings/adoption, field ownership, overlays, guarded runs and durable publication/recovery. Source records are separate from native entity kinds. | [Contract](source-integration-contracts.md), [API](source-control-api.md), [acceptance](source-integration-acceptance.md). |

Shared native identity uses exact kind, namespace, slug and numeric version.
Contained selections additionally use the returned owner incarnation and local
identity required by their contract. Titles, names, list positions and source
version strings do not replace these selectors. See
[connection identity](connection-identity.md).

## Remaining contract boundaries

| Area | Existing representation | Remaining boundary |
| --- | --- | --- |
| Strategic membership | Domain project, Subdomain domain and context realizations are native references. [Domain-scoped listing](domain-scoped-listing.md) preserves exact strategic versions and considers every realization; ordinary entity scope remains namespace-derived. | Domain.members and SystemGroup.members retain authored structure separately from strategic realization and namespace scope. Their [native acceptance](system-structure-acceptance.md) passes in the [integrated candidate](eventcatalog-coverage.md#integrated-verification). Listing never infers membership, changes project-validation scope or grants authorization. |
| System and service relationships | Component members can select other Components and ExternalSystems. Both boundary kinds support [identified directed architectural declarations](system-relationship-contracts.md), exact subject selection and reference discovery; [acceptance](system-relationship-acceptance.md) separates executable coverage from runtime claims. | [Human interaction inspection](human-interaction-contracts.md) checks explicit Component UI-hosting occurrences and supplied slice tuples; [acceptance](human-interaction-acceptance.md) covers backend, connected clients and the authenticated Studio boundary. SystemGroup supplies a separate abstract grouping level; its membership does not turn a group into a deployable Component. Component containment remains Component-owned; ExternalSystem has no members field, so external-system-owned membership also remains outside current support. ExternalSystem hosting remains deferred. Labels establish no containment, message flow or runtime dependency. |
| Communication | API roles/providers/usages, Processor calls and Channel bindings to actual observations are supported. Native [communication intent](communication-intent-contracts.md) retains owner-local SEND/RECEIVE declarations for exact Specification messages and descriptive conditions; [acceptance](communication-intent-acceptance.md) links executable fixtures and their limits. | Executable predicates, typed behavioral binding and message-to-Event/Command equivalence remain deferred. Retained declarations do not establish executable paths. |
| Metadata and agents | Registered annotations include links, code repository/path/symbol/ref provenance, tags and lifecycle status. | [Agent/shared metadata](agent-metadata-contracts.md) and its [acceptance](agent-metadata-acceptance.md) cover Component agent declarations, lifecycle dates, draft notices, badges and typed resource groups. Known reference-bearing annotations participate in checked discovery; arbitrary annotation bytes do not become references or execution privileges. |
| Business data | Schema fields, nested shapes, schema type references and identity-derivation annotations are available. | The [business data contract](business-data-contracts.md) adds explicit identifier roles, entity/property selections, relationship labels and optional aggregate intent. Type reuse, field names, payload schema bytes and stream identity never imply those declarations. The remaining [acceptance](business-data-acceptance.md) review is tracked separately. |
| Design graphs | DesignGraph retains typed steps, transitions, branches, loops and subflows; Storyboards retain their own ordered slices and traces. | [Topology acceptance](design-topology-acceptance.md) passes in the [integrated candidate](eventcatalog-coverage.md#integrated-verification). No execution, diagram parser or renderer is inferred from retained topology, layout links or Document bytes. |
| Dependency explanations | References expose actual field paths; impact follows graph reachability; DataProduct inspection checks selected access. | These queries do not classify every runtime service dependency or recover relationships absent from native contracts. |

These boundaries are scoped design decisions, not implicit requirements to add
resource kinds. Supplied-bundle source reconciliation is implemented; remote
connectors, automatic synchronization, additional semantic format compilers,
portable selector rebinding and the WASM/WIT linter host remain separate work.

## Evidence boundaries

The linked acceptance references identify separate executable fixtures and
remaining requirements. The resource-specific fixtures use independent stores
and namespaces. The composed fixture below supplies an additional shared graph;
neither its existence nor separate passing tests prove every client workflow.

Backend service tests, authenticated transport tests, CLI/MCP tests, Studio
component tests and browser runs establish different boundaries. Browser
evidence must identify its backend and fixture; a fake gRPC backend cannot
establish native persistence or source publication. A native manifest roundtrip
in the same store does not establish portable migration of incarnation-bound
selectors into a new store.

## Composed graph

The [composed fixture](../../rsworkspace/crates/trogon-atlas-server/tests/connected_architecture_fixture.rs)
creates a registered namespace and retains the actual returned owner UIDs,
connection IDs, member IDs, port IDs and anchor IDs. Its logical identities use
version `1`; the generated namespace is reported by the live harness.

| Entry point | Connected declarations and checks |
| --- | --- |
| Component `receipt-service` | Exact membership of Processor `notifier`, ReadModel `receipt`, Specification `api` and DataProduct `receipts`. |
| AutomationSlice `observe` | Repeated observations of `receipt` have distinct identities. Channel `delivery` binds both; DataStore `warehouse` attaches to the same ReadModel. Reordering observations preserves their selectors. |
| Specification `api` | A response operation selects the returned Receipt message member mapped to `receipt`. Product output access selects that exact response, storage attachment and both channel observations. An undeclared provider remains undeclared. |
| Product `receipts` | Input/output ports retain identity. Declared lineage is reported separately from resolved access and data selections. |
| Person `maintainer` and Team `receipt-team` | Exact observation/member/port assignments and Team membership remain queryable. Assignment to one observation does not spread to its equal-endpoint sibling. |
| Decision `delivery-choice` and Document `delivery-note` | Accepted rationale, exact subjects, retained Markdown and a digest-pinned anchor remain connected through typed queries and reverse discovery. |
| Source registration `receipt-source` | A PARTIAL immutable bundle and explicit adoption own only the receipt title. Preview leaves native state unchanged; apply and replay preserve local documentation, all other owners and retained original bytes. |

The fixture asserts expected outgoing endpoint multiplicities, unique field
paths and matching incoming references. Native manifest export/reapply in the
same store preserves content, etags and returned identities. It does not assert
portable rebinding, all strategic-scope cases, every resource lifecycle case,
or the broader source capture matrix.

The ignored `serve_connected_architecture_fixture` test exposes that same
exercised graph over authenticated loopback gRPC and MCP for a bounded manual
run. See [connected acceptance](../how-to/verify-connected-architecture.md) for
CLI, MCP and Studio verification. Normal test execution does not start these
manual listeners.
