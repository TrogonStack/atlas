# Decision record profile contracts

Status: implemented and verified against the
[acceptance reference](decision-record-profile-acceptance.md). The
[protobuf contract](../../proto/trogonatlas/adr/v1alpha1/record.proto) defines
the wire representation. Backend admission, reference discovery, retargeting,
manifest, CLI and MCP round trips and Studio decoding are covered by automated
tests. This is the first delivery slice of
[architecture decision records](../explanation/architecture-decision-records.md).
The [decision log queries and the Studio decision log](decision-log-contracts.md)
build on it. The [planning how-to](../how-to/plan-architecture-decision-records.md)
covers the Markdown planner that produces these profiles.

Contract revision is 31 and the minimum server revision for mutations is 31.
A server below that revision stores the profile as an unknown annotation with
only a warning, and enforces none of the rules below. The minimum client
revision stays 30: an older client carries no descriptor for the profile and
cannot author it or silently drop it.

## Scope

A record is a Decision. The profile adds only what places a Decision in a named
decision log and ties it to the retained source it was mapped from. It defines
no entity kind, copies no Decision field and changes nothing in the
[Decision and Document contract](decision-and-document-contracts.md), which
stays authoritative for every field it defines.

The profile lives in the `trogonatlas.adr.v1alpha1` package. No message, enum,
field or RPC is added to `trogonatlas.eventmodel.v1alpha1` or
`trogonatlas.api.eventmodel.v1alpha1`, and neither imports the new package. The
package imports `DocumentRef`, `PersonRef` and `TeamRef` from `identity.proto`,
as the shared annotation package does for its reference types, and
`CalendarDate` from the shared type package.

The profile grants no approval authority, sets no native status and causes no
network request, repository access or filesystem access.

## Record profile

A Decision carries the profile as typed metadata: a `google.protobuf.Any` value
of type `trogonatlas.adr.v1alpha1.RecordAnnotation` in its top-level
`metadata`.

