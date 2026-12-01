# Generated glossary contracts

Atlas implements the native profile and agent procedures for extraction and
maintenance. Contract revision and mutation compatibility floors are 30.
[Delivery coverage](generated-glossary-gaps.md) maps the original gaps to the
implementation; [acceptance](generated-glossary-acceptance.md) identifies the
executable checks. Semantic definition quality remains subject to expert review.

## Entries and source evidence

A native [Term](../../proto/trogonatlas/eventmodel/v1alpha1/strategic.proto)
keeps its namespace/slug/version identity, full definition in `doc`, modeled
`embodied_by` references and optional owning Domain. An optional `summary`
provides a short definition for browsing. When supplied, it must be nonblank
and at most 512 UTF-8 bytes. Its optional
[GlossaryEntry](../../proto/trogonatlas/eventmodel/v1alpha1/glossary.proto)
adds generation revision, audience, evidence, next review date, terminology
policy, an optional permitted term-use period and a server-owned review. Terms
without this field remain legal; they are not implicitly generated or reviewed.

Generated entries require nonblank title and definition, explicit generation
revision and audience, and bounded evidence. Each evidence item selects an exact
retained Document, its incarnation UID, SHA-256 of the original retained bytes,
an authored locator and an exact supporting quotation. The backend verifies
key, UID, bytes and quote containment. The locator is descriptive; it is not
independently resolved as a source parser location.

Evidence Documents must share the Term namespace. A Term retains quoted source
text, so this profile keeps that text under the same namespace visibility
boundary as its source. Obtain and retain authorized material in that context
before authoring the candidate. A link grants no permission to fetch content.
Missing, changed and inaccessible sources stay explicit.

Source text must be retained UTF-8 and is read inertly. Code repository/revision
annotations remain provenance assertions. Retained bytes and a matching code
pointer do not verify an external repository checkout, ancestry or the truth of
a definition. The controlled
[source corpus](../../examples/manifests/generated-glossary/sources.yaml)
includes organizational and code snapshots for exercising the procedure.

Source-control ownership cannot supply the native glossary, property bindings,
alternate labels or broader Term on create, or own a Term carrying any of these
as a whole. Supported field-specific updates retain
local glossary state under the existing [source isolation](source-integration-contracts.md)
boundary.

## Alternate labels and broader Terms

`alternateLabels` holds other names for the same Term. Each label must be
nonblank, trimmed, distinct from the title and unique within the Term. The
limit is 32 labels of up to 256 UTF-8 bytes each. ListGlossaryEntries and
ListGlossaryPointers accept an optional `exactLabel`. A match requires the
entire title or alternate label, with case preserved. Atlas selects the
visible context, audience and eligible versions before applying the label
filter. Page tokens bind the selection and filter. Labels serve discovery
only. Giving a name its own usage policy requires a separate Term.

`broaderTerm.id` identifies one exact Term version in the same namespace.
The target must exist and the chain must be acyclic. Exact rich reads and
GetGlossaryDefinition carry the reference. Incoming graph references expose
the narrower Terms. Following the reference is a separate read. Definitions,
audiences, usage policies, bindings and review receipts belong to the Term on
which they were recorded.

## Candidate meaning and review authority

The candidate digest uses shared canonical content with glossary domain
separation. It includes exact Term identity, definition, any authored summary,
alternate labels, a broader Term if supplied, modeled references, property bindings, metadata, owning Domain, source evidence,
generation revision, audience, policy and permitted use period. Review and next-review date
are excluded. Equivalent supported metadata encodings preserve the digest.
Unrenderable metadata has no canonical review identity.

Tenant-defined metadata uses the live type libraries of the Term namespace's
merged branch view, including libraries proposed in the same branch landing.
The namespace and branch selection never broadens to find a missing type.
Review preview, admission, publication checks and full JSON responses use this
same scoped interpretation. Unknown or malformed metadata refuses review before
persistence.
Unknown wire fields inside otherwise known metadata also refuse, including
nested messages and Any payloads, because JSON cannot bind their meaning.
Singular message fragments merge according to protobuf semantics before an Any
payload is interpreted; equivalent fragmented encodings preserve review identity.

