# Decision record files

Status: implemented by `trogon-atlas adr render`. The
[how-to guide](../how-to/generate-decision-record-files.md) shows it in use.

The command reads one decision log from one Atlas branch, baseline by default,
and compares it with a repository. The same records always render to the same
bytes. It never changes Atlas, and it does not run Git.

A read takes several requests. The command then compares what it read with the
content hashes Atlas reports, and reads again when they differ. This catches a
change that lands between the requests. Atlas does not read all of its records
at one instant, so a change that lands at the same moment can, rarely, still be
half read. The next run with `--check` then reports the difference. If the log
never settles, the command writes nothing and exits with the code for an
unavailable server.

A write that fails partway leaves the files it already changed. Run the command
again to finish.

## Options

| Option | Meaning |
| --- | --- |
| `--layout <file>` | Required. The [layout file](#layout-file). |
| `--repository <dir>` | Repository root. Defaults to the current directory. |
| `--check` | Change nothing and list the differences. Cannot be combined with `--prune`. |
| `--prune` | Also delete files in a record's folder that Atlas does not have. |
| `--branch <name>` | Read an Atlas branch instead of baseline. |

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
