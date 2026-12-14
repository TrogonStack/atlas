# The information hierarchy

Information products are often described as a stack of layers: a
controlled vocabulary at the bottom (taxonomy), a semantic model above it
(ontology), linked facts above that (knowledge graph), and governance over
all of it (guardrails). This page groups Atlas concepts into those layers so
the grouping stays visible as Atlas grows, and records where Atlas
deliberately departs from the usual shape. The
[information hierarchy roadmap](information-hierarchy-roadmap.md) documents
these links and the paid-order handoff used to exercise them.

## Event Modeling stays the spine

Atlas does not add a parallel semantic system beside the Event Model. Every
layer below attaches to slices, storyboards and the entities they reference.
A Term is anchored to the events, commands and read models that embody it. A
bounded context is the namespace those entities live in. Guardrails act on
writes to the same graph.

Keeping one spine matters because a second model of the same business would
drift from the first. See the [Event Modeling principle](principles/event-modeling.md)
and the [layered information principle](principles/layered-information.md).

## Taxonomy: the controlled vocabulary

The vocabulary layer answers "what does this word mean here, and may we use
it?".

| Concept | What it carries | Where it lives |
| ------- | --------------- | -------------- |
| `Term` | The word (slug), its label (`title`), definition (`doc`), short `summary`, the entities that embody it (`embodied_by`), exact field bindings (`properties`), the owning `Domain`, and the Term it supersedes | [strategic.proto](../../proto/trogonatlas/strategic/v1alpha1/strategic.proto) |
| `GlossaryEntry` on a Term | Source evidence, audience, usage policy (allowed, deprecated, prohibited) with a preferred Term and rationale, usage period, next review date, and the review record | [glossary.proto](../../proto/trogonatlas/strategic/v1alpha1/glossary.proto) |
| `Ambiguity` | A ruling over Terms that collide: a homonym (same word, different meanings) or a synonym (different words, same meaning), ruled deliberate, rename or merge | [strategic.proto](../../proto/trogonatlas/strategic/v1alpha1/strategic.proto) |
| Glossary RPCs | Listing, lookup, source inspection, User review, comparison, usage checks on supplied text and model scopes, and refresh inspection | [Generated glossary contracts](../reference/generated-glossary-contracts.md) |

A Term can carry alternate labels for discovering the same meaning inside
its context. A separate Term can have its own usage policy and preferred
replacement. An `Ambiguity` with the synonym kind records a ruling when
meanings overlap across Terms. A Term can also point to a broader Term for
navigation within its context. Each keeps its own definition and review.

**Departure: the vocabulary is scoped to a bounded context.** A Term's
namespace is its bounded context, so the same word can mean different things
in different contexts without either being wrong. There is no
enterprise-wide vocabulary. Where contexts collide, an `Ambiguity` records
the ruling, and its Term references are a legal cross-namespace link.

## Ontology: the semantic model

The semantic layer answers "what kinds of things exist, how may they relate,
and what must hold?".

| Concept | What it carries | Where it lives |
| ------- | --------------- | -------------- |
| Entity kinds | Event, Command, ReadModel, UI, Processor, Persona, Swimlane, Screen and the architecture resources | [entity.proto](../../proto/trogonatlas/model/v1alpha1/entity.proto) |
| Slice grammar | Command, read model, automation and UI slices, and the edges each slice kind may draw | [slices.proto](../../proto/trogonatlas/eventmodel/v1alpha1/slices.proto), [edges.proto](../../proto/trogonatlas/eventmodel/v1alpha1/edges.proto) |
| `Schema` | Typed fields, aggregate-root intent, business identifiers and property relationships | [Business data contracts](../reference/business-data-contracts.md) |
| `TypeLibrary` | Shapes owned by code, referenced by type identity instead of copied fields | [Register a type library](../how-to/register-a-type-library.md) |
| Scenarios | Given, when, then examples that state the rules a slice must honor | [scenarios.proto](../../proto/trogonatlas/eventmodel/v1alpha1/scenarios.proto), [Walk scenarios](../how-to/walk-scenarios.md) |
| Strategic design | `Domain`, `Subdomain` with its classification, `BoundedContext` with the subdomains it realizes and its declared relationships, checked against the context map derived from event seams | [strategic.proto](../../proto/trogonatlas/strategic/v1alpha1/strategic.proto) |
| Behavioral annotations | How a UI responds to a failure, why consumers share a read model, and which invariants an Event Model enforces | [Event Modeling annotations](../../proto/trogonatlas/eventmodel/v1alpha1/annotations.proto) |
| Field annotations | How a field gets its value, whether it contains personal data, and which value domain it shares with other fields | [Schema annotations](../../proto/trogonatlas/schema/v1alpha1/annotations.proto) |
| Derived analysis | Data-flow inference and impact classification | [analysis.proto](../../proto/trogonatlas/api/v1alpha1/analysis.proto), [impact_classification.proto](../../proto/trogonatlas/api/v1alpha1/impact_classification.proto) |

**Departure: no class hierarchy and no axiom engine.** Atlas does not model
OWL-style classes, subclass inheritance or a reasoner. The slice grammar is
the class system, validation rules are the axioms, and scenarios are the
business rules. What a reasoner would infer, Atlas derives as analysis that
can always be rerun, rather than storing as declared facts. Shapes are typed
by code, not inferred from examples.

