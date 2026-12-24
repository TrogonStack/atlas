# Changesets: what landed together, and who did it

Status: **SHIPPED.** Every mutation RPC that writes something records one
changeset. `ListChangesets` pages the log newest first; `GetChangeset`
fetches one by id. Every entity a changeset touched also gets a revision
row holding its content before and after, which is what
`GetEntityHistory` pages and what `RevertChangeset` inverts.

## The problem it solves

The change feed answers "what changed". It never answered three questions
a reviewer asks first:

- **Who did this?** A change event named an entity and a time. The author
  existed only in the git mirror's commit metadata, which is a
  best-effort export, not the system of record.
- **What landed together?** A `BatchMutate` of forty entities produced
  forty independent change events. Nothing said they were one act. Undoing
  or reviewing "that migration" meant reconstructing the grouping from
  timestamps, which is a guess.
- **Is this still here tomorrow?** The change feed is a JetStream stream
  with retention (`changes_max_age`, `changes_max_msgs`). Old events are
  discarded by design. Anything treating the feed as history was building
  on a surface that erases itself.

## The split: the feed is a transport, the log is the record

This is the load-bearing distinction, and the two live in different places
on purpose.

| | Change feed | Changeset log |
|---|---|---|
| Storage | JetStream stream `atlas.changes.>` | KV bucket `trogon-atlas-changesets` |
| Retention | Bounded (age and count) | Unbounded, never pruned |
| Granularity | One event per entity | One record per mutation RPC |
| On publish failure | `StoreError::ChangeEventLost`, KV write stays committed | n/a |
| Purpose | Wake up consumers, drive live views | Answer "who/what/when", durably |

A change event carries `changeset_id` and `author` so a feed consumer can
attribute a change without a second call. **Never treat a non-empty
`changeset_id` on an event as proof the changeset row exists**, and never
treat a missing event as proof nothing happened. The feed drops; the log
does not.

## What a changeset is

```proto
message Changeset {
  string id = 1;                 // UUIDv7, server-minted
  string author = 2;             // authenticated principal, never caller-supplied
  string at = 3;                 // RFC 3339
  string message = 4;            // server-generated, matches the git mirror commit
  string branch = 5;             // empty = baseline
  repeated ChangesetOp ops = 6;  // every entity this RPC actually wrote
  string rpc = 7;                // "PutEntity", "BatchMutate", "MergeBranch", ...
  string operation_id = 8;
  ChangesetValidation validation = 9;  // what was checked when it landed
  ChangesetApproval approval = 10;     // digest the author approved, if any
  ChangesetApprovalBypass approval_bypass = 11;  // reason, when nobody approved
}
```

One mutation RPC, one changeset. `PutEntity` records one op; `BatchMutate`,
`DeleteByQuery`, `RetargetReferences` and `MergeBranch` record one op per
entity that actually moved.

`ProtectEntity` and `UnprotectEntity` record one op of kind `KIND_PROTECTED` or
`KIND_UNPROTECTED`. They change no content, so as-of reads skip them, and
`RevertChangeset` refuses a changeset that contains one: the inverse of
protecting is `UnprotectEntity`, an admin decision, not an undo. A `PutEntity`
from an admin that carries a `ProtectionAnnotation` records its `KIND_PUT` and
`KIND_PROTECTED` ops in one changeset. See [entity protection](entity-protection.md).