ReviewGlossaryTerm requires an authenticated, nonanonymous User principal with
ordinary write authority over the Term namespace. Agent credentials, directory
assignments and lifecycle labels cannot assert review. The caller supplies the
exact Term, current etag, disposition, reason and optional preview flag. The
server records the authenticated actor, time, candidate digest and owner UID.
This authenticates the explicit operation; it does not verify expertise or that
a physical human operated the credential.

ACCEPTED revalidates source evidence and preferred replacement targets.
REJECTED and NEEDS_CHANGES can bind the unchanged stored candidate when those
targets have changed or become unavailable. These negative decisions preserve
the exact meaning and evidence; they do not attest current source validity.
This permits explicit retirement without restoring a deleted source incarnation.

Ordinary writes cannot mint, replace or clear reviews. They may preserve the
same receipt. A correction after NEEDS_CHANGES can change the candidate; the old
receipt then becomes stale until an explicit review binds the new meaning.
A review preview performs checks without persisting authority.

While its current review is ACCEPTED, meaning is immutable at that exact version.
Propose a correction as a new Term version without copying the previous review.
Scheduling changes may
preserve the meaning review. Retiring an accepted version requires an explicit
review disposition before deletion; incoming-reference protection still applies.

An accepted Term must remain renderable for explicit retirement. Type-library
changes cannot remove the descriptors its metadata needs while its recorded
disposition is ACCEPTED, including when that receipt has become stale. Retire the
Term before removing those types. Compatible descriptor changes that alter the
canonical meaning can make a review stale; a receipt does not pin a private copy
of the descriptors. Review admission checks the current descriptor interpretation
again before persisting the receipt.

Land a branch retirement while the required descriptors remain available, then
remove the library. A retained review cannot land using types absent from the
landing's final view. Full JSON inspection of retained retired metadata still
requires its descriptors.

Reviews use existing guarded native writes, history and writer authority.
On a stale etag, refresh and reconsider. After a lost or unavailable response,
read the exact entry and history to reconcile before retrying. A failed response
alone does not prove that no mutation landed. Response-size checks run before
review mutation, leaving headroom for the returned inspection record.
CLI and MCP review preparation checks the exact stored candidate and etag against
its prepared descriptor pool before submission. Receipt rendering reuses that
pool without a post-review network lookup.

## Term property bindings

A Term's `properties` bind its meaning to the fields that carry it in
code-owned shapes. Each
[TermPropertyBinding](../../proto/trogonatlas/eventmodel/v1alpha1/glossary.proto)
names one exact owner: a Schema, Event, Command, ReadModel or Swimlane, whose
`state` supplies the shape. A `PropertyPath` selects the field, descending
through nested and repeated messages with the same resolution as
[business data paths](business-data-contracts.md). `owner_uid` pins the owner's
incarnation. The optional `field_shape` digest pins the field's name, type,
`repeated` and `optional` flags. Documentation and metadata are excluded.
Descriptor-backed pins identify the projected Atlas field type. For example,
both protobuf `int32` and `int64` project to Atlas `Int`.

A binding is a reference from the Term. It never changes the owner, its schema
or the nominal identity of code-owned types. The owner must share the Term's
namespace, because a namespace is one bounded context; relate meanings across
contexts with a separate Term in each. Each owner and path pair appears once.

Writes refuse a binding without an exact owner or path, an owner in another
namespace, a missing owner, an `owner_uid` naming another incarnation, an
unresolved path and a `field_shape` that differs from the current field. A
binding the Term already carried is not checked again on an ordinary write, so
an owner change never blocks unrelated Term edits. Drafts can retain an
unpinned or unevaluable binding. Acceptance checks every binding against the
Term namespace's type libraries on the selected branch and requires a
resolvable, matching shape pin. An expert can still reject unchanged meaning
or request changes when a field has drifted or cannot be checked.

Project validation checks Terms in its namespace scope, including those
outside a model. Model validation and invariant gates check local member Terms.

| Code | Severity | Meaning |
| --- | --- | --- |
| `TERM_PROPERTY_INVALID` | Error | The owner is missing, recreated or in another context, or the path no longer resolves. |
| `TERM_PROPERTY_STALE` | Warning | The bound field's current shape differs from `field_shape`; the finding names the current digest. |
| `TERM_PROPERTY_UNEVALUABLE` | Info | The owner inventory is incomplete, or the field's descriptor is unavailable or exceeds the projection budget. |