## Knowledge graph: the linked facts

The graph layer answers "what is connected to what, and what breaks if this
changes?".

| Concept | What it carries | Where it lives |
| ------- | --------------- | -------------- |
| Flat keyspace | Every entity identified by namespace, slug and version | [id.proto](../../proto/trogonatlas/type/v1alpha1/id.proto), [identity.proto](../../proto/trogonatlas/identity/v1alpha1/identity.proto) |
| Typed references | Each reference names its field path and target kind, with persisted connection identity on explicit edges | [Connection identity](../reference/connection-identity.md) |
| Reverse index and traversal | Incoming and outgoing references, impact, impact classification, retargeting and subgraph extraction | [graph.proto](../../proto/trogonatlas/graph/v1alpha1/graph.proto), [Assess change impact](../how-to/assess-change-impact.md) |
| Projections and search | Whole-model projections and entity search | [projections.proto](../../proto/trogonatlas/api/v1alpha1/projections.proto) |
| Storyboards | Ordered journeys through slices, preserving repeated occurrences | [storyboards.proto](../../proto/trogonatlas/eventmodel/v1alpha1/storyboards.proto) |
| Overlays | Trackers and reliability overlays that point at the graph without becoming part of a slice | [Reliability overlays](reliability-overlays.md) |

Bounded contexts meet at a small set of legal cross-namespace references.
Validation rejects any other cross-namespace structural reference. The
legal set today:

- A `ReadModel` can name upstream events in `source_events`. A `ReadModelSlice` can also name them as projection inputs in its own `source_events`.
- An `AutomationSlice` dispatches a command to another context through `emitted_command`.
- Storyboard boundaries: outcome events, outcome UI and entry references.
- Strategic mapping: a bounded context's `realizes` and `relationships`.
- Screen composition: a UI's screen `slot`.
- Vocabulary rulings: an `Ambiguity`'s `terms`.
- External boundaries: a read model's external source `system` and a processor's outbound `calls`.
- Curations and overlays: event models, trackers and reliability overlays.

The design decision log in [entity.proto](../../proto/trogonatlas/model/v1alpha1/entity.proto)
records these classes in the order they were adopted, so its ordinal wording
reflects the time of each decision. The validator is the authoritative list.

**Departure: model facts, not production records.** The graph holds the
model of the business, its decisions and its evidence. It does not hold
customer records, orders or other production data.

## Guardrails: governance

The governance layer answers "who may change what, under which checks, and
how do we know it held?".

| Concept | What it carries | Where it lives |
| ------- | --------------- | -------------- |
| Authorization | Role, namespace scope and ownership, each checked independently | [Authorization design](authorization.md) |
| Entity protection | Published entities guarded against change until protection is lifted | [Entity protection](entity-protection.md) |
| Branches and changesets | Isolated drafts and reviewable batches of writes | [Branching](branching.md), [Changesets](changesets.md) |
| Concurrency | `if_match` revision tokens, stale-plan refusals and single-writer fencing | [Stale plans](stale-plans.md), [Single-writer fencing](single-writer.md) |
| Validation | Structural and semantic findings over the model | [Validation coverage](validation-coverage.md) |
| Invariant gates | Owner-declared rules that refuse a write when it introduces forbidden findings | [Invariant gates](invariant-gates.md) |
| Glossary review | Term review restricted to authenticated User principals, invalidated when the reviewed content changes | [Generated glossary contracts](../reference/generated-glossary-contracts.md#candidate-meaning-and-review-authority) |
| Evidence and export | Backing evidence, snapshot identity and attested export | [Backing evidence](backing-evidence.md), [Snapshot identity](snapshot-identity.md), [Attested export](attested-export.md) |

**Departure: no policy language.** Atlas has no general policy DSL. Policy
is expressed as specific built-in validation rules, and owners make a rule
binding by forbidding its findings through an invariant gate. A new policy
rule must run in the model validation pass, because that is the pass gates
compare before and after each write.

## How the layers link

The value of the stack is in the links between layers, not in each layer
alone.

| From | To | Link |
| ---- | -- | ---- |
| Taxonomy | Knowledge graph | `Term.embodied_by` points at the entities that carry the meaning |
| Taxonomy | Ontology | `Term.properties` binds a reviewed meaning to a field on an exact owner |
| Taxonomy | Ontology | `Term.owning_domain` ties vocabulary to the strategic model |
| Taxonomy | Taxonomy within a context | `Term.broader_term` points to the exact version of a broader concept |
| Taxonomy | Taxonomy across contexts | `Ambiguity.terms` rules on collisions between contexts |
| Ontology | Knowledge graph | Every entity kind and slice edge is a typed reference in the graph |
| Guardrails | Every layer | Authorization, protection, validation and gates apply to every write, including glossary writes |

The [storyboard vocabulary procedure](../../rsworkspace/crates/trogon-atlas-mcp/prompts/read-storyboard-vocabulary.md)
traces the declared links back to reviewed Terms. The
[paid-order pilot](information-hierarchy-roadmap.md#domain-review-pilot)
records how far those links can establish the meaning of an order identifier.
