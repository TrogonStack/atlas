# Decision record profile acceptance

Status: verified automated acceptance for the
[contract](decision-record-profile-contracts.md). Implemented coverage is
[core profile tests](../../rsworkspace/crates/trogon-atlas-core/tests/decision_record_profile.rs),
[backend admission tests](../../rsworkspace/crates/trogon-atlas-server/tests/decision_record_profile_backend.rs),
[manifest round trips](../../rsworkspace/crates/trogon-atlas-client/tests/agent_metadata_manifest.rs),
[CLI](../../rsworkspace/crates/trogon-atlas-cli/tests/agent_metadata_cli_integration.rs)
and [MCP](../../rsworkspace/crates/trogon-atlas-mcp/tests/agent_metadata_mcp_integration.rs)
integration, [Studio protobuf decoding](../../rsworkspace/crates/trogon-atlas-studio/src/upstream/response.rs)
and [Inspector tests](../../tsworkspace/webapps/studio/src/components/AgentMetadataDetails.test.tsx).
Component and codec checks are not deployed-browser evidence.

## Common fixture

A namespace holds a ReadModel used as the catalog subject, a Document `source`
with a retained Markdown body and a Decision that lists it in `documents`. The
Decision carries a profile for log `platform` and record `0007`, pinned to
`source` with a 64 character lowercase digest. Backend tests drive the public
service on an in-memory store. Every rejected mutation must leave content,
revisions and reference indexes unchanged.

## Values and scope

Covered by the core profile tests.

