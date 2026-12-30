# Decision record files

Status: implemented by `trogon-atlas adr render` and `trogon-atlas adr land`.
The guides show them in use: [generate the
files](../how-to/generate-decision-record-files.md) and [approve records by
merging](../how-to/approve-decision-records-by-merging.md).

`adr render` reads one decision log from one Atlas branch, baseline by default,
and compares it with a repository. The same records always render to the same
bytes. It never changes Atlas. Neither command runs Git.

A read takes several requests. The command then compares what it read with the
content hashes Atlas reports, and reads again when they differ. This catches a
change that lands between the requests. Atlas does not read all of its records
at one instant, so a change that lands at the same moment can, rarely, still be
half read. A later run with `--check` then reports the difference. If the log
never settles, the command writes nothing and exits with the code for an
unavailable server.

A write that fails partway leaves the files it already changed. Run the command
again to finish.

## Render options

| Option | Meaning |
| --- | --- |
| `--layout <file>` | Required. The [layout file](#layout-file). |
| `--repository <dir>` | Repository root. Defaults to the current directory. |
| `--check` | Change nothing and list the differences. Cannot be combined with `--prune`. |
| `--prune` | Also delete files in a record's folder that Atlas does not have. |
| `--branch <name>` | Read an Atlas branch instead of baseline. |
| `--request-approval` | Also write the [approval request](#approval-request) of that branch. Needs `--branch` and a credential that may write. Cannot be combined with `--check`. |

| Exit code | Meaning |
| --- | --- |
| 0 | The repository matches Atlas, after writing when `--check` is not set. |
| 1 | It does not match. The output lists why. |
| 5 | The layout is invalid, the log has no visible record, a record cannot be rendered, or a path in the repository cannot be used. Nothing was written. |

Other codes are those of every `trogon-atlas` command.

## Layout file

Unknown keys are rejected.

| Key | Meaning |
| --- | --- |
| `version` | Must be `1`. |
| `log` | Name of the decision log, as in the record profile. |
| `namespace` | Namespace that holds the log's Decisions. |
| `directory` | Directory of the record folders, relative to the repository root. |
| `revision_url` | Optional `https://` address of one revision. `{revision}` is required and `{record_id}` is optional. Without it, older revisions are listed with no link. |
| `states` | Optional names to print for each native status: `proposed`, `accepted`, `rejected`, `superseded`, `withdrawn` and `deprecated`. Without it, the native names are printed. |
| `tag_fields` | Optional tag prefixes that become front matter fields. With `category`, the tag `category:Platform` is written as `category: Platform`. |
| `complete` | Optional, `false` by default. Set it to `true` once every record of the log is in Atlas. A folder with no record then fails the check instead of counting as not loaded yet. |

The native status decides the state. When a status has several names, the
record's `source_status` picks one, and the first is used when it has none. A
`source_status` that is not listed for the record's status is an error, so a
label can never contradict the status.

## Record folder

A record is written to `<directory>/<record_id>/`. The identifier must be usable
as a folder name: letters, digits, `-`, `_` and `.`, not starting with a dot.
Two identifiers that differ only in case are refused, and so is a folder in the
repository whose name differs from a record's only in case.

| Path | Content |
| --- | --- |
| `README.md` | Front matter, the text of the source Document, then the revisions. |
| `assets/`, `references/`, `scripts/` | The Documents in `related_content` of the source Document, byte for byte. |

A related Document needs exactly one `CodeRefAnnotation` whose `path` is inside
the record's folder, under one of those directories. Code references to other
places are ignored. A related Document whose body is an external link has no
file and is skipped. Two files whose names differ only in case, or in how an
accent is encoded, are refused, because some file systems cannot hold both. File
modes are not kept: a new script is not executable.

Files and folders whose names start with a dot are ignored. A symbolic link
anywhere in the path is refused, and so is a name that is not UTF-8.

## Front matter

| Field | Source |
| --- | --- |
| `id` | `record_id` |
| `title` | `title` |
| `revision` | Version of the Decision |
| `state` | `status`, named by `states` |
| `created` | `authored_on`, left out when unset |
| `decided` | `decided_on`, left out when unset |
| `deciders` | Slugs of `decision_makers`, left out when there are none |
| `replaced_by` | `record_id` of the Decision in `replaced_by`, which must be in the same log |
| `tags` | `TagAnnotation`, without the tags that became fields |
| each `tag_fields` entry | The matching tag |

The text must not have front matter or a `## Revisions` section of its own,
because the command writes both. It must not end in a code block or comment that
is still open, which would hide the revisions. It must also match the digest in
the record profile's `source`. A text that was edited without updating that
digest is refused, because the record no longer vouches for it.

## Revisions section

Written from the second revision on, newest first. Each entry has the revision,
its `decided_on` and the Decision's `doc`, which says what changed and why. A
revision after the first needs that `doc`. A revision with no `decided_on` reads
`date unknown`.

## Approval request

`<directory>/<record_id>/.approval.yaml` says what a merge of the files
approves:

| Key | Meaning |
| --- | --- |
| `branch` | The Atlas branch to land. |
| `digest` | The digest of everything the branch would land, as a merge dry run returns it. |

`--request-approval` writes the same request into the folder of every record the
branch changes, once the files match. It is refused, before any file is written,
when the branch lands something that needs an approver and that no record of this
log shows, because the reader of the files would approve it unseen.

The request stays in the repository after it landed. It is left out when files
are compared, because its name starts with a dot.

## Landing

`adr land` lands every request that has not landed yet:

| Option | Meaning |
| --- | --- |
| `--layout <file>` | Required. The [layout file](#layout-file). |
| `--repository <dir>` | Repository root. Defaults to the current directory. |
| `--dry-run` | Change nothing, and say whether every request would land. Any credential that may write can do this. |

A request lands when all of these hold. Otherwise the output names the reason,
and the other requests still land.

- The branch exists and would land without a conflict or a validation error.
- Its digest is the one in the request.
- The files of the records that carry the request are what the branch renders.
- Every record the branch changes carries the request.
- The credential may approve all of it. A dry run does not check this.

The files are compared with the same content that the digest covers. A file that
the branch uses and does not change is compared with the one on baseline. A
branch that changes during the run therefore cannot slip in something else.

A request is done, and not an error, when a changeset in Atlas records a landing
with its digest, approved or [without an
approver](../explanation/authoring-decision-records.md#landing-without-an-approver).
That makes the command safe to repeat, and lets a branch name be used again.
Files that match baseline are not enough, because a Decision has fields that no
file shows. The credential has to see that changeset, so give it no `parent`.

After the landings, every file is compared with baseline, as `adr render
--check` does. A dry run leaves out the records that would land.

| Exit code | Meaning |
| --- | --- |
| 0 | Every request landed or was done, and the repository matches Atlas. |
| 1 | A request cannot land, or the repository does not match. What could land did. |
| 5 | The layout or a request is invalid, a record cannot be rendered, or a path in the repository cannot be used. |

With `--format json`, `landings` and `refusals` list the requests, and
`revisions` lists the `record_id` and `revision` in force of every record.