GetGlossaryTerm and GetGlossaryDefinition return `bindingHealth` in authored
order. Each result includes the original binding, its current state and a
reason. A current binding matches its pin. A stale binding resolves to a
different shape. An invalid binding has a missing or replaced owner or a
broken path. An unevaluable binding lacks a usable field description. An
unpinned binding resolves but lacks a shape pin. An unevaluable or unpinned
result sets `incomplete`. Binding health can change while the Term's review
receipt, publication and etag remain current.

A binding without `field_shape` never reports shape drift. Reference discovery,
impact classification, guarded deletion and retargeting include bindings.
RetargetReferences pins the new owner's incarnation and, when the binding had
one, its current field shape; it refuses when the target lacks the field.
Impact classification treats a binding as consuming the field at the head of
its path.

The `prepare_term_property_binding` MCP tool and `glossary bind` CLI command
are read-only client helpers over GetEntity. They read the exact stored owner,
return the binding with `owner_uid` and `field_shape` filled in by default,
and report the owner's etag. Set `pinShape` to false for a draft without
a shape pin. Applying, changing or removing a binding is an
ordinary guarded Term write.

## Publication and retrieval

A glossary selection names explicit namespaces and an optional audience.
Without include_unreviewed, the catalog returns the highest version with a
current accepted review for each namespace/slug/audience family. A newer draft
does not displace it. Omitting audience preserves distinct audience families.
With include_unreviewed, historical versions and unreviewed entries remain
inspectable; highest stored version is not an approval policy.

On exact or historical reads, `published` means that the entry has a current
accepted review. The default catalog still selects only the highest such version
in each family; the flag alone does not establish that an older version is the
family's default selection.

Compact indexes carry exact reference, UID, etag, title, any authored summary,
audience, publication selection, state, explanation and next-review date. Fetch
full definitions, policies, review records and evidence by exact reference.
Pagination binds caller visibility, branch, selection and the read revision; a
changed query or read set invalidates its token.

