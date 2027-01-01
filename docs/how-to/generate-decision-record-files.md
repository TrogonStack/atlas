# Generate decision record files from Atlas

Write a decision log that lives in Atlas into a repository as Markdown, so
people can read, search and diff it without Atlas. Then check in CI that nobody
edited the files by hand.

For why the files are a projection, read
[Authoring decision records in Atlas](../explanation/authoring-decision-records.md).
For the exact rules, read the
[decision record files reference](../reference/decision-record-files.md).

## Before you start

You need:

- records in Atlas that carry a
  [record profile](../reference/decision-record-profile-contracts.md) with a
  source Document in `text/markdown`
- a credential with the `reader` role, in `TROGON_ATLAS_AUTH_TOKEN`
- a checkout of the repository

## Describe the layout

Add a layout file to the repository. It says which log the repository shows and
how it names things:

```yaml
version: 1
log: platform
namespace: platform-decisions
directory: docs/adrs
revision_url: https://github.com/example/platform/tree/adr-{record_id}-r{revision}/docs/adrs/{record_id}
states:
  proposed: [Reviewing, Draft]
  accepted: [Approved]
  rejected: [Rejected]
  withdrawn: [Withdrawn]
  superseded: [Replaced]
  deprecated: [Withdrawn]
tag_fields: [category]
```

## Write the files

From the root of the repository:

```sh
trogon-atlas adr render --layout adr.yaml
```

Each record gets a folder named after its identifier, with a `README.md` and
the record's other files. Commit your own work first: the command replaces what
is in a record's folder, including a version you wrote by hand before the record
was in Atlas.

Folders whose records are not in Atlas are left alone, so a log can move one
record at a time. After the last one has moved, add `complete: true` to the
layout. The check then fails for any folder that Atlas does not have.

If the command lists a file as `not in Atlas`, someone added it to the folder by
hand, or it was left out when the record was loaded. Attach it in Atlas to keep
it, or delete it with `--prune`.

## Add an image or another file

1. Create a Document with the file's bytes in `retainedContent`, in a namespace
   that [requires approval](../explanation/authoring-decision-records.md#which-records-need-an-approver).
   When the record needs approval and one of its files does not, the merge is
   refused.
2. Give it a `CodeRefAnnotation` whose `path` is where the file belongs, such as
   `docs/adrs/0007/assets/flow.png`.
3. List it in `relatedContent` of the Document that holds the record's text.
4. Link it from the text with a relative path, such as
   `![Message flow](./assets/flow.png)`.

To change a file that an earlier revision already uses, create a new version of
its Document. In a namespace that requires approval, an edit in place is
refused, because it would also change the earlier revision.

## Review a draft as files

Render the Atlas branch that holds the draft into a Git branch:

```sh
git switch -c adr-0007-revision-2
trogon-atlas --branch @alice:adr-0007 adr render --layout adr.yaml
git diff
```

After the draft lands in Atlas, the same files match baseline, so what was
reviewed is what landed. To let the merge of these files land the draft,
[approve decision records by merging](approve-decision-records-by-merging.md).

## Check the files in CI

```sh
trogon-atlas adr render --layout adr.yaml --check
```

The command changes nothing. It exits 1 and lists every file that is not what
Atlas would write.

## Keep a link to every revision

Give each approved revision its own commit, and tag that commit with the name
that `revision_url` uses:

```sh
git tag adr-0007-r2
git push origin adr-0007-r2
```

The `Revisions` section of a record links its older revisions through those
tags. `git log -- docs/adrs/0007` shows what changed between them.

## Through MCP

`render_decision_records` takes the text of the layout file and returns the
same files, with a path, size and SHA-256 digest for each. Atlas cannot see the
repository, so the agent writes the files and compares them:

1. Call it with `include_content` set to `false`, and compare each digest with
   the file in the repository. Stop here when none differ: an empty
   `record_ids` returns the whole log.
2. Call it again with `record_ids` set to the records that differ, and write
   their files.
3. Report files in those folders that the result does not list, and leave them
   in place: someone may have added them by hand. Delete them only when you
   were asked to prune, and never a name that starts with a dot.
