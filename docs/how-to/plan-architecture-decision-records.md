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

## Write the mapping file

The Markdown cannot say which catalog entity a decision concerns, which
consequences are benefits or costs, or who a decider name refers to. A mapping
file, kept beside the source, supplies those. It is versioned YAML:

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
| `records.<id>.status` | A native status chosen by the reviewer: `proposed`, `accepted`, `rejected`, `superseded` or `withdrawn`. It replaces the status the source label maps to. |
| `records.<id>.consequences` | One-based consequence position to `benefit`, `cost` or `risk`. |
| `people` | A name as written in the source to exactly one of `person` or `team`. One directory resolves deciders, consulted and informed names. |
| `external_records` | A record number that appears in a link but is not among the source files, to the exact Decision that already exists. |

Unknown keys are rejected. A blank or absent mapping is an empty one: every
record that needs reviewer input is then left out and reported.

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
  from a decision text with no listed options.
- **Left out.** Each record that cannot be planned lists every gap, with the
  field and what to supply. A gap is reported, never guessed.
- **Left out because a record they depend on is left out.** A record that
  amends or is replaced by a left-out record is left out too, until that record
  is planned.
- **Unused mapping entries.** Entries that match nothing, usually a mistyped
  record identifier.

The gap classes are `subjects`, `consequence_kinds`, `unmapped_status`,
`unresolved_links`, `missing_required_text`, `unusable_identifier`,
`oversized_content` and `invalid_content`. Fix the source or the mapping, then
run the plan again.

A record whose source status is superseded is planned as SUPERSEDED only when
the replacement chain inside the plan ends at an ACCEPTED Decision or at a
stored record from `external_records`. A replacement outside the plan comes
only from `external_records`.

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

## Identifiers

The record identifier is the number in a Nygard heading (`# 7. Title`), else
the leading digits of the file name. It must be 1 to 64 ASCII digits. Leading
zeros count: `0007` and `7` are different records. A file with no number, a
number that is not digits, or a number claimed by two files is left out as an
`unusable_identifier`.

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
