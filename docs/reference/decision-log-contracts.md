# Decision log contracts

Status: implemented and verified against the
[acceptance reference](decision-log-acceptance.md). The
[protobuf contract](../../proto/trogonatlas/api/adr/v1alpha1/decision_log.proto)
defines the wire representation. The query service, its CLI and MCP surfaces,
the Studio gateway routes and the Studio decision log pages are covered by
automated tests. These are the third and fourth delivery slices of
[architecture decision records](../explanation/architecture-decision-records.md).
The Markdown planner, `trogon-atlas adr plan`, produces the record profiles these
queries read. It is described in the
[planning how-to](../how-to/plan-architecture-decision-records.md).

Contract revision stays 31. The queries are a new service: a server that does
not implement it answers `UNIMPLEMENTED`, which is an explicit failure and
never a silent omission, so no revision bump or feature flag is needed. The
move from byte order to natural record order adds no field or value and changes
no stored data, so it needs no bump either. A page token minted under byte
order is refused as stale.

## Scope

A decision log is derived, never stored. It is the set of Decision families in
one namespace whose
[record profile](decision-record-profile-contracts.md) names the same log. A
record is the current version of such a family. The queries add no entity
kind, no stored index and no mutation.

`trogonatlas.api.adr.v1alpha1.DecisionLogService` reads record metadata
from `adr`, decision values from `decision`, references from `identity`
and entities from `model`. It reuses `CatalogCheckedScope`,
`CatalogQueryFailure` and `CatalogResolutionState` from
[`trogonatlas.catalog.v1alpha1`](../../proto/trogonatlas/catalog/v1alpha1/queries.proto)
so callers can interpret the same coverage information across catalog and log
queries. Each service can load its own descriptors independently.

"Which decisions govern this resource" stays with `ListSubjectDecisions`. This
service does not duplicate it.

## Rules common to every query

- **Authorized view.** A query reads only namespaces the caller may read. Every
  RPC needs the reader role, the same as the existing Decision queries, and
  runs behind the same authentication and authorization layers.
- **Branch.** The branch header selects the view. An unknown or hidden branch
  is `NOT_FOUND`.
- **Bounded work.** A scan that exceeds the catalog work budget or the entity
  budget is refused with `RESOURCE_EXHAUSTED`. It is never truncated.
- **Checked scope.** Every answer carries the branch, the authorized
  namespaces, a revision and the owners it visited.
- **Completeness.** A Decision whose record profile cannot be read makes the
  answer `incomplete` and adds a `DATA_LOSS` failure naming the Decision. An
  incomplete answer is never a verified empty log.
- **Hidden equals missing.** A hidden namespace, record, source or neighbor
  answers exactly as an absent one.

## ListDecisionLogs

Input is a list of namespaces. Empty selects every namespace the caller may
read. Naming a namespace the caller cannot read is `NOT_FOUND`.

The answer lists each visible log with its record count and one count per
native Decision status that at least one record holds, in enum number order.
The counts sum to the record count. Logs are ordered by namespace, then log
name, both in byte order. Decisions without a record profile are not counted.

## ListDecisionRecords

Input is a namespace and a log name, both required. Every filter is optional,
and filters combine with AND.

| Filter | Matches |
| --- | --- |
| `status` | Records whose native Decision status equals it. Unspecified applies no filter. |
| `decided_from`, `decided_to` | Records whose `decided_on` falls in the inclusive range. Either bound may be set alone. A record without `decided_on` never matches a bounded range. A lower bound after the upper bound is `INVALID_ARGUMENT`. |
| `decision_maker` | Records whose Decision lists the same person or team among its decision makers, at any pinned version. The selector's version is required but not compared. |
| `source_state` | Records whose computed source state equals it. Unspecified applies no filter. |

Each row carries the exact Decision reference, the owner UID, the record
profile, the title, the native status, `authored_on`, `decided_on`, the
source state and the Decision's `decision_makers` (field 9). The profile
includes its `participants`. A reviewer or other participant never matches the
`decision_maker` filter, which compares decision makers only.

The output budget charges one unit per record plus one per decision maker and
per participant it carries.

Rows are ordered by `record_id` in natural order:

1. Each identifier is split into runs of ASCII digits and runs of other bytes.
2. Two digit runs compare by numeric value. Leading zeros are ignored, a
   shorter number is smaller, and numbers of the same length compare by bytes.
   A 64-digit identifier therefore never overflows.
3. Any other pair of runs compares by bytes.
4. Identifiers that are still equal, such as `7` and `0007`, put the shorter one
   first and then compare by bytes.

