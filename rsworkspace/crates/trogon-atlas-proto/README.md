# trogon-atlas-proto

This crate provides Rust bindings and reflection metadata for
`trogonatlas.api.v1alpha1.AtlasService` and
`trogonatlas.api.adr.v1alpha1.DecisionLogService`. The crate root exports
the Atlas client, server and domain types. Use the `decision_log` module
for the decision log API. The
[package ownership guide](../../../docs/explanation/wire-compatibility.md#protobuf-package-ownership)
explains how the Entity union, shared references and domain payloads fit together.

The Rust and TypeScript workspaces share the schema in `proto/`.
`mise run proto:generate` regenerates the Rust bindings in `src/gen/` with
Buf. Commit those bindings together with the schema so CI can check them.
Cargo generates the reflection descriptor in `OUT_DIR` from `proto/`, including
the dependencies pinned by `buf.lock`. Run Cargo through
`mise exec -- cargo <command>` so the pinned Buf version is available. The
descriptor is embedded in the compiled artifact and is not tracked in Git.

## Contents

- `../../../proto/trogonatlas/` holds the canonical schema. Edit it, then run
  `mise run proto:generate` and commit `src/gen/`.
- `src/lib.rs`: re-exports the `tonic`-generated types, and the
  schema-derived helpers `EntityKey`, `IdKey`, and the `canonical` module
  (`id_string`, `kind_short`, `parse_kind`, `field_types_compatible`,
  `ALL_KINDS`).
- `FILE_DESCRIPTOR_SET`: the encoded file descriptor set, embedded for
  any tool that needs proto reflection (the MCP adapter uses this for
  JSON ⇆ binpb transcoding).

## Notes

- Package names (`trogonatlas.<area>.v1alpha1`) are the wire identity downstream
  tools encode into type URLs and gRPC paths. Moving a message between packages
  changes its type URL.
- `EntityKey` (kind + namespace + slug + version) and `IdKey`
  (namespace + slug + version) are the two newtype keys used by every
  graph/validation pass in `trogon-atlas-core` and `trogon-atlas-server`.
  Always go through them instead of building bare tuples.
- When adding an entity kind, update `identity.EntityKind`, the `model.Entity`
  union, `canonical::kind_short` and `canonical::ALL_KINDS`. Check the
  descriptor tests and callers that match on the union.