Glossary reads capture a durable native Store marker before loading their scope,
catalog and evidence. They use leader-backed data and recheck that marker, branch
identity and namespace visibility before returning, including on Reader and
Standby processes. A concurrent change refuses the read with ABORTED so the
caller can retry; a deleted branch returns NOT_FOUND. In-flight publication or
unresolved recovery returns UNAVAILABLE. The scan holds no global mutation lock.
See [cross-process read consistency](../explanation/single-writer.md#cross-process-glossary-reads).

For agent bootstrap, ListGlossaryPointers returns only exact Term references,
titles, audiences and states with the same paging, visibility and freshness
boundaries. It refuses include_unreviewed. GetGlossaryDefinition then returns
the selected definition, policy, permitted use period and evidence-resolution
flags without the full Entity, metadata, supporting quotations or review body.
Its owner UID, etag and snapshot revision bind the consumed meaning to the
incarnation and read set. These projections are built before full-record JSON
encoding limits and retain their own response quotas. Use GetGlossaryTerm for
authoring and full evidence inspection; compact responses are not writable
Entities.

Publication and freshness are separate. An accepted definition remains selected
when its evidence changes or disappears, with SOURCE_CHANGED or
SOURCE_UNAVAILABLE and explicit incomplete status where appropriate. REVIEW_DUE
records the declared calendar deadline; it does not fabricate a review.
Review-due evaluation uses the current UTC calendar date. Usage checks also
default to that date unless the caller supplies an explicit `on` date.
Evidence resolution is CURRENT, CHANGED or UNAVAILABLE, independently of expert
review state. Consumers inspect both publication and freshness.

General MCP search also accepts namespace filters, and listing exposes opt-in
latest_versions_only while preserving its all-versions default. These tools do
not replace glossary publication selection.

## Generation and maintenance

The [generation guide](../how-to/generate-and-maintain-a-glossary.md) and
discoverable generate-glossary MCP prompt give an agent the source, authoring,
review, publication and lookup procedure. The agent extracts words and phrases,
including familiar words used in unusual ways, proposes concise contextual
definitions and preserves uncertainty. Backend source checks establish
traceability; expert review determines whether the meaning is useful and correct.

InspectGlossaryRefresh compares evidence, selected source versions and generation
revision without writing. Selecting Document version 2 marks a version-1
citation for reconciliation even while the original snapshot is retained.
Absence from a partial input selection does not authorize deletion.
Failed or partial refresh preserves earlier publication and expert changes.

Record attempts, input coverage, source inventory, candidates, review and
publication results independently in guarded native Documents using the guide.
Preserve an unsuccessful attempt locally when the backend is unavailable, then
reconcile before recording it. A run Document is an attributed record, not
review authority or an apply receipt.

Periodic review uses an externally scheduled agent and the declared review date.
This profile installs no scheduler or remote provider connector. Acquisition is
separate from interpreting supplied, authorized text. Agent context loading
starts with lean published pointers and retrieves only needed compact definitions.
The procedure records both automated refresh and human review cadence, responsible
participants and the next review date. Updating a schedule does not establish
that human review occurred.

## Comparison and terminology policy

CompareGlossaries returns advisory candidates from normalized title and
definition text: different definitions for equal titles, equal definitions
under different titles, and missing counterparts. These lexical comparisons are
not semantic equivalence proofs or Ambiguity rulings. The agent and expert
interpret them with evidence and preserve intentional contextual differences.

A Term policy declares ALLOWED, DEPRECATED or PROHIBITED usage, an optional exact
preferred Term and rationale. Optional calendar boundaries use the half-open
interval [effective_from, effective_until). An absent boundary is open.
Invalid intervals, unknown enums, self-replacements and replacement cycles refuse.
References join discovery, impact, guarded writes, branches, manifests and safe
deletion.

An independent usage_period declares when the term itself may be used, using
the half-open interval [valid_from, valid_until). Either boundary may be absent;
an empty declared period, invalid dates and non-increasing bounds refuse.
Matching use outside that period is PROHIBITED even when no policy is present
or the policy is ALLOWED or inactive. Inside the period, the existing policy
applies normally. This period is reviewed meaning and cannot be changed on a
currently accepted version. Absence leaves the term without this restriction.

Policy applies to the selected published version; an inactive policy does not
fall back to a historical version. The generic descriptive deprecated_on
annotation retains its meaning. A date or label never renames a model entity or
changes implemented application behavior.

CheckGlossaryUsage requires an explicit published audience selection and accepts
either supplied text or a model scope. For supplied text, send `text` and
`textRevision`. It returns word and phrase matches with exact Term references,
UTF-8 byte ranges, rationale and optional preferred reference. Case folding
preserves original byte spans. Explicit exclusions and quoted-text skipping are
bounded; an unmatched quote refuses rather than hiding unchecked text.
Prose matching normalizes whitespace within phrases. CheckGlossaryCodeUsage is
a separate read operation that also recognizes identifier word boundaries in
snake_case, camelCase, PascalCase and acronym names. It returns original UTF-8
spans, including multiword identifier matches, under the same policy, date,
exclusion and work limits. It performs lexical checking, not AST or semantic
analysis. Older servers refuse the new RPC rather than silently using prose
matching.
The text revision is a caller-supplied label echoed in the result. Retain the
checked bytes and their digest in the run record to bind that label to input;
the checker does not resolve or verify an external repository revision.
Stale or unavailable evidence produces an incomplete check instead of a clean
verdict. Suggestions never apply a rename.

### Model vocabulary checks

Send `scope` with an exact slice, storyboard or event model reference, the
published glossary `selection`, and the calendar date `on`. Use a concrete
entity kind and a positive version. Omit `text`, `textRevision`, `exclusions`
and `skipQuoted`. Each selected Term applies only to entities in its own
namespace, including when a model reaches across contexts.

The scan starts at the scope root and follows its forward model references.
It leaves supersession history out of the walk. It reads entity slugs, titles,
and field names from named schemas, swimlane state, and inline or
descriptor-backed payload schemas. It matches titles as prose. In slugs and field
names, it splits on hyphens, underscores and casing boundaries, including
acronym boundaries. A term such as Customer account matches
`customer-account`, `customer_account` and `customerAccount`. A property
path locates a field, and only the field's own name is searched for each match.

Each finding includes the matched spelling and UTF-8 byte range within the
original surface, exact Term reference, usage, rationale and any visible
preferred Term. Its `modelLocation` includes the exact entity reference and a
`slug`, `title` or `fieldName` surface. The field surface is a `PropertyPath`
with segments from the root field to the matched field, including repeated
segments. Within an entity, results list slug, title and then field paths in
name order. Within a surface, byte position and Term identity order the matches.

Slice and event model scopes sort entities by kind, namespace, slug and
version. A storyboard scope lists the storyboard first, then each slice and
its reachable entities in authored slice order, then other reachable entities
in identity order. Slice descendants also use identity order. The optional
`storyboardSliceIndex` is zero-based, so repeated slice or entity occurrences
can be traced to their position.

The server resolves the model and the published glossary within one guarded
read of the baseline or selected branch. `snapshotRevision` binds the resolved
read and policy date. Supply it as `ifSnapshotRevision` on the same request
to require that revision. A mismatch returns `FAILED_PRECONDITION`. A concurrent
change during the read returns `ABORTED`. The pin checks the current view.
Retain the response and exact input references to record a prior check.
Missing or unreadable dependencies, an unresolved payload schema, or stale
glossary evidence can make the result `incomplete`.
Field nesting beyond the supported projection depth is refused explicitly.

Customer copy needs explicit reviewed customer-audience policy entries for
internal terms that should not appear there. Rules are not inferred from a
different namespace or audience, and checking an internal selection does not
certify customer wording. The supplied customer-language-policy source and
connected acceptance demonstrate Booking permitted internally and prohibited
for customer copy, with Pickup slot as the exact customer replacement.

## Studio and authority

Studio provides read-only glossary discovery and exact entry, source and modeled
usage inspection, comparison, freshness and correction handoff. The bridge
forwards caller and branch, requires exact positive versions, refuses historical
glossary requests and exposes no review or authoring operation. Modeled usage
inspection rejects a substituted kind or version.

The copy action communicates exact context and etag to an agent; it is not a
mutation. People inspect and communicate, and agents use governed backend tools.
Ownership, directory membership and cached views grant no additional permission.
Comparison selects the right audience independently and can compare code and
human vocabulary inside the same namespace. Term-use periods are displayed
separately from rule activation and review dates.

## Bounds and failure behavior

| Boundary | Limit |
| --- | --- |
| Context selection | Explicit nonempty selection, at most 32 namespaces |
| Catalog scan and page | 5,000 rows and 32 MiB fetched payload bytes across baseline Entities and complete branch delta records, including retained base/ours snapshots and tombstones; page size at most 500, default 100 |
| Evidence per entry | 32 items; exact quotes at most 16,384 UTF-8 bytes each |
| Generated title / definition | 256 / 16,384 UTF-8 bytes |
| Generation revision / audience | 256 / 128 UTF-8 bytes on generated entries |
| Encoded Term | 1 MiB |
| Property bindings per Term | 64, each path 1 to 32 segments of 1 to 256 UTF-8 bytes |
| Review metadata traversal | Depth at most 32, at most 16,384 message occurrences and 4 MiB cumulative decoded Any payload bytes |
| Evidence traversal | 10,000 examinations and 32 MiB examined encoded content; repeated references count as examinations, while each distinct Document is fetched and charged once per request |
| Source inspection | At most 32 exact Documents and 1 MiB total retained UTF-8 bytes, with the native 256 KiB limit per Document |
| Derived response | At most 3 MiB encoded protobuf and JSON |
| Review preflight | At most 2 MiB of entity JSON plus the binding data repeated in the receipt, checked before mutation |
| Core comparison or usage input | At most 1,000 Terms per input and 8 MiB combined candidate bytes |
| Checked text and match work | 256 KiB text and 16 MiB term/text match work |
| Usage exclusions / findings | At most 1,024 each; comparison output is also bounded |
| Model vocabulary scope | At most 5,000 entity key lookups, 32 MiB read entity bytes, 25,000 reference and traversal occurrences, and 16,384 scanned field occurrences |

Native entity, Document, Store and transport limits still apply. Quotas refuse
explicitly rather than silently truncating or returning an unchecked clean result.
Operational storage/authorization errors remain errors. Missing evidence, known
source changes, incomplete discovery and unavailable infrastructure have distinct
outcomes.
