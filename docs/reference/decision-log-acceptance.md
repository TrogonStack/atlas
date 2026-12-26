# Decision log acceptance

Status: verified automated acceptance for the
[contract](decision-log-contracts.md). Implemented coverage is
[backend query tests](../../rsworkspace/crates/trogon-atlas-server/tests/decision_log_backend.rs),
[client transport](../../rsworkspace/crates/trogon-atlas-client/tests/decision_log_transport.rs),
[CLI](../../rsworkspace/crates/trogon-atlas-cli/tests/decision_log_cli_integration.rs)
and [MCP](../../rsworkspace/crates/trogon-atlas-mcp/tests/decision_log_mcp_integration.rs)
integration, the Studio
[gateway contract](../../tsworkspace/webapps/studio/server/decision-log-contract.test.mjs)
and [gateway bridge](../../tsworkspace/webapps/studio/server/decision-log-bridge.test.mjs)
tests, and the Studio page tests for the
[dashboard](../../tsworkspace/webapps/studio/src/components/DecisionLogsPage.test.tsx),
the [records table](../../tsworkspace/webapps/studio/src/components/DecisionLogPage.test.tsx)
and the [record page](../../tsworkspace/webapps/studio/src/components/DecisionRecordPage.test.tsx).
Component and gateway checks use a mocked upstream and are not
deployed-browser evidence.

## Common fixture

Backend tests drive the public service on an in-memory store. A namespace
holds Decisions with record profiles in more than one log, Decisions without a
profile, retained source Documents, and replacement and amendment links
between records. A second namespace and a restricted caller cover authorized
views.

## Backend queries

Covered by the backend query tests.

| Case | Input | Required assertion |
| --- | --- | --- |
| Logs | Several logs across namespaces, with unprofiled Decisions | Logs come back in namespace then log byte order with record counts and per status counts. Unprofiled Decisions are not counted. |
| Empty namespace | A readable namespace with no records | An empty list, complete, with no failure. |
| Ordering | Identifiers `7`, `0007`, `9`, `10`, `0010`, `ADR-9`, `ADR-10` and 64-digit values | Rows follow natural order: `7`, `0007`, `9`, `10`, `0010`, the 64-digit values by size, then `ADR-9` and `ADR-10`. |
| Ordering across pages | Identifiers `1`, `2`, `9`, `10`, `0010` and `11` in pages of three | The first page ends at `9` and the second starts at `10`, with no record skipped or repeated. |
| Filters | Each of status, decided range, decision maker and source state alone, then combined | Each filter narrows as the contract states. A record without `decided_on` never matches a bounded range. |
| Decision makers and participants | A Decision with decision makers and authors, reviewers with verdicts, consulted and informed participants | Rows carry `decision_makers` and the profile participants. A reviewer does not match the `decision_maker` filter. |
| Source states | A matching pin, a changed digest, a missing or hidden Document and no `source` | Current, stale, unavailable and undeclared respectively. |
| Pinned version | A newer version of the pinned Document | The state is unchanged. |
| Stale detail | `GetDecisionRecord` on a stale record | The pinned Document is still returned. |
| Pagination | A log larger than one page | Every record appears exactly once. A token used with another filter, caller or after a change is refused. |
| Filtered pages | A source state filter across pages | The same rows regardless of which page is requested. |
| Detail | A record with all four neighbor relations | The Decision, etag, source Document and every relation are returned in the documented order. |
| History | Three dated revisions | Every revision is listed newest first with its change, and each day answers with the revision in force. |
| History with a missing date | An undated revision between two dated ones | Only days in the gap are unknown, and the undated revision is named. |
| End of a record | A record replaced by another, deprecated with and without a date, or only proposed | It stops applying on the stated day, is unknown without one, and a proposal never applied. |
| Hidden replacement | A replacement the caller cannot see | The outcome is unknown and nothing about the replacement appears. |
| Not found | An absent record, and a wrong namespace, log or identifier | Each is `NOT_FOUND`. |
| Arguments | Missing or malformed namespace, log, identifier, dates, page size, page token and enum numbers | Each is `INVALID_ARGUMENT`. |
| Unreadable profile | A Decision whose profile cannot be decoded | The answer is incomplete with a failure, never a verified empty log. |
| Budget | A scan beyond the catalog work budget | `RESOURCE_EXHAUSTED`, never a truncated answer. |
| Branch | A branch header, and an unknown branch | The branch view is read. The unknown branch is refused. |
| Restricted view | A caller limited to one namespace | Only that namespace's logs and records appear. A hidden record answers as an absent one. |
| Hidden source and neighbor | A source Document and a neighbor in a hidden namespace | The source is unavailable and the neighbor carries only its reference and state. |
| Authentication and role | No credential, an unknown token, and the role table | Unauthenticated calls are refused on every RPC. Each RPC path maps to the reader role. |

## Client, CLI and MCP

