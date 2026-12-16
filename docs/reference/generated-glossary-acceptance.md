# Generated glossary acceptance

This reference maps the [native contract](generated-glossary-contracts.md) to
executable checks. The [delivery coverage](generated-glossary-gaps.md) retains
the original gap identifiers. Local controlled acceptance establishes the
tested native behavior; hosted CI, deployed operation and domain-expert
evaluation require their own receipts.

## Fulfillment pilot rehearsal

A native server loaded the checked-in Acme, Storefront and Fulfillment
manifests. The Fulfillment storyboard returned its authored slice order.
The queue referenced Storefront's exact paid event and both owners exposed
`order_id`. Neither owner had an incoming Term binding or an embodied Term.
The internal published glossary selection for those two namespaces was empty.
The scoped model content stayed stable during the reads.

Separate scenario walks traced the placed order through payment capture and a
seeded queue row through delivery tracking. A walk seeded only with the paid
event produced no queue row. The [domain pilot](../explanation/information-hierarchy-roadmap.md#domain-review-pilot)
records the modeled meaning, the upstream projection boundary and the absence
of a joint owner decision. The connected MCP test below exercises retrieval
with a controlled reviewed Term.

## Executable assertion map

| Surface | Maintained checks | Assertions |
| --- | --- | --- |
| Core | [glossary tests](../../rsworkspace/crates/trogon-atlas-core/tests/glossary.rs) | Generated-entry admission, exact source bytes/UID, canonical candidate identity for built-in and tenant metadata, refusal of unrepresentable metadata, review binding, independent policy and term-use periods, identifier and whitespace-normalized phrase matching, reference traversal, scoped comparison and bounded UTF-8 usage findings. |
| Storyboard vocabulary | [connected MCP procedure](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_mcp_integration.rs) | A Reader follows a cross-context source event, preserves a repeated slice, follows a second incoming-reference page, and reads a published Term with a current field pin. Its title differs from the field name. |
| Term property bindings | [core binding tests](../../rsworkspace/crates/trogon-atlas-core/tests/term_properties.rs), [validation rules](../../rsworkspace/crates/trogon-atlas-server/src/validation.rs), [impact classification](../../rsworkspace/crates/trogon-atlas-server/tests/impact_classification.rs), [connected MCP test](../../rsworkspace/crates/trogon-atlas-mcp/tests/term_property_bindings_mcp_integration.rs) | Owner incarnation and field-shape pinning through nested and repeated paths, shape digests that ignore documentation, same-context and uniqueness refusal, reference discovery and retargeting, candidate digest binding, current, drifted, unresolvable and invalid findings, bound-field impact, read-only preparation over HTTP MCP and refusal of another incarnation. |
| Backend | [main fixture](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_backend.rs) | Current accepted version selection, draft isolation, ordinary-write and Agent review refusal, source incarnation, selected-source refresh and pre-mutation reply limits. |
| Backend boundaries | [boundary fixture](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_boundaries_backend.rs) | Atomic forged-review refusal, accepted immutability, preview, audience families, stale etags/page tokens, restricted visibility, safe deletion, branch landing, tenant metadata preview and acceptance, descriptor retention through retirement, descriptor-change admission races, source recreation and shared traversal budgets. |
| Lifecycle, policy and refresh | [lifecycle acceptance](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_lifecycle_acceptance.rs) | Explicit rejection, retirement after changed/deleted evidence or a deleted replacement target, safe deletion and incoming-reference protection, self/missing/cyclic replacement refusal, and exact preservation of expert corrections and publication after failed or partial refresh. |
| Missing evidence | [missing-evidence budget](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_missing_evidence_budget.rs) | Missing-source lookups count toward the shared traversal budget, including exact-limit success and overflow refusal. |
| Lean backend reads and code checks | [backend acceptance](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_lean_and_code_backend.rs) | Published pointer selection, exact compact definitions, omitted inspection payload, payload reduction, large-record projection, provenance/freshness revisions, authorization, pagination, identifier matching and reviewed term-use periods. |
| Model vocabulary | [core glossary tests](../../rsworkspace/crates/trogon-atlas-core/tests/glossary.rs), [backend acceptance](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_lean_and_code_backend.rs), [connected MCP test](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_mcp_integration.rs) | Context and date boundaries, exact field locations and UTF-8 spans, deterministic slice and model ordering, repeated storyboard slices, revision pinning, Reader access and unchanged validation findings after accepting a prohibited term. |
| CLI | [connected CLI tests](../../rsworkspace/crates/trogon-atlas-cli/tests/glossary_cli_integration.rs) | Native manifest/source roundtrip, review, published index, exact retrieval, comparison, usage and refresh, malformed-request exit and exact supplied code bytes. |
| History and export | [CLI history acceptance](../../rsworkspace/crates/trogon-atlas-cli/tests/glossary_history_cli_integration.rs) | Correction/review history through authenticated gRPC, native CLI export, unchanged reapply, exact source retention and refusal to replay review authority into a new incarnation. |
| Lean CLI and MCP consumption | [connected client acceptance](../../rsworkspace/crates/trogon-atlas-cli/tests/glossary_lean_readers_cli_mcp_integration.rs) | CLI and authenticated HTTP MCP pointers, exact compact definitions, reduced payload, branch forwarding, strict request refusal, code identifier spans, temporal boundaries and Reader nonmutation. |
| Customer wording | [connected CLI acceptance](../../rsworkspace/crates/trogon-atlas-cli/tests/glossary_customer_language_cli_integration.rs) | Retained customer policy, source-only starting corpus, explicit review, Booking allowed internally and prohibited in customer UI copy, exact Pickup slot replacement, UTF-8 span and successful recheck without changing internal meaning. |
| Client receipt preparation | [transport regression](../../rsworkspace/crates/trogon-atlas-client/tests/glossary_transport.rs) | Descriptor and exact-candidate preparation fail before review submission, including concurrent type registration; successful baseline and branch preview/apply receipts render without later discovery calls. |
| MCP | [connected MCP test](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_mcp_integration.rs) | Real HTTP MCP authoring, NEEDS_CHANGES correction, stale receipt, explicit acceptance, compact retrieval, scoped policy, tenant metadata receipts and lean reads in baseline and branch, context comparison and changed-source refresh. Reader discovery excludes review mutation. |
| MCP discovery | [scope tests](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_scope_mcp_integration.rs), [prompt test](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_prompt.rs), [lean reader metadata](../../rsworkspace/crates/trogon-atlas-mcp/tests/glossary_lean_reader_metadata.rs) | Namespace-filtered search, opt-in latest versions, lean tool profiles and read annotations, and discoverable source/review/refresh procedure. |
| Studio | [page tests](../../tsworkspace/webapps/studio/src/components/GlossaryPage.test.tsx), [HTTP tests](../../tsworkspace/webapps/studio/src/lib/glossary-api.test.ts), [bridge tests](../../tsworkspace/webapps/studio/server/glossary-bridge.test.mjs) | Explicit context, exact identity, stale-request isolation, independent comparison audiences in the same or different contexts, separate permitted-use/rule dates, source status distinct from review, modeled-usage substitution refusal, branch forwarding and correction handoff. Field binding inspection preserves the recorded path, checks the returned owner incarnation and displays unavailable health when the reported pin differs. |
| Authenticated browser | [native Playwright test](../../tsworkspace/webapps/studio/e2e/glossary.native.spec.ts) | Real Rust/NATS, bridge and Chromium cover anonymous refusal, read-only access, exact published/draft/source/usage inspection, term-use dates, same-context audience comparison, published-only filtering and credential-free correction context. A reviewed Term shows field drift and opens the exact Schema owner. Alternate-label discovery finds the published entry, and a broader-Term link opens its pinned version. |

Core and transport bounds are described in the contract. Limit tests assert
explicit refusal rather than silent truncation or an unchecked clean result.
The browser's controlled User review is a fixture assertion, not a claim of
physical human review or subject-matter expertise.

## Running the checks

From the repository root, using the configured toolchain:

```sh
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-core --test integration -- glossary:: term_properties::
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-server --lib term_property_tests
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-server --test integration impact_classification::
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-server --test integration -- glossary_backend:: glossary_boundaries_backend:: glossary_lifecycle_acceptance:: glossary_missing_evidence_budget:: glossary_lean_and_code_backend::
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-cli --test integration -- glossary_cli_integration:: glossary_history_cli_integration:: glossary_lean_readers_cli_mcp_integration:: glossary_customer_language_cli_integration::
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-mcp --test integration -- glossary_mcp_integration:: term_property_bindings_mcp_integration:: glossary_scope_mcp_integration:: glossary_prompt:: glossary_lean_reader_metadata::
mise exec -- cargo test --manifest-path rsworkspace/Cargo.toml -p trogon-atlas-client --lib manifest_schema::tests::committed_schema_file_matches_generator
```

The ignored `glossary_native_fixture` keeps a backend alive for controlled browser
and independent-agent runs. Ordinary test execution intentionally skips that
fixture; the native Playwright test invokes it explicitly.

From `tsworkspace`, run the focused Studio checks:

```sh
mise exec -- pnpm --filter trogon-atlas-studio exec vitest run src/components/GlossaryPage.test.tsx src/components/OverviewPage.test.tsx src/lib/glossary-api.test.ts server/glossary-bridge.test.mjs src/App.test.tsx
mise exec -- pnpm --filter trogon-atlas-studio run typecheck
```

For the native browser run, create a fresh evidence directory below the repository
`.trogonai/` directory. Set `ATLAS_NATIVE_EVIDENCE_DIR` to that absolute path and
`ATLAS_GLOSSARY_FIXTURE_TOKEN` to the `reader` principal token defined in the
[backend fixture](../../rsworkspace/crates/trogon-atlas-server/tests/glossary_backend.rs)
through the child environment. Do not print or persist the credential. From
`tsworkspace/webapps/studio`:

```sh
mise exec -- pnpm exec playwright test --config playwright.native.config.ts e2e/glossary.native.spec.ts
```

The harness retains assertion results, exact API responses, source revision,
browser errors and child cleanup status. Do not overwrite an earlier run's
receipt directory. A browser response does not replace a backend mutation or
history receipt.

## Connected agent procedure evidence

The controlled source corpus was applied through the real CLI. An authoring
agent inspected pinned material, proposed contextual Terms and retained a run
Document. Generated entries began as DRAFT with current evidence and an empty
published selection. Blank-definition and unsupported-quote writes refused.

A synthetic User then recorded explicit guarded acceptance. A separate Reader
agent started with a compact index and selectively fetched exact Parcel and
readiness definitions. It did not read the extraction plan or fetch the entire
source corpus. It preserved these meanings:

| Exact entry | Audience | Retrieved meaning |
| --- | --- | --- |
| `glossary-fulfillment/parcel@1` | internal | A shipment handled by fulfillment. |
| `glossary-customer/parcel@1` | customer | A package a customer can track. |
| `glossary-fulfillment/ready-to-ship@1` | internal | Accepted payment and completed packing are required. |
| `glossary-customer/ready-to-ship@1` | customer | The package awaits handoff to a carrier. |
| `glossary-fulfillment/ready-to-ship-code@1` | code | The predicate requires both `payment_accepted` and `packing_complete`. |

All selected entries were published with current source evidence. Recorded
review reasons explicitly identified synthetic protocol acceptance. The code
definition supports the internal readiness conditions in this supplied snapshot;
the customer status remains a separate meaning. A lexical difference alone does
not establish a domain conflict.

## Measurements and receipt limits

The independent Reader's successful local run returned an index of eight entries
in 3,587 stdout UTF-8 bytes and about 0.063 seconds. Selective exact retrieval of
the five needed definitions used 9,997 bytes in about 0.313 seconds in total.
These historical measurements used the inspection index and full-entry lookup.
They do not measure the newer lean pointer/definition projections. Maintained
lean-reader tests compare the projections with inspection payloads on identical
entries. Byte reduction is a payload assertion; these are not production
latency guarantees or model-token counts.

The connected lean-reader fixture returned the same compact JSON sizes through
CLI and HTTP MCP: 795 UTF-8 bytes for the inspection index versus 435 for
pointers, and 11,582 bytes for a full Term versus 760 for its compact definition.
These measurements serialize the parsed result objects without transport
framing. They establish reduction for that controlled fixture, not a general
compression ratio or tokenizer-specific saving.

An earlier consumer attempt used an incorrect request shape and then encountered
an expired fixture. Both failures were retained. The successful run reconstructed
fresh source and Term incarnations, obtained new synthetic review decisions and
used fresh Reader requests. Historical review UIDs and etags were not copied.

Private run receipts retain commands, exits, hashes, exact revisions and
before/after content. Product documentation names maintained checks rather than
embedding credentials or machine-specific receipts. Source traceability,
authenticated review authority and domain truth remain separate assertions.

## Deployment evaluation

The native implementation provides the tools for these evaluations. Record
deployment-specific results before adopting a generated glossary for that use:

| Evaluation | Required evidence |
| --- | --- |
| Domain quality | Use a representative authorized corpus with named domain experts. Retain corrected and rejected definitions, conflicting passages, unresolved meanings, missed specialized vocabulary and separate organizational, code and customer interpretations. Record actual review decisions through authenticated User operations. |
| Consumption and scale | Name the consuming model and tokenizer revision when measuring token cost. Record compact-index and selective-definition tokens, request counts and latency, source/output limits, and Studio paging and keyboard navigation over representative context sizes. Keep these results alongside exact input revisions and environment details. |

The controlled synthetic review and local byte measurements above remain useful
regression receipts; each deployment supplies its own expert and scale evidence.