| Case | Input | Required assertion |
| --- | --- | --- |
| Valid profile | Required fields only; all optional fields; no `source`; `record_id` with surrounding whitespace | Each is accepted. The identifier is kept verbatim. |
| Owner scope | Profile on a Component and on a Document | Both reject. |
| Singleton | The same profile twice on one Decision | Rejects, byte-identical included. |
| Log name | Missing, blank, 257 bytes, a control character, `/`, `\`, a URL | Each rejects. 256 bytes is accepted. |
| Record identifier | Missing, blank, 129 bytes, a control character | Each rejects. 128 bytes and an identifier containing `/` are accepted. |
| Source status | Blank, 257 bytes, a control character | Each rejects. Absent and 256 bytes are accepted. |
| Template | Numbers 0 through 3; 4 and -1 | The enum values are accepted. Numbers outside the enum reject. |
| Source | No `document`, an empty `document`, version zero, no `digest`, an uppercase digest, a non-hexadecimal digest, a digest of 63 or 65 characters | Each rejects. |
| Unknown wire fields | An unknown field in the profile and in `source`; truncated bytes | Each rejects. |
| Listed source | Pin to a Document the Decision does not list; pin satisfied only by an anchor selection | Both reject. |
| References | Reference extraction on the fixture, with a source status that looks like a Document key | Exactly one plain reference to the pinned Document, at a field path ending in `source.document`, beside the `documents` entry. Other profile strings create none. A profile without `source` creates none. |
| Retarget | Retarget the pinned Document; retarget another Document; retarget another kind | The first moves the `documents` entry and the pin together. The others leave the pin unchanged. |
| Native addition | Native-addition check on a Decision with a profile | The profile counts as a native addition. |
| Participant roles | People and teams in each of the four roles | Each is accepted, and the same assignee may hold several roles. |
| Participant shape | No role, an unknown role, no assignee | Each rejects. |
| Participant verdict | A verdict on a non-reviewer, a verdict without a date, a date without a verdict, an invalid date | Each rejects. A reviewer with a verdict and a valid date is accepted. |
| Participant uniqueness and count | The same assignee twice in one role; 128 and 129 participants | The duplicate rejects. 128 is accepted and 129 rejects. |
| Participant references | Reference extraction on participants | One plain reference per participant, to its Person or Team, at a `participants[i]` path. |
| Participant retarget | Retarget a named Person or Team | Every participant naming it moves. |

## Backend admission

Covered by the backend admission tests through create, update, guarded batch,
branch writes, landing, restore, conflict resolution and generic retarget.

| Case | Action | Required assertion |
| --- | --- | --- |
| Identity across slugs | A second Decision slug claims the same pair; other slugs claim another record, another log and an identifier differing only by trailing whitespace | The duplicate rejects and the message does not name the holder. The distinct pairs are accepted. |
| Identity within a family | A new version of one slug with the same pair; a version with a different pair | The first is accepted. The second rejects. |
| Batch | One batch claims a pair twice | Rejects, and nothing from the batch persists. |
| Release | Delete the holder, then claim its pair from another slug | Accepted. |
| Retained source | Pin a Document whose body is a link; create the Document and the Decision in one batch | The link rejects. The same-batch retained Document is accepted. |
| Branch and landing | Claim a pair on a branch that baseline claims afterwards, then land | The branch write is accepted against the branch view. Landing rejects. |
| Relink on another branch | A branch turns the pinned Document into a link, then lands | Landing rejects. |
| Relink alone | Update only the pinned Document to a link body | Rejects while the pin exists. Accepted once the pin is removed or repointed. |
| Relink in a batch | One batch relinks the Document and moves or drops the pin; one batch relinks it and keeps the pin | The first is accepted. The second rejects. |
| Delete and retarget | Safe-delete the pinned Document; retarget it to another retained Document; retarget it to a link Document | Delete is blocked. The first retarget moves entry and pin. The second rejects. |
| Restore | Restore a deleted Decision whose pair another slug now holds; restore one whose source became a link | Both reject. Restoring a Decision whose pair is free succeeds. |
| Conflict resolution | A resolution that would duplicate a pair; a resolution that pins or relinks to a Document without a retained body | Both reject. |
| Participant assignee | A participant naming a Person or Team that does not exist; malformed participants | The dangling one and each malformed one reject with `INVALID_ARGUMENT`. Existing people and teams are accepted. |
| Participant protection | Safe-delete a named Person; incoming references, impact and outgoing references | Delete is blocked and the tools report the participant. |
| Participant retarget | Retarget a named Person | The participant moves to the new Person. |

## Client surfaces

| Surface | Covered assertion |
| --- | --- |
| Manifest | A Decision with a profile round-trips through manifest decoding and export with identical profile bytes, participants included. An unknown template name, an unknown role or verdict name and an unknown field in the manifest reject. |
| CLI | Apply, exact get and export preserve the profile. Applying a second Decision that claims the same pair is refused by the backend. Participants survive apply, get and export, and a dangling participant is refused. |
| MCP | Apply and get through the native tools preserve the profile. A duplicate pair is refused by the backend. Participants survive, and a dangling participant is refused. |
| Studio gateway | Real packed bytes decode through the canonical proto tree to the profile with its source pin and template enum name, and participants decode with enum names, assignees and the verdict date. A malformed payload stays visible as a malformed native annotation. |
| Studio Inspector | The profile renders read-only on a Decision. The source status is labelled as the source's own wording. A loaded source Document is selectable and an unloaded one is shown as not loaded. A profile with only its log and record identifier shows no issue. An unknown template and a missing record identifier are reported. Participants show role, assignee, verdict and date, and an unknown role or verdict is reported. |

## Boundary and isolation coverage

| Assertion | Test |
| --- | --- |
| The 5,000 Decision identity budget admits 5,000 and refuses 5,001 with `RESOURCE_EXHAUSTED`, and a truncated scan is refused. | `record_identity_budget_admits_5000_decisions_and_refuses_5001`, `record_identity_budget_counts_the_final_state_of_the_write` and `record_identity_budget_refuses_a_truncated_scan` in `architecture_admission.rs` |
| A Source carrying a record profile stays native only across ownership policies. | `decision_record_profiles_stay_native_only_across_source_ownership` in `source_integration_backend.rs` |
| A Decision the writer cannot see still blocks relinking its pinned Document, and the refusal does not name it. | `a_hidden_decision_still_blocks_relinking_its_source_and_stays_unnamed` in `decision_record_profile_hidden_backend.rs` |

## Boundaries not covered

- No deployed-browser proof is claimed for Studio.
- Decision log queries, including source state, are covered by the
  [decision log acceptance](decision-log-acceptance.md). Markdown planning is
  covered by the `adr_plan` tests in `trogon-atlas-client` and the planner
  integration tests in `trogon-atlas-cli` and `trogon-atlas-mcp`.