`approval` is set when the author approved a merge that needed an approver. It
holds the digest they named, so the log answers who approved a decision record
and exactly what they approved. `approval_bypass` is set instead when the
author landed such a merge without an approver, and holds their reason. The two
are never set together, and crash recovery keeps either. See
[authoring decision records](authoring-decision-records.md#approval).

## Why UUIDv7

A UUIDv7's lexicographic order is its chronological order. That single
property is what makes the log pageable on a KV bucket that has no ordered
range scan: `page_token` is just the id of the oldest row you have seen,
and the next page is everything sorted strictly below it. No secondary
index, no separate timestamp cursor, no clock skew to reconcile.

The id is validated as a lowercase hyphenated UUID before it reaches NATS,
so a caller-supplied id can never become a KV key carrying a subject
wildcard.

## Why the author cannot be spoofed

The author is `Principal.name` from the auth stack, resolved from the
bearer token. The `x-trogon-atlas-author-name` header is accepted only when
no principal is present, which is the un-authenticated development path. A
write that reaches the store outside a mutation RPC (a direct `Store` user,
`migrate-legacy-fields`, a test) mints no changeset at all, and its
change events carry an empty `changeset_id` and `author`. That is the
documented unattributed case, not a bug: inventing an author would be
worse than admitting there isn't one.

## Imports

`trogon-atlas-server import-git` is the one bulk route that writes entities
outside an RPC, and it records changesets so a restore can be inspected and
undone. Each run records baseline changesets with `rpc: "ImportGit"`, at
most 1,024 entities each, and every imported entity gets a revision row.
`seed` already goes through `BatchMutate`, and `trogon-atlas apply` through
the ordinary write RPCs, so both were attributed before.

- **Author.** `unauthenticated`. The command runs outside the auth stack,
  so no principal vouched for it; the `rpc` says where the write came from.
- **What is attributed.** Only entities the import created. An entity
  already in the store is skipped and stays out of the changeset, so
  reverting the import never removes something it did not write.
- **Retries.** A rerun skips everything the first run landed, so it records
  changesets only for what is still missing, and nothing when nothing is.
- **Partial failure.** An entity that fails to import is skipped and named
  in the log. What did land is still recorded, so the changeset describes
  the writes that actually happened.
- **Lost append.** If a changeset cannot be appended after its entities
  landed, the command exits non-zero and names it. Those entities carry
  revision rows that no changeset points to, so they behave as
  unattributed writes until the run is investigated.
- **Namespace registry.** `--restore-namespaces` writes registry rows, not
  entities, and records no changeset.

## What is deliberately not recorded

- **No-op writes.** Re-putting byte-identical content changes nothing, so
  there is nothing to attribute. An empty changeset would be a false audit
  trail.
- **`validate_only` calls.** Nothing was written.
- **Nothing about reads.** The log is a write log.

## What was checked when it landed

A changeset records the validation its write declared, so a reviewer
reading history can tell a change that passed every check from one that
landed while a check was skipped or never ran. Recomputing validation
later answers a different question: it judges the change against today's
rules and today's model, not the ones it was written against.

`validation` holds one of two outcomes:

- **`validated`**: the write reported validation coverage. The receipt
  carries the finding counts by severity, whether coverage was complete,
  the checks that were not, and `rule_catalog_digest`, the identity of the
  rule catalogue that ran. `PutEntity`, `BatchMutate` and `MergeBranch`
  record this.
- **`unvalidated`**: the write declared no coverage, and the receipt says
  so with a reason token instead of claiming zero findings. Deletes,
  bulk rewrites, reverts, branch resolutions, imports and source
  publication record `no_declared_coverage`. A changeset reconstructed
  from a write journal during recovery records `recovered`, because the
  original findings were not journalled.

A changeset written before receipts existed has no `validation` at all.
Readers must treat that as unknown, never as clean.

A check counts as complete only when it completed, or was skipped for a
by-design reason such as not applying to the entity kind. A check skipped
because another suite blocked it, or for any reason the server does not
recognise counts as incomplete, so an unfamiliar state can never read as
a pass.

The rule catalogue digest is a SHA-256 over every rule, prose included,
sorted by code. Any edit to the catalogue, even rewording a description,
yields a new digest. That is deliberately strict: two receipts with the
same digest ran exactly the same catalogue, and nothing weaker is
promised.

Default chosen: writes that declare no coverage record `unvalidated`
rather than zero counts, and unrecognised skip reasons count as
incomplete. Both keep a receipt from overstating what was checked.

### Why the receipt has no snapshot id

A receipt does not name the [snapshot](snapshot-identity.md) the write
produced. Computing one hashes the whole projection, which would put an
O(model) cost on every write. The changeset id already orders the
transition, and an [as-of read](#as-of-reads-the-board-after-a-past-changeset)
followed by `GetSnapshotId` recovers the state on demand when it is
needed.

## Ordering: the writes commit first

`append_changeset` runs *after* the entity writes land. When the append
fails outright the RPC still succeeds (the data is already durable and
reporting failure would misrepresent that), the failure is logged at ERROR
with the changeset id and op count, and `trogon_atlas.changesets.lost`
increments.

What happens next depends on how many entities the mutation wrote.

**Baseline batches are journaled.** Entity persistence, change events,
revision rows and the changeset are four separate writes with no
transaction across them, so a batch records its intent first: a journal
entry, keyed by the changeset id, holding the prior image of every key it
touches. The entry moves through these phases and is deleted when the
changeset lands:

| Phase | Written when | Recovery does |
| --- | --- | --- |
| `planned` | Before the first entity write | Restores every key to its prior image |
| `aborted` | An op failed and the rollback started | Finishes the rollback |
| `committed` | Every entity write landed; the RPC will report success | Republishes the change events, rewrites the revision rows, appends the changeset |
| `published` | Change events and revision rows are written | Appends the changeset |

The rule that decides direction is what the caller was told. Before
`committed` nobody heard the batch succeed, so undoing it keeps the error
the caller got true. From `committed` on the caller may already be acting
on the success, so the only honest repair is to finish it. Either way each
entity converges to applied with its revision, change event and changeset,
or absent, and a gap in attribution is temporary instead of permanent. A
changeset that recovery appended has the message
`<rpc>: <n> change(s), completed by batch recovery`.

This costs one journal write before the batch and two after it, per batch
rather than per entity, which is why it is reserved for batches.

**Single-entity writes are not journaled.** One entity write has nothing
partial to undo, and the residual window stays: a crash between the write
and the append loses **the attribution for one mutation, never the write
itself**. The same holds for `MergeBranch` and for branch batches.

Watch `trogon_atlas.changesets.lost` alongside
`trogon_atlas.store.change_events.lost` and
`trogon_atlas.batch_recovery.unresolved`. A nonzero value means
history has a hole, or for a batch, that recovery has not closed it yet;
it never means a write was lost. `trogon-atlas-server recover-batches
--report-only` lists what is outstanding.

Appends are idempotent on id (`kv.create`, treating `AlreadyExists` as
success), so a retried mutation cannot duplicate a row.

## Branches

A branch write gets a changeset. It never reaches the change feed, the
search index, or the git mirror, so the log is the *only* place "who
changed what on this branch" is answerable. `ListChangesetsRequest.branch`
filters to one branch; an empty value returns everything, baseline and
branches alike.

A `MergeBranch` records a **baseline** changeset (empty `branch`) whose ops
are the entities that actually landed, not the branch's whole overlay. The
branch's own edit history stays under the branch name.

Branches also use the log as a coordinate system. `BranchInfo`
`fork_changeset_id` is the newest baseline changeset at the moment the branch
was cut, and `DiffBranch` answers "behind baseline, by how much" by walking
the log back from newest to that point. Since ids order chronologically, that
is a comparison of two positions rather than a scan of the branch's deltas.
See [branching](branching.md).

## Entity history: the other half of the log

A changeset says what landed together. A revision says what one entity
looked like on either side of that landing. Together they are
`git log <path>`: the log is the index, the revisions are the content.

```proto
message EntityRevision {
  string changeset_id = 1;
  string author = 2;
  string at = 3;
  string rpc = 4;
  string branch = 5;
  EntityRef entity = 6;
  ChangeEvent.Kind kind = 7;
  Entity before = 8;   // absent when the write created the key
  Entity after = 9;    // absent when the write deleted the key
}
```

Rows live in their own unbounded KV bucket, `trogon-atlas-revisions`, keyed
`<base|branch.<name>>.<kind>.<ns>.<slug>.<version>.<changeset_id>`. The
changeset id is the last component, so within one entity's prefix
lexicographic order is chronological and `GetEntityHistory` pages exactly
the way `ListChangesets` does.

**Why both images, rather than a chain.** Storing only `after` and
reconstructing `before` from the previous row assumes the chain is
complete. It is not: revisions exist only for attributed writes, so an
unattributed write in the middle of an entity's life breaks the
chain silently and every `before` after it would be a lie. Each row
carries its own pre-image and is true on its own.

**Why the entities bucket cannot supply the pre-image.** It is `history=1`
by requirement, not by accident: the etag *is* the KV revision, so CAS
depends on the depth being one. Once a delete lands the prior content is
gone from that bucket. The revision row is written from the value the
write path already had in hand, before it overwrote it.

**One row per (entity, changeset).** A batch that writes the same key
twice folds into one row keeping the first write's `before` and the last
write's `kind`/`after`, so a changeset's effect on an entity is always one
pair and its inverse is always one op.

Recording is best-effort with the same posture as the changeset append:
the entity write is already durable, so a failure logs at ERROR and
increments `trogon_atlas.store.revisions.lost` rather than failing the
RPC. For a baseline batch the journal keeps the pre-image, so recovery
rewrites the row from it and the entity's current value. If another write
replaced that value first, the after-image is gone; recovery reports the
key as `superseded` and writes no row rather than inventing one. A branch batch that rolls back purges the rows it already wrote,
because a row pointing at a changeset the failed RPC never appended is a
phantom entry in that entity's history.

## Revert: undo as a forward write

`RevertChangeset` writes the inverse of a changeset as a new changeset.
Nothing is erased and nothing rewinds: the original stays in the log, the
undo joins it, and the undo can itself be reverted. Because the inverse
goes through the ordinary batch write path it validates, records change
events, updates the mirror and search index, and respects baseline
protection and namespace scope like any other write.

The inverse of each op comes from its revision row: `before` present means
put it back, `before` absent means the changeset created the key, so
delete it. Ops unwind newest first.

It refuses in exactly two cases, and refusing is the point:

- **No revision row.** The write carried no changeset attribution, so no
  pre-image was ever recorded and the entities bucket no longer holds one.
  `FAILED_PRECONDITION`. Guessing would write fabricated content.
- **The entity moved on.** Restoring a pre-image discards everything
  written after it. This works at whole-entity granularity, so *any*
  later edit to the same entity overlaps, which is the same condition git
  reports as a revert conflict. `FAILED_PRECONDITION`, naming the entity.
  Revert the newer changesets first.

`dry_run: true` reports the ops it would write and touches nothing.

The branch header chooses where the undo lands, which need not be where
the original landed. Reverting a baseline changeset under
`x-trogon-atlas-branch` stages the undo for review and merge, exactly like
any other branch write. Pre-images are always read from the original
changeset's own log, baseline or branch.

```text
# What has happened to this entity, newest first?
GetEntityHistory(ref: {kind: EVENT, id: {namespace: "shop", slug: "order.placed", version: 1}})
  -> revisions (each with before/after), next_page_token

# What would undoing that changeset do?
RevertChangeset(id: <changeset id>, dry_run: true)  -> ops

# Do it.
RevertChangeset(id: <changeset id>)  -> ops, changeset_id
```

`GetEntityHistory` requires `Reader`; `RevertChangeset` requires `Writer`,
since its targets are a fixed list read off a recorded changeset rather
than a query the caller composes. Both are available as MCP tools
(`get_entity_history`, `revert_changeset`).

## Reference history: when anything started or stopped pointing here

`GetEntityHistory` answers how one entity's content changed. It does not
answer since when that entity has been *referenced* by anything else.
`GetReferenceHistory` is the usage timeline over the ref graph.

The request names a `target` `EntityRef` and a scope: either `namespace`
(referrers whose id carries that namespace) or `project_id` (namespaces the
project currently claims, resolved the same way `ValidateProject` resolves
a project). Events are newest first:

```proto
message ReferenceChangeEvent {
  enum Kind {
    KIND_REFERENCE_ADDED = 1;    // the referrer's ref set gained target
    KIND_REFERENCE_REMOVED = 2;  // the referrer's ref set lost target
  }
  Kind kind = 1;
  EntityRef referrer = 2;
  string field_path = 3;
  string changeset_id = 4;
  string at = 5;
  string author = 6;
}
```

Nothing stores this timeline. The server derives it:

1. Page the baseline changeset log newest to oldest.
2. For every content op whose referrer is in scope and readable, read the
   `EntityRevision` before and after images.
3. Run `outbound_refs` on each image. That enumerator is the ref graph and
   already runs `collect_field_refs` for every field-typed pointer.
4. A field path that points at `target` in the after image and not the
   before image is `KIND_REFERENCE_ADDED`. The reverse is
   `KIND_REFERENCE_REMOVED`.

The read is baseline only. A branch header is `INVALID_ARGUMENT`. A
missing revision row on an in-scope content op is `FAILED_PRECONDITION`,
the same refusal an as-of read makes when it cannot rewind.

**Cost.** Each call inspects at most 1,000 in-scope baseline changesets,
the bound `GetEventModelProjection` as-of reads already enforce
(`MAX_REWIND_CHANGESETS`). When that window fills, the response carries
`next_page_token` and the next call continues. Per query the work is
O(changesets in the window × refs per revision), plus the log pages to
walk it. That is the same design-time model-store posture as
`get_entity_history`: fine while history is a design record, and the
intended later exit is a read-optimised projection of the log, not a new
index on the KV bucket.

An untyped storyboard slice ref matches a slice-kind target with the same
id. The walk does not rebuild the snapshot at each changeset, so it cannot
probe which slice kind that id named then.

```text
# When did anything in this namespace start or stop referencing the schema?
GetReferenceHistory(
  target: {kind: SCHEMA, id: {namespace: "shop", slug: "product", version: 1}},
  namespace: "shop")
  -> events (REFERENCE_ADDED / REFERENCE_REMOVED), next_page_token
```

`GetReferenceHistory` requires `Reader`. The MCP tool is
`get_reference_history`.

## As-of reads: the board after a past changeset

`GetEventModelProjection` takes `as_of_changeset`. With it set, the
response is the model and its closure as they stood right after that
changeset landed. The changeset's own writes are in the view; every later
write is not.

Nothing stores the past as a whole, because the entities bucket keeps one
revision per key. The server derives it instead:

1. Page the baseline changeset log from newest down to the target.
2. For each newer changeset, read the revision row of every op in a
   namespace the caller can read. Ops in other namespaces are skipped,
   and a changeset with none of the caller's ops is skipped whole.
3. Start from the current baseline and put back each key's `before`.
   `before` absent means a later changeset created the key, so it is
   removed. When several changesets touched one key, the oldest one's
   `before` wins.
4. Resolve the event model from that rebuilt set, then walk its closure
   as usual. Namespace visibility applies to the result.

The read is baseline only. A branch header is `INVALID_ARGUMENT`, and so is
a changeset that landed on a branch. An unknown id is `NOT_FOUND`, and so is
a changeset on a branch the caller cannot see, the same as `GetChangeset`.

**Cost.** O(changesets since the target × their ops) revision reads, plus
the log pages to find the target. The walk stops after 1,000 newer
changesets in the caller's namespaces with `FAILED_PRECONDITION`, so an old target fails fast instead
of holding the request open.

**Gap: unattributed writes.** A write that minted no changeset
(direct `Store` use, `migrate-legacy-fields`) left no revision row and
no place in the log. It cannot be rewound, so its effect shows through in
every as-of view. A newer changeset with a missing revision row (for
example one whose batch recovery reported the key as `superseded`) makes
the read `FAILED_PRECONDITION` rather than return a board that never
existed.

```text
# The board as it was right after this changeset.
GetEventModelProjection(id: {namespace: "acme", slug: "checkout", version: 1},
                        as_of_changeset: <changeset id>)
```

The MCP tool `get_event_model_projection` takes the same `as_of_changeset`.

### As of an instant

`as_of_time` takes an RFC 3339 instant instead of an id. The server turns it
into a changeset, then reads exactly what `as_of_changeset` would read for
that changeset, and returns the id it chose in the response's
`as_of_changeset` so the caller can pin the same view later.

The instant picks a position in the log; it does not reconstruct a clock.
A UUIDv7 id carries the millisecond its RPC minted it, and the chosen
changeset is the newest baseline changeset with an op in a namespace the
caller can read whose millisecond is at or before the instant. That keeps
the view defined by log order, the same order every other as-of rule uses,
rather than by comparing timestamps written by different processes.

- **Precision.** Milliseconds. A sub-millisecond part is truncated, so every
  changeset minted in the instant's millisecond is in the view.
- **Boundary.** Inclusive: a changeset minted in the instant's millisecond is
  in the view; one minted a millisecond later is not.
- **Equal timestamps.** Several changesets minted in one millisecond keep
  their id order, so the newest of them is chosen and all of them are in the
  view, matching `as_of_changeset` for that newest id.
- **Other owners.** A changeset with no op the caller can read is never
  chosen, so the response cannot name another owner's changeset. Leaving it
  out does not change the caller's view, which is narrowed to readable
  namespaces anyway.
- **Branches.** Baseline only, under the same rule as `as_of_changeset`.
  Sending both fields is `INVALID_ARGUMENT`.
- **The future.** An instant later than the server clock is
  `INVALID_ARGUMENT`. Its answer would change as writes keep landing, so it
  could not name a state.
- **Before the log.** No readable changeset at or before the instant is
  `FAILED_PRECONDITION`. The state before the first recorded changeset may
  include unattributed writes, which the log cannot place in time.
- **Cost.** One extra walk of the log from newest down to the chosen
  changeset, under the same rewind cap.

```text
# The board as it was at the end of a review meeting.
GetEventModelProjection(id: {namespace: "acme", slug: "checkout", version: 1},
                        as_of_time: "2026-10-01T17:30:00Z")
  -> projection, as_of_changeset: <the changeset it resolved to>
```

The MCP tool `get_event_model_projection` takes `as_of_time` too, and only
after the server advertises `as_of_time`. An older server would ignore the
field and return the current model.

## Cost, and when to move off this

`list_changesets` scans the bucket's keyspace per page, keeping at most
`limit` keys in memory (a bounded top-N selection, since JetStream KV
offers no filtered or ordered scan). Memory is bounded; time is O(total
changesets) per page. A `branch` or `namespace` filter that rejects most
records needs several such scans to fill one page, so a rarely touched
namespace pays the most.

`get_entity_history` carries the same caveat and worse: with no ordered
range scan, answering for one entity enumerates the whole revision
keyspace. Memory stays bounded by the page size; time is linear in the
store's total recorded history, not in that entity's own.

`get_reference_history` is that cost one step further out: each page walks
the changeset log and reads a revision per in-scope op, capped at 1,000
changesets per call.

That is fine for a design-time model store and will not stay fine forever.
When history outgrows it, project the log into a read-optimised store
rather than adding an index to the KV bucket: the bucket is the record,
and the record should stay simple.

## Using it

```text
# What happened most recently?
ListChangesets(page_size: 50)
  -> changesets (newest first), next_page_token

# Walk further back.
ListChangesets(page_token: <id of the oldest row you have>, page_size: 50)

# Only this branch.
ListChangesets(branch: "checkout-redesign")

# Only changesets that touched this namespace.
ListChangesets(namespace: "acme.orders")

# Attribute a change event you saw on the feed.
GetChangeset(id: <event.changeset_id>)
```

Both are available as the `list_changesets` and `get_changeset` MCP tools,
and both require the `Reader` role: the log exposes nothing a Reader could
not already see by listing entities, plus the author of each write.

## Related

- [Branching](branching.md): where branch changesets come from.
- [Snapshot identity](snapshot-identity.md): names a *state*; a changeset
  names a *transition*. They compose, and neither replaces the other.
- [Authorization](authorization.md): where the author comes from.