So `9` sorts before `10`, `ADR-9` before `ADR-10`, and `7` before `0007`.
Identity is unchanged: `7` and `0007` are still different records.

Pages default to 100 rows and allow at most 500. A page token is bound to the
caller, the branch, the namespace, the log, every filter, the record order and
the revision of what was checked. A token used with any other request, or after the checked
content changed, is refused with `INVALID_ARGUMENT`. Filtering by source state
is applied before paging, so a filtered page does not depend on which page was
requested.

## GetDecisionRecord

Input is a namespace, a log name and a `record_id`, all required. A record that
is absent, or hidden from the caller, is `NOT_FOUND` with the same message. If
the namespace holds a Decision with an unreadable profile and no record
matches, the answer is `DATA_LOSS`, because absence cannot be verified.

The answer carries the same row as the list, the Decision entity with its
etag, the resolved source Document and the neighbors.

`source_document` is present only when the source state is current or stale.

| Relation | Neighbor |
| --- | --- |
| `REPLACED_BY` | The Decision this record names in `replaced_by`. |
| `REPLACES` | A visible Decision that names this record in `replaced_by`. |
| `AMENDS` | A Decision this record names in `amends`. |
| `AMENDED_BY` | A visible Decision that names this record in `amends`. |

A neighbor carries a resolution state, decided as the existing Decision
queries decide it. A resolved neighbor carries its owner UID, title, native
status and, when it is itself a record, its profile. A neighbor that is hidden
or missing is unavailable and carries only the reference the record authored.
A replacement that is not yet accepted is unresolved, as in
`GetDecisionDetail`. Neighbors are ordered by relation number, then Decision
reference. Incoming neighbors come from the caller's authorized view, so a
hidden Decision never appears. Finding them scans every namespace the caller
can see, so a large view can exceed the catalog work budget even when the
record's own namespace is small.

## ListDecisionRevisions

Input is a namespace, a log name and a `record_id`, all required, and an
optional `applied_on` day. A record that is absent, or hidden from the caller,
is `NOT_FOUND`, and an unreadable profile answers as it does for
`GetDecisionRecord`.

The answer lists every revision of the record, newest first and never
truncated. A revision is one version of the record's Decision. Each carries the
same row as the list, and `change`, the Decision's `doc`, which says what the
revision changed. A version with no record profile is listed without one.

With `applied_on`, `applied` says which revision applied on that day:

| Outcome | Meaning |
| --- | --- |
| `OUTCOME_APPLIED` | `decision` applied. |
| `OUTCOME_NONE` | Nothing applied. The day is before the first decision, or after the record stopped applying. |
| `OUTCOME_UNKNOWN` | A date that is missing or contradictory could change the answer. `unclear` names the revisions whose dates would settle it. |

The answer uses only the dates the records state, never the time Atlas stored
them:

1. Only an adopted revision applies: ACCEPTED, SUPERSEDED or DEPRECATED. A
   proposal never does. A status the server does not know could be either, so
   that revision's date counts as missing.
2. It applies from its `decided_on` until the next adopted revision's. When two
   share a day, the later revision applies.
3. A record replaced by another record stops applying on the day the
   replacement was decided. A deprecated one stops on the `deprecated_on` of its
   `LifecycleAnnotation`.
4. A revision with no `decided_on` was decided at some point between the
   revisions around it, so it makes only the days in that gap unknown. A date
   earlier than a previous revision's counts as missing.
5. An end with no date makes every day after the revision began unknown. A
   replacement the caller cannot see answers as one with no date, and so does a
   revision that names a successor in its own record that is earlier or was
   never adopted.
6. A revision with no `decided_on` that ended had been decided by that day.

`unclear` names every revision whose date could settle the answer, so asking
about all of them once is enough. Without `applied_on`, no replacement is read,
and a failure to read one cannot affect the list.

## Source state

Source state is computed on every read and never stored.

| State | Meaning |
| --- | --- |
| `CURRENT` | The pinned Document version is readable, has a retained body, and its retained digest equals `source.digest`. |
| `STALE` | The pinned Document version is readable with a retained body, and its digest differs from `source.digest`. |
| `UNAVAILABLE` | The pinned Document version is missing, hidden or has no retained body. The answer never says which. |
| `UNDECLARED` | The profile declares no `source`. |

The pin names one exact Document version, and only that version is read. A
newer version of the same Document family neither refreshes nor stales the
pin.

## CLI and MCP