| Case | Required assertion |
| --- | --- |
| Client transport | Branch, credential and operational failure codes are preserved for every query. |
| CLI | `list-decision-logs`, `list-decision-records`, `get-decision-record` and `list-decision-revisions` return the fixture. An absent record exits with the not found failure. A malformed request fails before connecting. |
| MCP | `list_decision_logs`, `list_decision_records`, `get_decision_record` and `list_decision_revisions` return the fixture through the served tools. |

## Studio gateway

Covered by the gateway contract and bridge tests.

| Case | Required assertion |
| --- | --- |
| Service | The canonical proto loads with exactly the service's read methods, and every browser query name maps to one. |
| Read only | No mutation field or method is reachable, and a non-read HTTP method is refused. |
| Request fidelity | Every request field survives the serializer. An enum typo is refused before the serializer can coerce it. |
| Decoding | Responses decode with string enums and absent unset fields. `Any` metadata on the record Decision is decoded. |
| Connection | The service shares the existing upstream channel. |
| Credential and branch | A call without a caller credential is refused in passthrough mode. No branch header is sent on baseline. |
| Identifiers | A record identifier with spaces, Unicode and a slash is accepted. |
| Status mapping | `UNIMPLEMENTED` maps to 501 and `NOT_FOUND` maps to 404. |

## Studio pages

Covered by the page tests.

| Case | Required assertion |
| --- | --- |
| Dashboard | Logs are grouped by namespace with counts and a status breakdown, in a real table, and each links to its records. |
| Records table | Replaced, amended, stale and unavailable records are listed in server order with all six columns. |
| Filters | Each filter maps to the request, resets paging and is mirrored in the URL. A reversed date range is named and not queried. |
| Paging | Forward and back use the server tokens. |
| Decision makers | The table shows each row's decision makers. The Decision maker filter maps to the request, resets paging and is mirrored in the `maker` URL parameter. |
| People | The record page groups participants by role with verdicts and dates, and states that a verdict is descriptive. An empty profile says no participants are recorded. |
| Record page | The record is requested by its exact identifiers. The structured Decision sits beside the source in one grid that stacks on narrow screens. |
| Rendered Decision text | Context, rationale, option descriptions and consequence text render as Markdown. Raw HTML creates no element, a `javascript:` or `data:` link has no `href`, external links carry `rel="noopener noreferrer"`, and no `img` is created. Covered by `DecisionMarkdown.test.tsx` and `DecisionRecordPage.test.tsx`. |
| Inert source | Raw is the default: Markdown containing links, HTML and a script tag creates no link, element or script and is shown unchanged. |
| Rendered source | The Raw and Rendered control is a pressed-state button group synced to `?source=`. Rendered creates no script, img or iframe and renders headings and lists. Covered by `DecisionRecordPage.test.tsx` and the native e2e. |
| Board links | The record page links to the Decision on the board with the Inspector focused, to the source Document and to each listed Document. Covered by `board-links.test.ts` and `DecisionRecordPage.test.tsx`. |
| Inspector scope | The "Decision record" section appears only for a Decision and links to the record page. Covered by `Inspector.render.test.tsx` and `AgentMetadataDetails.test.tsx`. |
| Source label | The source status label is marked descriptive only, apart from the native status. |
| Source state | An unavailable source shows no source text and says why. An unknown state is not vouched for. |
| Neighbors | Neighbors are grouped by relation. Record neighbors link to their record page, unavailable ones are shown explicitly, and repeated occurrences are kept. |
| Completeness | An incomplete answer shows a notice with what was found. An incomplete empty answer is never called empty. A complete empty answer says so plainly. |
| Unknown values | An unknown native status or source state degrades to an explicit unknown value. |
| Older server | `UNIMPLEMENTED` says the server does not support decision logs. |
| Missing | A missing log or record reads not found or not visible. |
| Failure | A failure shows its message and recovers on retry. In-flight fetches abort on unmount and when filters change. |
| Addressing | Unusual identifiers are encoded in links. An unaddressable one is shown as text. Hostile URL segments fall back to the Overview page. |
| Branch and history | The branch is forwarded and kept in every link. A past changeset view is refused. |
| Read only | No page offers a control that changes a log or a record. |

## Budget and role coverage

| Assertion | Test |
| --- | --- |
| Output at the catalog budget is admitted and one more is refused, never truncated. | `output_beyond_the_catalog_budget_is_refused_never_truncated` |
| A caller without a role is refused on every Decision log RPC over the wire. No role below reader exists, so this exercises the authorization layer with no principal. | `a_caller_without_any_role_is_refused_on_every_decision_log_rpc` |

All three are in `decision_log_backend.rs`.

## Not covered

- Deployed-browser evidence for the Studio pages. The native e2e
  `decision-log.native.spec.ts` covers dashboard to log to record navigation,
  a filter, rendered structured text, both source views and console errors
  against a real server and NATS, but not a deployed environment, other
  browsers or authenticated access.
