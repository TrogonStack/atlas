# Documentation

Start with the [Atlas principles](explanation/principles/README.md) for the
shared direction behind the product, its modeling language, and its codebase.

## Tutorials

Learn by doing:

- [Run Atlas locally with Docker Compose](tutorials/run-atlas-locally.md)

## How-to guides

Solve a specific problem:

- [Assess the blast radius of a change](how-to/assess-change-impact.md)
- [Authenticate Atlas callers through an OIDC gateway](how-to/use-oidc-with-a-gateway.md)
- [Check code against the model](how-to/check-code-drift.md)
- [Comment on a pull request with Atlas artifacts](how-to/comment-on-pr-artifacts.md)
- [Connect an MCP client](how-to/connect-an-mcp-client.md)
- [Declare an SLO](how-to/declare-an-slo.md)
- [Draft and land a new entity version](how-to/draft-then-land.md)
- [Explore standard vocabularies for a domain](how-to/explore-standard-vocabularies.md)
- [Export and verify an attested model](how-to/export-and-verify-an-attested-model.md)
- [Generate and maintain a glossary](how-to/generate-and-maintain-a-glossary.md)
- [Generate decision record files from Atlas](how-to/generate-decision-record-files.md)
- [Approve decision records by merging a pull request](how-to/approve-decision-records-by-merging.md)
- [Issue an API key to a client](how-to/issue-an-api-key.md)
- [Upload and retrieve artifacts](how-to/manage-artifacts.md)
- [Sign attested bundles](how-to/sign-attested-bundles.md)
- [Migrate legacy entity fields into `schema`](how-to/migrate-legacy-entity-fields.md)
- [Model a multi-step workflow](how-to/model-a-multi-step-workflow.md)
- [Model runtime code as an Event Model](how-to/model-runtime-code-as-an-event-model.md)
- [Plan architecture decision records from Markdown](how-to/plan-architecture-decision-records.md)
- [Protect a published entity](how-to/protect-a-published-entity.md)
- [Share an Event Model or assessment on a GitHub pull request](how-to/publish-a-pr-assessment.md)
- [Register a type library](how-to/register-a-type-library.md)
- [Repair a validation finding](how-to/repair-validation-findings.md)
- [Replan after a stale refusal](how-to/replan-after-a-stale-refusal.md)
- [Run the Dagger pilot](how-to/run-the-dagger-pilot.md)
- [Ship a breaking proto change](how-to/ship-a-breaking-proto-change.md)
- [Start an event model from scratch](how-to/start-a-model-from-scratch.md)
- [Track a version migration](how-to/track-a-migration.md)
- [Verify a connected architecture graph](how-to/verify-connected-architecture.md)

## Reference

Look up exact behavior:

- [Attested bundle format](reference/attested-bundle-format.md)
- [Attested export MCP tools](reference/attested-export-mcp-tools.md)
- [Artifact lifecycle and cleanup contract (proposed)](reference/artifact-lifecycle.md)
- [Backing report](reference/backing-report.md)
- [Change assessment](reference/change-assessment.md)
- [Consequence delta](reference/consequence-delta.md)
- [Failure reasons](reference/failure-reasons.md)
- [MCP tool reference](reference/mcp-tools.md)
- [MCP tool profiles](reference/mcp-tool-profiles.md)
- [Finding evidence](reference/finding-evidence.md)
- [Generated glossary delivery coverage](reference/generated-glossary-gaps.md)
- [Generated glossary contracts](reference/generated-glossary-contracts.md)
- [Generated glossary acceptance](reference/generated-glossary-acceptance.md)
- [Invariant gates](reference/invariant-gates.md)
- [Connection identity](reference/connection-identity.md)
- [Reliability validation rules](reference/reliability-rules.md)
- [`trogon-atlas` exit codes](reference/trogon-atlas-exit-codes.md)
- [Impact classification](reference/impact-classification.md)
- [Entity protection commands](reference/entity-protection-commands.md)

Resource contracts and acceptance:

- [Architecture resource coverage](reference/architecture-resource-coverage.md)
- [Native Atlas coverage](reference/eventcatalog-coverage.md)
- [Domain-scoped listing](reference/domain-scoped-listing.md)
- [System relationship contracts](reference/system-relationship-contracts.md)
- [System relationship acceptance requirements](reference/system-relationship-acceptance.md)
- [Communication intent contracts](reference/communication-intent-contracts.md)
- [Communication intent acceptance requirements](reference/communication-intent-acceptance.md)
- [Channel link and storage claim contracts](reference/channel-link-and-storage-claim-contracts.md)
- [Channel link and storage claim acceptance](reference/channel-link-and-storage-claim-acceptance.md)
- [Human interaction contracts (proposed)](reference/human-interaction-contracts.md)
- [Human interaction acceptance requirements (proposed)](reference/human-interaction-acceptance.md)
- [Channel and DataStore contracts](reference/channel-and-datastore-contracts.md)
- [Channel and DataStore acceptance fixture](reference/channel-and-datastore-acceptance.md)
- [Specification and API contracts](reference/specification-and-api-contracts.md)
- [Specification and API acceptance criteria](reference/specification-and-api-acceptance.md)
- [DataProduct contracts](reference/data-product-contracts.md)
- [DataProduct acceptance criteria](reference/data-product-acceptance.md)
- [Responsibility contracts](reference/responsibility-contracts.md)
- [Responsibility acceptance criteria](reference/responsibility-acceptance.md)
- [Decision and Document contracts](reference/decision-and-document-contracts.md)
- [Decision and Document acceptance requirements](reference/decision-and-document-acceptance.md)
- [Decision record profile contracts](reference/decision-record-profile-contracts.md)
- [Decision record profile acceptance](reference/decision-record-profile-acceptance.md)
- [Decision record files](reference/decision-record-files.md)
- [Decision log contracts](reference/decision-log-contracts.md)
- [Decision log acceptance](reference/decision-log-acceptance.md)
- [Design graph topology contracts](reference/design-topology-contracts.md)
- [Design graph topology acceptance](reference/design-topology-acceptance.md)
- [Visual-state contracts (proposed)](reference/visual-state-contracts.md)
- [Visual-state acceptance requirements (proposed)](reference/visual-state-acceptance.md)
- [Visual artifact integration (proposed)](reference/visual-artifact-integration.md)
- [Email catalog contracts (proposed)](reference/email-catalog-contracts.md)
- [Email catalog acceptance requirements (proposed)](reference/email-catalog-acceptance.md)
- [Supplied source bundle profile](reference/source-bundle-profile.md)
- [Source integration contracts](reference/source-integration-contracts.md)
- [Source control API](reference/source-control-api.md)
- [Source integration acceptance requirements](reference/source-integration-acceptance.md)

## Explanation

Understand how Atlas works and why:

- [Atlas principles](explanation/principles/README.md)
- [Architecture decision records](explanation/architecture-decision-records.md)
- [Architecture resource roadmap](explanation/architecture-resource-roadmap.md)
- [Attested export](explanation/attested-export.md)
- [Authoring decision records in Atlas](explanation/authoring-decision-records.md)
- [Authorization design](explanation/authorization.md)
- [Backing evidence](explanation/backing-evidence.md)
- [Board renderer performance](explanation/board-renderer-performance.md)
- [Branching](explanation/branching.md)
- [Change assessment](explanation/change-assessment.md)
- [Changesets](explanation/changesets.md)
- [Consequence deltas](explanation/consequence-delta.md)
- [Entity protection](explanation/entity-protection.md)
- [The information hierarchy](explanation/information-hierarchy.md)
- [Information hierarchy roadmap (proposed)](explanation/information-hierarchy-roadmap.md)
- [Invariant gates](explanation/invariant-gates.md)
- [Reliability overlays](explanation/reliability-overlays.md)
- [Single-writer fencing](explanation/single-writer.md)
- [Snapshot identity](explanation/snapshot-identity.md)
- [Stale plans](explanation/stale-plans.md)
- [Where tenant types live](explanation/tenant-types.md)
- [Validation coverage](explanation/validation-coverage.md)
- [Validation repair patterns](explanation/validation-repair-patterns.md)
- [Visual product Atlas (proposed)](explanation/visual-product-atlas.md)
- [Visual product Atlas delivery roadmap (proposed)](explanation/visual-product-atlas-roadmap.md)
- [Wire compatibility and mixed-version operation](explanation/wire-compatibility.md)

Mapping existing code into an Event Model:

- [Translation layers](explanation/translation-layers.md)
- [Temporal and Event Modeling](explanation/temporal-and-event-modeling.md)
- [gRPC handler is not a command](explanation/grpc-handler-is-not-a-command.md)
- [Pub/sub message is not an event](explanation/pubsub-message-is-not-an-event.md)