| RPC | CLI command | MCP tool |
| --- | --- | --- |
| `ListDecisionLogs` | `list-decision-logs` | `list_decision_logs` |
| `ListDecisionRecords` | `list-decision-records` | `list_decision_records` |
| `GetDecisionRecord` | `get-decision-record` | `get_decision_record` |
| `ListDecisionRevisions` | `list-decision-revisions` | `list_decision_revisions` |

Each CLI command takes `--request` with the proto3 JSON request and prints the
proto3 JSON response. Each MCP tool takes `request_json` in the same form. A
malformed request fails before any connection is made.

## Studio decision log

Studio is a review surface. The decision log pages read and never mutate;
edits stay in the CLI and MCP.

| URL | Shows |
| --- | --- |
| `/decisions` | Every visible log, grouped by namespace, with its record count and native status breakdown. |
| `/decisions/<namespace>/<log>` | The records of one log in server order: record number, title, native status, source status label, decided date and source state. Filters for native status, source state, decision maker and decided date range map to the request filters; the decision maker filter is the `maker` URL parameter. A Decision makers column lists each maker by display name, falling back to its slug. Paging uses the server tokens. |
| `/decisions/<namespace>/<log>/<record_id>` | The retained source beside the structured Decision, the source state with its meaning, the neighbors grouped by relation, and a People section with authors, reviewers, consulted and informed participants. Reviewer verdicts show with their date and are descriptive only; they never set or imply the native status. |

The Overview page links to `/decisions`. A record page links back to its log
and a log page links back to the dashboard.

The gateway exposes three read-only routes, `GET /api/decision-log/logs`,
`/records` and `/record`. Each takes the request as JSON in the `request`
query parameter, forwards the caller's credential and branch, and validates the
request before it reaches the server. The pages do not show a record's
revisions yet, so `ListDecisionRevisions` has no route.

- **Rendered Decision text.** The structured Decision's context, rationale,
  option descriptions and consequence text are Markdown and are rendered as
  such. Raw HTML in them is omitted, link targets with an unsafe scheme get no
  link, external links open with `rel="noopener noreferrer"`, and images are
  shown as their alt text and never loaded. Titles, option names and record
  identifiers stay plain text.
- **Inert source.** Retained Markdown is shown as preformatted text by
  default, and links, HTML and scripts in it are never activated. A Raw and
  Rendered control, synced to the `source` query parameter, switches to the
  same Markdown rendering as the structured text. Rendered source creates no
  script, image or iframe element, gives unsafe link schemes no `href`, and
  shows images as their alt text. Raw stays the default for a missing or
  unknown `source` value.
- **Board links.** The record page links read-only to the Decision, the pinned
  source Document and each Document in the Decision's `documents` on the
  board, opened on the first visible Event Model that lists the entity with
  the Inspector focused on it. An entity no visible board lists is shown as
  text with the reason.
- **Inspector scope.** The Inspector shows the "Decision record" section only
  for a Decision, with a link to the record page. The annotation on any other
  entity is not interpreted.
- **Native status apart from the source label.** The source status label is
  marked descriptive only and never stands in for the native status.
- **Completeness.** An incomplete answer shows a notice with what was found.
  "No decision logs visible in the checked scope" appears only for a complete
  empty answer.
- **Hidden equals missing.** A missing log or record reads "not found or not
  visible".
- **Older server.** `UNIMPLEMENTED` reads "This server does not support
  decision logs".
- **Unknown values.** A status or source state this build does not know shows
  as an explicit unknown value, and Studio does not vouch for the source.
- **Addressing.** Log names and record identifiers are percent-encoded in
  URLs. An identifier that cannot be addressed safely is shown as text without
  a link, and a malformed URL falls back to the Overview page.
- **History.** A past changeset view is refused with an explicit message. The
  queries have no historical parameter, and current data is never shown as
  historical.

## Not in this contract

- **Planning from Markdown.** These queries only read profiles. The
  `adr plan` command and `plan_decision_records` tool produce them; see the
  [planning how-to](../how-to/plan-architecture-decision-records.md).
- **Other collations.** Natural order is the only order. There is no case
  folding, locale collation or client-chosen sort.
- **Logs as resources.** A log is only a name. It has no title, owner or
  documentation of its own.
- **Cross-namespace logs.** A log belongs to one namespace. Two namespaces may
  hold logs with the same name, and they are listed separately.
- **Historical reads.** The queries read the current view of a branch only.
- **Stored source state.** Nothing persists a source state or notifies when it
  changes.
