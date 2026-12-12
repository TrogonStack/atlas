# Plan architecture decision records from Markdown

Turn a directory of Nygard or MADR decision records into Document and
Decision manifests, review what the planner could and could not map, then load
the result through the guarded `apply` path. The planner runs offline and
writes files. It never changes a server.

For the model behind this, read
[Architecture decision records](../explanation/architecture-decision-records.md).
For what the loaded records look like, read the
[record profile contract](../reference/decision-record-profile-contracts.md).

## Before you start

Every planned Decision needs at least one catalog subject, and any Person or
Team you name as a decider must already exist. Subjects, Persons and Teams are
ordinary entities; apply them first.

Plan from the repository root with relative paths. The source path is recorded
in each Document's `CodeRefAnnotation` exactly as you pass it, so a different
working directory plans a different path and a different manifest.

A log belongs to one namespace, the one you pass as `--namespace`. Plan the
log into that namespace on every run. A log that several teams share still
lives in one namespace, and its records point at subjects in other namespaces
through the mapping file. Planning one log into two namespaces makes two
separate sets of records.

## Write the mapping file

The Markdown cannot say which catalog entity a decision concerns, which
consequences are benefits, costs, risks or neutral effects, or who a decider
name refers to. A mapping file, kept beside the source, supplies those. It is
versioned YAML:

```yaml
version: 1
repo: platform-docs
subjects:
  - kind: domain
    namespace: platform
    slug: delivery
    version: 1
records:
  "0004":
    subjects:
      - kind: component
        namespace: platform
        slug: orders
        version: 2
    status: accepted
    consequences:
      "1": benefit
      "2": cost
people:
  Ada Lovelace:
    person: {namespace: platform, slug: ada, version: 1}
  Platform Team:
    team: {namespace: platform, slug: platform-team, version: 1}
  Grace Hopper:
    person: {namespace: platform, slug: grace, version: 1}
external_records:
  "12": {namespace: platform, slug: platform-12, version: 1}
```

| Key | Meaning |
| --- | --- |
| `version` | Must be `1`. |
| `repo` | Repository name in the source reference. Defaults to the log name. |
| `subjects` | Default subjects for every record. Each names an entity kind, namespace, slug and exact version. |
| `records.<id>.subjects` | Subjects for one record, replacing the default. The key is the record identifier as the planner reports it. |
| `records.<id>.status` | A native status chosen by the reviewer: `proposed`, `accepted`, `rejected`, `superseded`, `withdrawn` or `deprecated`. It replaces the status the source label maps to. |
| `records.<id>.consequences` | One-based consequence position to `benefit`, `cost`, `risk` or `neutral`. |
| `people` | A name as written in the source to exactly one of `person` or `team`. One directory resolves deciders, consulted and informed names. |
| `external_records` | A record number that appears in a link but is not among the source files, to the exact Decision that already exists. |

Unknown keys are rejected. A blank or absent mapping is an empty one: every
record that needs reviewer input is then left out and reported.

### Choose the default subject

Every Decision needs a subject, and many records concern the whole system
rather than one Component. Give the log a default in `subjects`: the Project,
or the top-level Domain, that stands for the system the log describes.

Using the default is a deliberate claim that the record governs that entity.
When a record governs something narrower, name it in
`records.<id>.subjects` instead. The default never relaxes the subject
requirement: a record with no default and no subjects of its own is left out
as a `subjects` gap.

## Run the plan

```sh
trogon-atlas adr plan --log platform --namespace platform \
  --source docs/adr --mapping docs/adr/mapping.yaml --output decisions.yaml
```

`--source` takes files or directories and repeats. A directory contributes its
`*.md` files, not recursively, in name order. The planner reads at most 500
files and 8 MiB of text in total; an MCP call is limited to 4 MiB of files and
mapping together. Beyond a limit the run fails before planning, and nothing is
truncated.

The planner does not follow symbolic links. A link named as `--source`, or a
`*.md` link inside a source directory, is not read. The report lists each one
under "Skipped sources", or in `skipped_sources` as JSON. To plan that file,
name its real path or copy it into the log.

The report prints as text. Add `--format json` for the same report as data.
The command exits 0 when it planned, even if it left records out; read the
report to see them. It exits 5 when the request itself is unusable, such as a
bad log name, an invalid mapping or an unreadable file.

The MCP tool `plan_decision_records` does the same from file names, file
contents and optional mapping text, and returns the manifests and the report.
The CLI writes `--output` and the tool returns the manifests as text.

## Read the report

The report has these parts:

- **Planned records.** Each shows the template found (`nygard`, `madr` or
  `other`), the source status, the native status it maps to, and the Decision
  and Document it will create. Every planned value is marked
  `source-derived`, `reviewer-supplied` or `planner-structured`. The last
  marks values the planner had to shape, such as the single option it creates
  from a decision text with no listed options. A record with one
  planner-structured option means the source did not record its alternatives,
  not that there were none.
- **Left out.** Each record that cannot be planned lists every gap, with the
  field and what to supply. A gap is reported, never guessed.
- **Left out because a record they depend on is left out.** A record that
  amends or is replaced by a left-out record is left out too, until that record
  is planned.
- **Unused mapping entries.** Entries that match nothing, usually a mistyped
  record identifier.
- **Skipped sources.** Symbolic links the planner did not read.

Planned and left-out records are listed in natural identifier order, so `9`
comes before `10`.

The gap classes are `subjects`, `consequence_kinds`, `unmapped_status`,
`unresolved_links`, `missing_required_text`, `unusable_identifier`,
`oversized_content` and `invalid_content`. Fix the source or the mapping, then
run the plan again.

A record whose source status is superseded is planned as SUPERSEDED only when
the replacement chain inside the plan ends at an ACCEPTED or DEPRECATED
Decision, or at a stored record from `external_records`. A replacement outside
the plan comes only from `external_records`.

A source status of `Deprecated` maps to DEPRECATED. The record keeps its
selected option and consequences and has no replacement. A deprecated record
that also names a "Superseded by" link is left out as an `unmapped_status` gap,
because the source does not say which status holds. Choose `superseded` or
`deprecated` with `records.<id>.status`.

A MADR consequence that starts with "Good, because" is a benefit, "Bad,
because" is a cost and "Neutral, because" is neutral. Any other consequence
needs a kind in `records.<id>.consequences`; the planner never guesses one.

The planner is offline. It cannot see the store, so references through
`external_records`, subjects, deciders, participants and the replacement
chain of an external record are listed as unchecked. Admission checks them at
`apply --dry-run`.

## Links between records

A "Superseded by" or "Amends" link is matched by its target file. A relative
link to a file in the plan names that record. Otherwise the number the file
name starts with decides, in the plan or in `external_records`, and the link
label is not read for numbers. An absolute URL is not a file reference. A link
with no numbered file falls back to the numbers in its label or text, and only
when they name exactly one record. If they name several, the record is left
out as an `unresolved_links` gap that lists the candidates. Link the numbered
file to resolve it.

A number in a label or text matches a record identifier only as spelled. With
the file name number as the identifier, the label `ADR 5` does not find record
`0005`; write `ADR-0005` or link the file. The fallback does not compare
numeric values, because dates and other numbers in status text would then
match records.

## Identifiers

The record identifier is the number the file name starts with, kept as
written: `0005-use-event-sourcing.md` is record `0005`. Tools name files by
number and keep that name, while a heading is text a person may renumber.
Only a file whose name has no leading number takes the number in a Nygard
heading, such as `12` from `# 12. Title`.

The identifier must be 1 to 64 ASCII digits, and leading zeros stay part of
it. These records are left out as an `unusable_identifier`:

- A file with no number in its name or its first heading.
- A number that is not 1 to 64 ASCII digits.
- A heading number whose value differs from the file name number, such as
  `0005-x.md` with `# 6. X`. The detail names both numbers; change one. A
  heading `# 5. X` in `0005-x.md` agrees, because both name the number 5.
- A number claimed by more than one file. Spellings with the same value
  collide too: `0007-a.md` and `7-b.md` name the same record, so both are left
  out and the detail names both spellings and both files.

The Decision and the Document both get the slug `{log}-{record_id}` in the
namespace you name, at version 1. Retitling a record or moving its file keeps
its identity. The log name must be a valid identifier component and short
enough that the slug stays within 200 characters.

Option identifiers are UUIDs derived from the namespace, the slug and the
option position, never from content, so an edited record keeps them. Connection
identifiers are not planned; the client mints them on first apply and adopts
the stored ones afterwards.

## Dry-run and apply

```sh
trogon-atlas apply -f decisions.yaml --dry-run
trogon-atlas apply -f decisions.yaml
```

The dry run runs admission without storing anything. Review its findings with
the report, then apply. The plan is one atomic batch.

## Re-run after edits

Plan again from the same working directory and apply again. Input that did not
change produces byte-identical manifests, and applying them changes nothing. A
changed file plans the same Decision and Document with the new body and
digest.

One case is rejected at the dry run: adding an option to a record that is
already stored. Options are matched by their derived identifiers, and the
server does not accept a new option identifier on an existing record in this
path.

Dropping a file from the source does not delete anything. A record left out of
a later plan stays where an earlier run put it.
