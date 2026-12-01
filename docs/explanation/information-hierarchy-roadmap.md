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

- [ ] Have a Fulfillment reviewer walk a paid-order handoff with the person
  responsible for the Storefront event. Record which meanings they confirm,
  which fields lack a binding, and where the procedure gives an incomplete
  answer. Obtain an actual review decision before using it as evidence of
  business meaning.

Rehearse with the [Fulfillment storyboard](../../examples/manifests/acme-fulfillment/storyboard.yaml).
Its [queue](../../examples/manifests/acme-fulfillment/read-model.yaml) names
Storefront's [paid order event](../../examples/manifests/acme-storefront/event.yaml).
Trace `order_id` from the paid event into the queue and inspect each
context's vocabulary. An absent Term is a useful pilot result. Record the
exact storyboard, scope, repeated occurrences, Term versions, field paths,
health and reviewer corrections. The connected [MCP test](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_mcp_integration.rs)
exercises the procedure with controlled data and a fixture review.

## Alternate labels (demand-gated)

- [ ] Record other labels for the same meaning in the same context directly
  on the Term, for discovery only.

A label that needs its own usage policy, or that belongs to another context,
stays a separate Term linked by a synonym `Ambiguity`.

## Broader terms (demand-gated)

- [ ] Let a Term name a broader Term in the same context, for navigation
  only, with cycles rejected and nothing inherited.

## Policy as specific rules

- [ ] Add one specific built-in validation rule per real governance failure,
  observe it as a warning, then let the owner forbid it through an invariant
  gate.

Rules must run in the model validation pass so gates can compare them before
and after each write.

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