| Field | Contract |
| --- | --- |
| `log` | Required `LogName`. Nonblank UTF-8, at most 256 bytes, no control characters, and no `/` or `\`. A logical name, never a URL or filesystem path. |
| `record_id` | Required `RecordId`. Nonblank UTF-8, at most 128 bytes, no control characters. Kept verbatim: surrounding whitespace and leading zeros are preserved and significant. |
| `source_status` | Optional `SourceStatusLabel`. When present, nonblank UTF-8, at most 256 bytes, no control characters. Absent rather than empty. Descriptive only. |
| `template` | Optional `RecordTemplate`: `RECORD_TEMPLATE_NYGARD`, `RECORD_TEMPLATE_MADR` or `RECORD_TEMPLATE_OTHER`. Unset is valid. A number outside the enum rejects. Descriptive only. |
| `source` | Optional `RecordSource`. When present, both of its fields are required. |
| `source.document` | Exact `DocumentRef`: namespace, slug and positive version. |
| `source.digest` | `Sha256Digest`: exactly 64 lowercase hexadecimal characters, the digest of the bytes the structured fields were mapped from. |
| `participants` | Optional repeated `RecordParticipant`, at most 128, in declared order. See [Participants](#participants). |

Ceilings count encoded UTF-8 bytes. Unknown wire fields in the profile or in
`source` reject, as do truncated or malformed payload bytes. A known type URL
with invalid bytes never reads as an absent profile.

## Participants

A participant records who took part in a record besides its decision makers.

| Field | Contract |
| --- | --- |
| `person` or `team` | Exactly one assignee: an exact `PersonRef` or `TeamRef` (namespace, slug and positive version). |
| `role` | Required `ParticipantRole`: `PARTICIPANT_ROLE_AUTHOR`, `PARTICIPANT_ROLE_REVIEWER`, `PARTICIPANT_ROLE_CONSULTED` or `PARTICIPANT_ROLE_INFORMED`. Unspecified or a number outside the enum rejects. |
| `verdict` | Optional `ReviewVerdict`: `REVIEW_VERDICT_APPROVED` or `REVIEW_VERDICT_REJECTED`. Valid only on a `REVIEWER`. |
| `verdict_on` | `CalendarDate` in `YYYY-MM-DD` form. Required with a verdict and forbidden without one. |

Decision makers are not a role. They stay in the Decision's own
`decision_makers`, which this profile neither copies nor overrides.

A verdict is descriptive. It never gates, sets or implies the Decision's native
status, and no verdict is required for any status. A record may be `ACCEPTED`
with a rejecting reviewer or `PROPOSED` with only approvals.

## Admission rules

Every rule rejects the whole write atomically with `INVALID_ARGUMENT`, leaving
content, revisions and reference indexes unchanged. The rules run in the shared
admission pipeline, so they hold for create, update, guarded batch, branch
writes, landing, restore, conflict resolution and generic retarget.

| Rule | Contract |
| --- | --- |
| Owner scope | Valid only in the top-level `metadata` of a Decision. Any other owner rejects, including a Document. |
| Singleton | At most one profile per Decision. A repeated profile rejects, including a byte-identical one. |
| Record identity | `(log, record_id)` belongs to one Decision slug per namespace. A second slug claiming the same pair rejects. The pair is compared as exact bytes, case-sensitive. |
| Family identity | Every live version of one Decision slug that carries a profile carries the same pair. A version claiming a different pair rejects. A version with no profile is allowed. |
| Listed source | `source.document` must equal the whole-document selection of one entry in the same Decision's `documents`. An anchor selection does not satisfy it. Removing that entry requires removing or repointing `source` in the same write. |
| Retained source | The selected Document must exist in the final state of the write and hold a retained body. A Document whose body is an external link, or that has no body, cannot be a record source. |
| Source stays retained | A write that leaves a Document without a retained body rejects while any live Decision still pins it as a record source, including a Decision the writer cannot see. |
| Participant shape | Each participant needs a known role and exactly one exact assignee. A missing assignee, an inexact id or an unknown role rejects. |
| Participant assignee | The Person or Team must exist in the final state of the write. A dangling participant rejects like any other reference. |
| Participant verdict | A verdict on a role other than `REVIEWER`, a verdict without `verdict_on`, a `verdict_on` without a verdict, an unknown verdict or a `verdict_on` that is not a real calendar date rejects. |
| Participant uniqueness | The same assignee may not hold the same role twice. The same assignee may hold several different roles. |
| Participant count | More than 128 participants rejects. 128 is accepted. |

Identity checks read the final state of the write: stored Decisions in the
namespace with the proposed changes applied. A batch cannot claim one pair
twice. A deleted Decision releases its pair. On a branch, identity is checked
against the branch view and again against baseline at landing.

A competing claim rejects with a message that never names the Decision
holding the pair.

Identity admission reads every stored Decision version of each affected
namespace within a fixed budget, because each live version carries its family's
pair. A profile write in a namespace holding more than 5,000 Decision versions
rejects with `RESOURCE_EXHAUSTED` instead of admitting an unchecked claim.

## References and retargeting

`source.document` is decoded explicitly into an outgoing reference from the
Decision to the Document, at a field path ending in `source.document`. Each
participant assignee is decoded the same way into a reference to its Person or
Team, at a path of the form `participants[i].person` or `participants[i].team`.
No other payload value becomes a reference, and arbitrary strings in the
profile are never scanned. These references are plain ones: the profile has no
connection identity of its own.

- Reference, reverse-reference and impact queries report the pin beside the
  `documents` entry it mirrors.
- Safe delete of the pinned Document is blocked, as it already is by the
  `documents` entry. A hidden Decision blocks deletion without being named.
- Generic entity retarget of the Document moves the `documents` entry and the
  pin together, then validates the edited Decision. Retargeting to a Document
  without a retained body rejects.
- Retargeting another kind, or another Document, leaves the pin unchanged.
- Safe delete of a Person or Team that a participant names is blocked, and
  reverse-reference and impact queries report the participant.
- Generic entity retarget of a Person or Team moves every participant that
  names it, then validates the edited Decision.

## Source isolation

The profile counts as a native addition, so the Source isolation rules of the
[agent and shared metadata contract](agent-metadata-contracts.md#identity-references-and-authorization)
apply to it unchanged: Source writes cannot create, replace or clear it.

## Client surfaces

| Surface | Contract |
| --- | --- |
| Manifest and CLI | A Decision manifest carries the profile as expanded JSON `Any` with `@type` `type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation`. Apply, exact get, export and reapply preserve every field. |
| MCP | The native create, update and get tools carry the same expanded JSON. Schema validation checks only the `@type` discriminator; semantic rejection comes from the backend. |
| Studio | The gateway decodes the profile through the canonical proto tree. The Inspector shows it read-only on the Decision: log, record identifier, the source's own status label, template, the source Document as a selectable reference, the source digest and the participants with their role, verdict and verdict date. A payload that fails to decode stays visible as malformed. Studio never edits the profile. |

Studio labels `source_status` as the source's own wording. It is never shown
as, or merged with, the Decision's native status.

## Not in this contract

- **Source state and decision log queries.** The profile stores
  `source.digest` and nothing else about its source. Comparing it with the
  Document's digest, and listing logs and records, belong to the
  [decision log contract](decision-log-contracts.md).
- **Planning from Markdown.** The profile contract defines no planner. The
  `adr plan` command and `plan_decision_records` tool produce manifests that
  carry it. MADR consulted and informed names become participants with the
  consulted and informed roles. See the
  [planning how-to](../how-to/plan-architecture-decision-records.md).
- **Verdict as a gate.** A reviewer verdict never blocks, sets or implies a
  native status, and Atlas enforces no approval workflow.
- **Record ordering.** The profile defines no collation for `record_id`. The
  decision log queries order records naturally, so `9` comes before `10`; see
  the [decision log contract](decision-log-contracts.md).
- **Logs as resources.** A log is only a name. It has no title, owner or
  documentation of its own.
- **Cross-namespace logs.** Identity is unique per namespace. Two namespaces
  may hold the same pair.

## Implementation anchors

- `proto/trogonatlas/adr/v1alpha1/record.proto`: the profile and its value
  types.
- `rsworkspace/crates/trogon-atlas-core/src/agent_metadata.rs`: value, scope
  and singleton validation, the listed-source rule, reference extraction and
  retargeting.
- `rsworkspace/crates/trogon-atlas-core/src/refs.rs`: the profile's place in
  outbound reference discovery and generic retarget.
- `rsworkspace/crates/trogon-atlas-server/src/architecture_admission.rs`:
  record identity, the retained source rule and protection of pinned
  Documents.
- `rsworkspace/crates/trogon-atlas-core/src/agent_metadata.rs` also holds the
  participant rules, their reference extraction and retargeting.
- `tsworkspace/webapps/studio/server/index.mjs`: the protobuf load list and
  the native metadata type list.
- `tsworkspace/webapps/studio/src/lib/agent-metadata.ts`: the read-only
  Inspector projection.
