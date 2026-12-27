# Failure reasons

Every write RPC can fail. This page is the registry of the stable,
machine-readable identifiers a caller gets back when one does, independent
of the human-readable `message()`/`message` prose, which is free to change
without notice.

Two separate mechanisms carry these identifiers, because they sit at two
different layers of the wire protocol:

- A **gRPC `ErrorInfo` reason**, attached to the `tonic::Status` thrown by
  `put_entity`, `delete_entity`, and any other RPC that fails outright.
  Domain `trogonatlas.api.v1alpha1`.
- A **`BatchMutateResponse.failure[].code`**, a plain string field on a
  `batch_mutate` response that came back with `status: FAILED`. A failed
  batch op is not a transport error: the RPC still returns `Ok`, carrying
  the failure as data, so it needs its own code rather than reusing
  `ErrorInfo`.

`trogon-atlas-client`'s `Failure::classify` (see `rsworkspace/crates/trogon-atlas-client/src/failure.rs`)
is the single place that reads either mechanism and turns it into a
`FailureCategory`. Every surface (trogon-atlas, the MCP adapter) builds on that
instead of re-deriving category from code or reason on its own.

## `ErrorInfo` reasons (domain `trogonatlas.api.v1alpha1`)

| Reason | gRPC code | Category | Metadata |
| --- | --- | --- | --- |
| `NOT_FOUND` | `NOT_FOUND` | `not_found` | `did_you_mean`, up to 3 comma-separated slugs of the same kind in the same namespace that are near the requested slug, closest first. Only `get_entity`, `get_slice_projection`, `get_storyboard_projection` and `get_event_model_projection` set it, and only for a namespace the caller can read. Absent when nothing is near. The client gives it as a list in the failure details (MCP `next_action_detail.did_you_mean`). An `if_match` write whose target is gone may instead carry `expected_etag` (the planned revision) and empty `actual_etag`. |
| `ALREADY_EXISTS` | `ALREADY_EXISTS` | `precondition` | `expected_etag` (empty when the plan used `create_only`) and `actual_etag` when a single-entity write knows the live revision. Absent on generic already-exists refusals such as `operation_id` reuse. |
| `STALE_PRECONDITION` | `ABORTED` | `stale_state` | `expected_etag` and `actual_etag` on single-entity etag mismatches (`PutEntity`, `DeleteEntity`, …). Empty `actual_etag` means the entity is absent. BatchMutate still reports the same pair on `precondition_failure` instead of ErrorInfo metadata. |
| `VALIDATION_FAILED` | `INVALID_ARGUMENT` | `validation` | none |
| `UNAVAILABLE` | `UNAVAILABLE` | `unavailable` | none |
| `PARTIAL_APPLY` | `UNAVAILABLE` | `partial_apply` | `journal`, the batch journal id, when the apply was journaled and so is recoverable; absent when it was not (branch batches, branch merges) and the affected keys need manual repair |
| `INTERNAL` | `INTERNAL` | `internal` | none |
| `OPERATION_IN_PROGRESS` | `UNAVAILABLE` | `unavailable` | none |
| `OPERATION_ID_REUSED` | `ALREADY_EXISTS` | `operation_conflict` | none |
| `NOT_WRITER` | `UNAVAILABLE` | `unavailable` | `role`, this process's configured role (`writer`, `standby`, or `reader`); `epoch`, the lease epoch it last observed |
| `CURSOR_REJECTED` | `INVALID_ARGUMENT` | `validation` | none |
| `BREAKING_CHANGE` | `FAILED_PRECONDITION` | `precondition` | none |
| `ENTITY_PROTECTED` | `FAILED_PRECONDITION` | `precondition` | `identity` (`kind/namespace/slug`), `protection_reason` and `protected_by` of the first protected identity. Every protected identity the request touched is also listed as a `PreconditionFailure` violation of type `ENTITY_PROTECTED`. |
| `PROTECTION_STATE_UNKNOWN` | `UNAVAILABLE` | `unavailable` | `identity` of the first identity whose protection could not be read, and `row_revision` when an unreadable row exists. Every such identity is also listed as a `PreconditionFailure` violation of type `PROTECTION_STATE_UNKNOWN`. |
| `INVARIANT_VIOLATED` | `FAILED_PRECONDITION` | `precondition` | `invariant`, `carrier`, `status`, `reason`, `snapshot_id`, `redacted`; see [invariant gates](invariant-gates.md#refusals). `PreconditionFailure` lists the introduced findings |
| `INVARIANT_UNEVALUABLE` | `FAILED_PRECONDITION` | `precondition` | As `INVARIANT_VIOLATED`, with `reason` naming why the invariant could not be evaluated |
| `INVARIANT_STALE` | `ABORTED` | `stale_state` | none. A write landed in the judged scope after the verdict; read again and retry |
| `EXPORT_INCOMPLETE` | `FAILED_PRECONDITION` | `precondition` | `reasons`, the comma-separated incomplete reasons of the refused bundle, such as `REASON_SNAPSHOT_TRUNCATED`. The client gives it as a list in the failure details (MCP `next_action_detail.incomplete_reasons`). |
| `SIGNING_KEY_UNAVAILABLE` | `FAILED_PRECONDITION` | `precondition` | `source`, the kind of key reference the server is configured with: `file` or `env` |
| `APPROVAL_REQUIRED` | `FAILED_PRECONDITION` | `precondition` | `entity` (`kind/namespace/slug@version`), the first record that needs an approver, and `approval_digest` when the refused write is a merge. Every such record is also listed as a `PreconditionFailure` violation of type `APPROVAL_REQUIRED`. |
| `APPROVAL_NOT_GRANTED` | `PERMISSION_DENIED` | `unauthorized` | `entity`, the first record the caller may not approve, or may not land without an approver. Every such record is also listed as a `PreconditionFailure` violation of type `APPROVAL_NOT_GRANTED`. |
| `APPROVAL_STALE` | `FAILED_PRECONDITION` | `stale_state` | `approval_digest`, the digest the caller named, and `current_digest`, the digest of what the branch lands now |
| `APPROVAL_SOURCE_UNGOVERNED` | `FAILED_PRECONDITION` | `precondition` | `entity`, the record, or the Document that lists a file (`namespace/slug@version`), and `source`, the Document it pins or lists |
| `RECORD_HISTORY_BROKEN` | `FAILED_PRECONDITION` | `precondition` | `entity` (`kind/namespace/slug@version`), the revision or Document at fault, and `rule`: `one_in_force`, `date_missing`, `date_order`, `older_revision_in_use` or `revision_deleted` |

`PARTIAL_APPLY` and `UNAVAILABLE` share the `UNAVAILABLE` gRPC code on
purpose: both mean "retry later", but only `PARTIAL_APPLY` means a batch
left entities in an intermediate state that a recovery pass (or the
journal named in `metadata.journal`) needs to resolve. A client that only
looked at the gRPC code could not tell them apart; the reason is what
disambiguates.

`OPERATION_IN_PROGRESS` and `OPERATION_ID_REUSED` are the two reasons an
`operation_id` can fail with, and each carries a `next_action` other than
its category's default: `OPERATION_IN_PROGRESS` means another call already
owns the id and has not settled it yet, so the next action is
`check_operation` (poll `GetOperation`, which is the `get_operation` MCP
tool or `trogon-atlas operation get`, rather than retry the mutation
itself) instead of `unavailable`'s usual `retry`; `OPERATION_ID_REUSED`
means the id is already bound to a different request, so the next action
is `use_new_operation_id` instead of `operation_conflict`'s usual
`replan`.

`NOT_WRITER` means this server process does not currently hold the single
writer lease (see `docs/explanation/single-writer.md`), so the mutation
never ran. Retrying against the same process will keep failing until it
becomes the writer; a caller load-balancing across replicas should retry
against a different one. `ExportAttestedModel` does not refuse with
`NOT_WRITER`: on a replica it marks the bundle with
`REASON_BOUNDARY_UNVERIFIED`; see `docs/explanation/attested-export.md`.

`CURSOR_REJECTED` is `ListChanges`' `since_token` carrying the sealed
cursor prefix but failing to open: tampered, minted for a different
principal, or sealed under a key this process does not hold. Its next
action is `restart_listing` instead of `validation`'s usual `fix_input`,
since there is no input to fix -- the caller restarts the poll with an
empty `since_token` rather than retry the same one. A `since_token` that
is not even sealed (garbage, or a foreign format) still gets the plain
`invalid_argument("invalid since_token")` status with no `ErrorInfo`, the
same as before this reason existed.

`BREAKING_CHANGE` is a TypeLibrary write that would make payloads stored
against the previous version decode differently. Each change is listed as a
`PreconditionFailure` violation of type `TYPE_LIBRARY_COMPATIBILITY`. Retrying
cannot succeed: publish the new shape under a new package and supersede the
library, as `docs/how-to/register-a-type-library.md` describes. A delete that
would strand a library's dependents or the entity schemas using its types is
refused with `FAILED_PRECONDITION` and violations of type
`TYPE_LIBRARY_DEPENDENCY` or `TYPE_LIBRARY_SCHEMA`, one per referrer.

`ENTITY_PROTECTED` means the request would change an identity an admin has
protected (see `docs/explanation/entity-protection.md`). Nothing was written,
and a dry run answers the same way. Its next action is `request_unprotect`
instead of `precondition`'s usual `replan`: replanning cannot help, because
every version of the identity is refused, including new ones. Ask an admin to
call `UnprotectEntity` for the named identity, or drop it from the request.
A `BatchMutate` that touches one protected identity is refused whole.

`PROTECTION_STATE_UNKNOWN` means the server could not tell whether an
identity the request touches is protected: its protection row does not decode,
or the registry did not answer. The write is refused as if the identity were
protected, so an outage never lets a protected identity change. It is kept
apart from `ENTITY_PROTECTED` because the recovery differs: retry first. When
`row_revision` is present the row itself is unreadable and retrying will not
help, so the next action is `request_unprotect`: an admin reads it with
`GetEntityProtection` and removes it with `UnprotectEntity` at that revision.

`APPROVAL_REQUIRED` means the write would change a decision record that only an
approver can land (see
`docs/explanation/authoring-decision-records.md`). Nothing was written. Its
next action is `request_approval`: put the change on a branch and ask an
approver to merge it. `APPROVAL_NOT_GRANTED` has the same next action and means
the caller tried to approve, or to bypass approval, without the grant for it. After `APPROVAL_STALE`, read the
branch again and approve the new digest. After `APPROVAL_SOURCE_UNGOVERNED`,
move the source Document, or the listed file, into a namespace that requires
approval. `RECORD_HISTORY_BROKEN` means a merge would leave a decision record
whose revisions no longer say what applied when. The message says what to change
on the branch, and nothing was written.

`EXPORT_INCOMPLETE` is `ExportAttestedModel` refusing a bundle that would
not cover its whole scope. Retrying returns the same refusal while the
cause holds. A refusal does not expose the causes behind
`REASON_UNRESOLVED_ENTITIES`, which may be missing, hidden,
outside-snapshot, changed or deleted entities. Pass `allow_incomplete` to
inspect those causes before deciding whether a retry can succeed. Narrow the
scope, raise the server's limits, or pass `allow_incomplete` to receive the bundle marked incomplete, as
`docs/how-to/export-and-verify-an-attested-model.md` describes.

`SIGNING_KEY_UNAVAILABLE` is `ExportAttestedModel` on a server configured to
sign attested bundles that could not read or parse its signing key. The
server refuses rather than return an unsigned bundle. Retrying fails the
same way until an operator fixes the key; the server log names the
reference that failed, which the status message leaves out. See
`docs/how-to/sign-attested-bundles.md`.

A status without an `ErrorInfo` at all (most `INVALID_ARGUMENT` statuses
raised directly by request validation, for instance) still classifies
correctly from its gRPC code alone -- `ErrorInfo` exists to disambiguate
within a code, not to replace the code.

A bare `RESOURCE_EXHAUSTED` status produces client category `validation`,
next action `fix_input` and stable client code `RESOURCE_EXHAUSTED`. The client
uses the safe message `request resource limit exhausted` rather than exposing
arbitrary backend details. This fallback code is not a new server `ErrorInfo`
reason. Reduce the requested work or adjust its configured budget before retrying.

## `BatchMutateResponse.failure[].code`

A batch op failure is reported as data on an otherwise-successful RPC, so
it carries its own code rather than an `ErrorInfo` reason:

| Code | Meaning |
| --- | --- |
| `STALE_PRECONDITION` | The op was planned against a specific revision (an `if_match` etag, or `create_only` against an entity that already exists) and that revision has moved. `BatchMutateResponse.precondition_failure` names the entity and both revisions. |
| `ENTITY_NOT_FOUND` | The op targeted an entity that does not exist, with no revision having been planned against it (an unconditional put's target, or a delete with no `if_match`). |
| `ENTITY_REFERENCED` | A delete op (the default `mode=FAIL_IF_REFERENCED`, or `mode` left unset) targeted an entity something else still references. Same refusal `delete_entity` gives a standalone caller; pass `mode=FORCE` or repair the referrers first. |
| `INVALID_OP` | The op itself was structurally invalid in a way request-time validation did not already reject (for example, violating a store-level invariant). |
| `BATCH_OP_FAILED` | Fallback for any other store failure (a backend error, a lost change event, corrupt stored data). Not actionable by the caller beyond retrying or reporting it; the detail stays in the server log, not the response. |

## Catalog validation diagnostics

`CATALOG_REFERENCE_UNRESOLVED` identifies invalid Decision/Document values or
unresolved selected subjects, document anchors and decision relationships in
validation results. `ListValidationRules` publishes its rule metadata;
`ValidateProject` issues retain that metadata and the visible field selection.
This issue code is distinct from a transport `ErrorInfo` reason. Operational
lookup failures remain errors rather than model diagnostics.

## CLI exit codes

`trogon-atlas`'s exit code is a direct function of the failure category (see
`docs/reference/trogon-atlas-exit-codes.md`); this page is what it reads the
category *from*.
