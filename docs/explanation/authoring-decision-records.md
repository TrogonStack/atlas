# Authoring decision records in Atlas

Status: [approval](#approval), the [revision queries](#revisions),
[generated files](#generated-files) and
[approving by merging](#approving-by-merging-a-pull-request) are implemented.
The rest of this page is proposed. [Architecture decision records](architecture-decision-records.md)
describes the workflow in use until then, where Markdown files are the source
and Atlas plans manifests from them.

## Product intent

Agents write decision records through Atlas, a person approves them, and the
repository holds generated Markdown that people and tools can read without
Atlas.

This applies [backend authority](principles/backend-authority.md) to decision
logs. The files are a projection. An edit made to a generated file is never
read back as a change to the record.

A person or agent should be able to ask:

- Which rules apply now?
- Which rules applied on a given date, and who approved them?
- What changed between revisions, and why?
- Which catalog resources still point at an older revision?

## Life of a record

1. An agent drafts a record, or the next revision of one, on an Atlas branch.
2. Atlas renders the branch as Markdown into a pull request.
3. A person reads the pull request and approves it.
4. Atlas lands the revision and marks the previous one superseded, in one
   changeset.

A record that nobody has approved stays on its branch. Baseline always answers
with the guidance in force.

## Revisions

A revision of a record is a version of its Decision, so revision 2 of `0007`
is version 2 of that Decision family. Its text is the matching version of the
source Document.

| Question | Answer |
| --- | --- |
| What applies now? | The latest version on baseline, which is the one the decision log already lists. |
| What applied on a date? | The version in force that day, from the dates the records state. |
| When is the answer unknown? | When a version that could change the answer has no `decided_on`. Atlas says so and does not guess. |
| What did an old citation mean? | The exact version it names, which stays readable. |

The date is the approval date the record states. It is not the time Atlas
stored the record, which is what [changesets](changesets.md) use for as-of
reads. `ListDecisionRevisions` answers these questions for one record; the
[decision log contract](../reference/decision-log-contracts.md#listdecisionrevisions)
has the exact rules.

### What a landing may do to a history

These questions have an answer only while every landing keeps the revisions in
order. In a namespace that [requires approval](#approval), a merge is refused
with `RECORD_HISTORY_BROKEN` when it would break one of these rules:

| Rule | Reason |
| --- | --- |
| Only the newest revision is in force. The one before it is marked SUPERSEDED in the same merge, and a proposal stays on its branch. | Otherwise two texts claim to apply, or a draft hides the one that does. |
| An approved revision states `decided_on`, and no revision was decided before the one it follows. | The day is known when someone approves. Left out, it can only be guessed later. |
| The text and files an older revision was approved with do not change, and it keeps naming the same text. | A correction is a new version, so an old citation keeps its meaning. |
| An adopted revision stays one. It is deleted only together with its whole record, and retired by marking it DEPRECATED. | A gap, or a status that was never adopted, would claim the revision never applied. |

A landing [without an approver](#landing-without-an-approver) may leave
`decided_on` out, because a bulk load can hold records whose day nobody wrote
down. A later merge can then supersede such a revision without inventing its
day. The other rules still hold. A record that already breaks a rule is not
touched until a merge writes to it, and that merge may repair it.

Numbered rules need no new field. Each rule is a declared anchor of the source
Document, such as `rule-5`, so a Decision or Document can already select one
rule. A revision that drops a rule must not give its anchor to a different
rule.

## Approval

### Why the existing roles are not enough

`MergeBranch` needs the `writer` role, and so does a branch write. An agent
that can draft a record could therefore also land it as ACCEPTED. Baseline
protection sends writers through a branch, but it does not stop them from
merging that branch.

The `admin` role does not solve this either. Agents hold `admin` keys, and the
role grants far more than approving a record.

### Which records need an approver

The operator names the namespaces, with exact names or a trailing wildcard:

```text
--require-approval-namespaces=platform-decisions
TROGON_ATLAS_REQUIRE_APPROVAL_NAMESPACES=platform-decisions
```

Every Decision and Document in those namespaces reaches baseline only through
a merge. An approver approves that merge, or a grant holder lands it
[without an approver](#landing-without-an-approver). `PutEntity`,
`DeleteEntity`, `BatchMutate`, `RetargetReferences`, `DeleteByQuery` and
`RevertChangeset` refuse to touch one on baseline with `APPROVAL_REQUIRED`, for
admins and grant holders as well. All of them keep working on a branch, which
is where a record is drafted, corrected or undone.

Documents count because they hold the text a Decision was approved with, and
the images and other files that text lists as `related_content`. A Decision
whose record profile pins a Document outside these namespaces is refused with
`APPROVAL_SOURCE_UNGOVERNED`, and so is a Document that lists one, since anyone
could rewrite that text or replace that image later. A text that was stored
before the requirement is checked when a Decision pins it. Keep unrelated
documents in another namespace.

### The approver grant

Approving is a separate grant on a principal, listed by namespace in the token
registry:

```toml
[principals.maintainer]
role = "writer"
namespaces = ["platform-decisions"]
approves = ["platform-decisions"]
tokens = ["..."]
```

- No role implies the grant, including `admin`.
- A principal with `kind = "agent"` cannot hold it, and neither can a reader,
  because approving is a merge. The server refuses to start with a registry
  that says otherwise.
- `kind` defaults to `user`, so an agent registered without it is not caught.
  Set `kind = "agent"` on every agent.
- An agent registered that way writes and merges only its owner's branches,
  such as `@alice:adr-0007` for an agent with `parent = "alice"`. An approver
  without a `parent` can merge any branch.

The grant proves which credential approved, not that a person was present. An
agent that can read an approver's credential can approve. Keep that credential
where agents do not run.

### Approving is a merge that names what was read

1. A merge dry run by any writer returns `approval`: the entities that need an
   approver, whether the caller may approve them, and a `digest` of everything
   the merge would land or delete.
2. The approver merges with that value in `approval_digest`.

The merge is refused with `APPROVAL_STALE` when the branch would land anything
else, so nobody approves text they have not seen. The digest depends only on
what lands, so unrelated writes to baseline do not disturb a review.

The draft states its own outcome: status ACCEPTED, `decided_on`, and the
previous revision marked SUPERSEDED with `replaced_by`. The server adds
nothing at approval. What the approver read is what lands, and a file rendered
from the branch is still correct after the merge.

The digest covers content whose type Atlas cannot resolve as the bytes it
holds, so an undeclared annotation neither blocks an approval nor escapes it.

The changeset records the approval next to its author, who is the approver.
Clients cannot set it. Repeating the merge with the same `operation_id`
returns the first result, even though the branch is gone.

### Landing without an approver

Some landings should not wait for an approver, such as a bulk load of existing
records or a broken link. The token registry says who may do that, and where:

```toml
[principals.loader]
role = "writer"
namespaces = ["platform-decisions"]
bypasses_approval = ["platform-decisions"]
tokens = ["..."]
```

The holder merges the branch and gives a reason in `approval_bypass_reason`, or
with `trogon-atlas branch merge <branch> --bypass-approval "<reason>"`.

- No role implies the grant, and `approves` does not either. A merge that gives
  no reason still needs an approver, so nobody bypasses by accident.
- An agent may hold it, unlike `approves`. A bypass never claims that a person
  agreed. Grant it to an agent only where you accept its records unread.
- It applies to a merge only. Direct writes to these records stay refused, so
  every change still arrives from a branch that can be reviewed.
- The changeset records `approval_bypass` with the reason and the digest of
  what landed, and leaves `approval` unset, so a bypass never reads as an
  approval.
- If the server crashes during a bypass before it writes the changeset, and an
  older version without this grant recovers the merge, that changeset shows
  neither an approval nor a bypass. It still names the author. Recover with the
  newer version to keep the reason.

To end a bypass, remove the grant. Records it landed stay as they are, and the
changeset log lists them for a later review.

### What approval does not cover

- `import-git`, `seed` and a restore write to the store without the server's
  policy. They need store access, so treat that access like an approver
  credential.
- Records already on baseline when an operator turns the requirement on stay
  as they are. Nothing marks them as approved.
- Turning the requirement off lifts it for every record in the namespace.

## Approving by merging a pull request

Merging the generated pull request is the approval. The reader gets a familiar
diff and discussion, and Studio stays read-only. The
[guide](../how-to/approve-decision-records-by-merging.md) has the workflow.

| Step | Who acts | Outcome |
| --- | --- | --- |
| The draft is rendered | Its author | The files come with an approval request: the Atlas branch and the digest of what it would land. |
| Pull request opens or updates | Repository workflow | Checks that the files and the digest are what the branch holds now. A hand-edited file fails. |
| Pull request merges | Repository workflow, with the approver credential | Merges the Atlas branch with the digest in the request. |
| Approval fails after the merge | Repository workflow | The run fails and names the reason. Repeating it is safe. |

The request is a file in the repository, so the commit that was merged says by
itself what was approved. A description or a label can change after the review,
and a Git host keeps them outside the history. The file also keeps the link from
a commit to its changeset in Atlas, which records the same digest.

What is left to land is worked out from the requests and from the landings Atlas
recorded, instead of from the event that started the run. A run that failed or was
skipped is therefore made up for by the next one.

The credential is a secret that only a workflow on the main branch can read, so
agents never hold it. Atlas knows nothing about the pull request: the workflow
is one client of `MergeBranch`, and the CLI is another. The Git host decides who
may merge, so the repository must restrict that to its approvers.

## Generated files

`trogon-atlas adr render` writes the log into a repository, one folder per
record with its text, images and other files. The same model state always
renders the same bytes, so `--check` can tell when a file is not what Atlas
holds. The [reference](../reference/decision-record-files.md) has the exact
rules.

### Only the current revision is a file

Git already keeps older text, so each approved revision is one commit with its
own tag, and the generated file links the tags. Older revisions could also be
kept as files next to the current one. They are not, because a search of the
repository would then return rules that no longer apply beside the ones that do,
and a person or an agent could follow the wrong one.

Atlas keeps every revision, so the files can still be generated later if a log
needs them.

### A file belongs to the revision that uses it

An image or a schema is a Document of its own, pinned at an exact version by the
text that uses it. A new version of the file therefore leaves the older revision
as it was approved. An edit in place would change every revision that pins that
version, so [a landing cannot make one](#what-a-landing-may-do-to-a-history) to
a file an older revision uses.

## Data that must survive

The [development policy](wire-compatibility.md#current-development-policy)
allows development data to be recreated. A decision log cannot be, because its
history is the reason it exists. Before a log treats Atlas as its source:

- its namespaces are exempt from that policy
- a restore is tested from a backup, including the changesets that hold the
  approvals

Until then the repository files stay the source.

## Loading existing records

Existing records load once. An agent reads each file and writes the record
through the same tools it will use afterwards, and a person approves the
result. A large log can instead load under
[a bypass](#landing-without-an-approver), which the changeset log keeps apart
from approved records. After that load, the planner is not part of the workflow
for the log.

## Delivery slices

Each slice is reviewable alone and leaves Atlas coherent.

| Slice | Delivers | Complete when |
| --- | --- | --- |
| Approval (shipped) | The grant, the digest on `MergeBranch`, the approval on the changeset and refusals on every write route, with CLI support. | A writer and an admin without the grant are refused on each route, and an approver lands a record. |
| Revisions (shipped, except anchor reuse) | The date query, a revision list per record, anchor reuse checks, and refusing a landing that leaves no single revision in force or omits `decided_on`. | A record with several revisions answers for each date, including an unknown one. |
| Rendering (shipped) | The Markdown renderer and its comparison check. | Rendering twice gives the same bytes, and a hand edit is reported. |
| Pull requests (shipped) | The approval request, the command that lands it and the repository workflow. | A merge approves the revision, and a failed approval can be repeated. |
| Durability | The policy exemption and a tested restore. | A restored server answers with the same revisions and approvals. |
| Loading | A real log moved into Atlas. | Rendered files match the reviewed text of every record. |

## Out of scope

- Editing records in Studio.
- Reading edits back from generated files.
- Approval for entity kinds other than Decision and its source Document.
- Several approvers per record.
