# How to ship a breaking proto change

Use this when `mise run proto:check-breaking` (the `Proto - lint /
breaking` CI job) reports `BREAKING:` findings and the break is intentional.
If it is not intentional, change the proto instead: reserve removed field
numbers and names, add a new field rather than retyping an old one, and keep
JSON names and enum value names stable. See
[wire compatibility](../explanation/wire-compatibility.md) for why the check
is strict.

## Run the check locally

From `atlas/`, with the baseline branch fetched (`mise.toml` pins buf):

```bash
git fetch origin main
mise install
TROGON_ATLAS_PROTO_BASELINE_REF=origin/main mise run proto:check-breaking
```

The command above uses the same baseline as CI. The local task defaults to
`main` when the variable is unset. A release tag is also a valid baseline.

## Decide what the break costs

For every finding, write down what stops working:

- Stored entities and `Any` annotation payloads that no longer decode, or
  decode into a different meaning.
- Manifests and agent prompts that spell a renamed field or enum value.
- CLI and MCP clients that send the old shape or call a removed service path.
- Studio, which loads the canonical proto tree at runtime.

Under the [development policy](../explanation/wire-compatibility.md#current-development-policy),
document how to recreate affected development data. If the change must
preserve stored data, ship the migration with or before it. See
[migrating legacy entity fields](migrate-legacy-entity-fields.md) for an
example of a targeted repair.

## Acknowledge each finding

1. Copy every `BREAKING:` line the check printed into
   `rsworkspace/crates/trogon-atlas-proto/acknowledged-breaking-changes.txt`, without the
   `BREAKING: ` prefix. One finding per line, verbatim; the check matches<!-- markdownlint-disable-line MD038 -->
   lines exactly, so an unrelated later break is never covered by accident.
2. Raise `CONTRACT_REVISION` in `rsworkspace/crates/trogon-atlas-proto/src/lib.rs`.
3. Raise `MIN_CLIENT_CONTRACT_REVISION` to the new revision when older
   clients would send requests the new server misreads, and
   `MIN_SERVER_CONTRACT_REVISION` when the new clients would misread an older
   server. Clients and servers on the wrong side then refuse to mutate with a
   message naming which one to upgrade, instead of corrupting data.
4. Run `mise run proto:generate` and commit the regenerated `src/gen/`
   directories. CI fails when they are out of date with the protos.
5. Rerun the check. Acknowledged findings print as `acknowledged:` and the
   script exits zero.

In the pull request description, state why the break is necessary and which
of the costs above apply. The diff to the acknowledgement file is what
reviewers approve.

## Switch a development environment to revision 35

The [package split](../explanation/wire-compatibility.md#revision-35-cutover)
changes service paths, manifests and embedded type URLs. Old snapshots and
operation records are unsupported on the new store.

1. Stop writers using the old service. Keep their store and any backups
   separate so you can still inspect them with the original binaries.
1. Build the server, CLI and Studio from the same revision. The server
   hosts MCP. Point Studio at `proto/trogonatlas/api/v1alpha1/service.proto`
   and keep the entire proto tree available for imports.
1. Start the server against a fresh, isolated store. Never edit the
   `_schema` marker to admit a previous layout.
1. Call `trogonatlas.api.v1alpha1.AtlasService/GetServerInfo`. For the
   revision 35 build, expect `schema_version` to be `trogonatlas.api.v1alpha1`
   and both advertised revision values to be 35.
1. Seed from current manifests using the
   [API group for each kind](../explanation/wire-compatibility.md#manifest-api-groups).
   Check each embedded `@type` against its owning package. A Schema uses
   `type.googleapis.com/trogonatlas.schema.v1alpha1.Schema`, while an
   InvariantAnnotation keeps its Event Modeling type URL.
1. Read back a Team and an Event with a schema and check their metadata in
   Studio. Run `trogon-atlas diff -f <directory>` against the seeded
   environment for each manifest directory. Resolve any drift before
   enabling additional writers.

With Docker and debug builds of the CLI and server available, run
`mise run manifests:verify -- bootstrap` to rehearse the checked-in
manifests on a separate temporary store.

## Clean up after merge

Once the change is on the baseline, the check prints each of its lines as a
`stale acknowledgement`. Delete those lines in the next pull request that
touches the protos, so the file only ever lists breaks still in flight.
