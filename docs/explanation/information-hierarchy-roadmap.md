# Information hierarchy roadmap

[Atlas's information hierarchy](information-hierarchy.md) connects reviewed
language, code-owned shapes, the graph and write governance. A glossary review
records a decision about a Term version. Its binding health answers a separate
question about each field as it exists on the selected branch today.

## Field bindings and governance

Bind a Term to the exact Schema, Event, Command, ReadModel or Swimlane state
in its bounded context. The binding pins the owner incarnation and identifies
the field by its full property path. The preparation helper also pins the
Atlas field shape by default. A writer can propose a binding. Accepting the
Term requires an authorized User and a current shape pin for every binding.
The digest covers the Atlas field representation. For example, native
protobuf int32 and int64 both project to Atlas Int.

Exact glossary reads and Studio show binding health alongside the review.
A confirmed shape change warrants reviewing the meaning. A correction to an
accepted definition or binding gets a new Term version. Use model validation
for the model's own Terms and project validation for scoped Terms outside
models. An owner can forbid newly introduced invalid bindings in a model
gate. Confirmed drift has its own warning code, so an unevaluable field
can be handled separately. See the [binding contract](../reference/generated-glossary-contracts.md#term-property-bindings).

## Find language in a storyboard

Use the [read-storyboard-vocabulary MCP prompt](../../rsworkspace/crates/trogon-atlas-mcp/prompts/read-storyboard-vocabulary.md)
to follow each slice occurrence, find Terms pointing back at its entities
and fields, and read their definitions and current binding health. It records
the visible scope and snapshot observations across the composed reads. A
dedicated snapshot-bound RPC is warranted if those reads prove too costly
or cannot provide the consistency a consumer needs.

Use the glossary usage check to find deprecated or prohibited wording in
model slugs, titles and field names. Choose the contexts, audience and date
explicitly. Keep this date-sensitive check in analysis, since an invariant
compares findings before and after a write.

## Domain review pilot

In the [fictional Acme model](../../examples/manifests/README.md), `order_id`
identifies the **placed order** through payment capture, dispatch and delivery
tracking. Storefront's `captured` scenario starts with `order.placed@1`
and emits `order.paid@1` after `capture-payment@1`. The paid event carries
a UUID `order_id`, separate buyer and seller IDs, and the capture time.
Fulfillment's queue names that exact event as its source and uses
`order_id` as its sole row key. Both contexts use the stream ID pattern
`order-{order_id}`. The handoff models neither shipment splits nor duplicate
deliveries. See the [payment scenario](../../examples/manifests/acme-storefront/command-slice.yaml),
[event fields](../../examples/manifests/acme-storefront/event.yaml) and
[queue and tracking keys](../../examples/manifests/acme-fulfillment/read-model.yaml).

The [storyboard](../../examples/manifests/acme-fulfillment/storyboard.yaml)
`acme-fulfillment/fulfillment-flow@1` opens with the carrier worker and a
populated queue. Its authored slices, all at version 1, are
`mark-fulfilled-auto`, `mark-fulfilled-slice`, `order-status-fulfilled-rms`
and `order-tracking-ui-slice`, in that order. Each occurs once.
The outcome is `order.fulfilled@1`.

On an isolated baseline, a scenario walk starting from a placed order
reached payment capture. Starting from a queue row, a second walk emitted
`order.fulfilled@1` and retained the row's order, buyer and seller IDs in
the tracking view. Given only the paid event, the walker left the queue
empty (`WALK_READ_MODEL_MISMATCH`). The queue declares an upstream
subscription. The storyboard begins after that projection, so its field
inference starts at the queue. It matches `order_id` by name and field kind
through the command, event and tracking view.

The reference walk began and ended on the same complete snapshot. It found
no Term references on the paid event or queue and no published internal
Terms in `acme-storefront` or `acme-fulfillment`. Both `order_id` fields
are unbound, so neither has a Term version, field-binding health or review
decision to report. In the [maintainer discussion](https://github.com/TrogonStack/atlas/pull/224#discussion_r4352673740),
`yordis` confirmed that Storefront projections precede the storyboard.
The example identifies neither a Storefront event owner nor a Fulfillment
reviewer who approved the two fields as equivalent. No owner exception or
correction was recorded. The same-order interpretation comes from the model.

## Alternate labels

Use a Term's `alternateLabels` for other names for the same meaning in its
context. The glossary list and pointer reads match the title or an alternate
label exactly within the selected audience and publication scope. Usage checks
continue to use the Term's own wording. When a label needs its own policy or
belongs to another context, model a separate Term and record the synonym
ruling in an `Ambiguity`. See [glossary discovery](../how-to/generate-and-maintain-a-glossary.md#find-a-term-by-another-name).

## Broader terms

A Term can point to a single broader Term version in its own context.
Follow the link from the definition or use incoming references to find
narrower Terms. Each Term retains its own definition, policy, bindings and
review. Atlas rejects loops in this navigation path. See the
[glossary contract](../reference/generated-glossary-contracts.md#alternate-labels-and-broader-terms).

## Policy as specific rules

When a type-library update changes a field shape under a reviewed binding,
model validation reports `TERM_PROPERTY_STALE`. A model owner can promote
that warning to a gate. Both preview and apply then reject a write that
introduces the finding. A wire-compatible correction passes the same gate.
See the [field-drift scenario](validation-coverage.md#observe-field-drift-before-enforcing-it).

## Not planned

These would add a second semantic system beside the Event Model, or have no
consumer yet:

- RDF, OWL, a triple store or a reasoner.
- An enterprise-wide vocabulary that overrides bounded contexts.
- Declared field-to-field flow on slices. Data flow stays inferred.
- Subclass relationships between Schemas.
- A separate cross-context concept-mapping entity. `Ambiguity` already
  records cross-context rulings.
- Data classification beyond personal data.
- A mandatory Term for every model element.
