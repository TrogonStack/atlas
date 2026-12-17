# How to migrate legacy entity fields into `schema`

Use this repair only when a store with the current layout marker contains
Event, Command or ReadModel rows with retired inline `fields` lists. Current
servers read the `schema` Any. The next write to a row with an inline list
could drop fields that the current protobuf types no longer recognize.

For a store created before the revision 35 namespace split, follow the
[development cutover](ship-a-breaking-proto-change.md#switch-a-development-environment-to-revision-35).
Both startup and field repair refuse the previous layout. Keep the original
store separate. Never change its `_schema` marker by hand.

The `migrate-legacy-fields` command reads baseline entities and branch
deltas directly. It leaves the revision log and layout marker unchanged.

## Stop writers

Run the migration with no server writing to the store. Every rewrite is a
compare-and-set against the revision it read, so a concurrent write makes
the command stop with an error rather than overwrite it; rerun it once the
writer is gone.

## Preview the changes

Point the subcommand at the store the same way the server is configured
(`--store`, `--nats-url`, `--nats-bucket`, or their `TROGON_ATLAS_*`
environment variables). Without `--apply` it only reports and never marks
the store. Pass `--role reader` so the preview never competes for the writer
lease:

```bash
trogon-atlas-server --role reader migrate-legacy-fields
```

Each entity image that would change prints on its own line, followed by a
count of every image seen, by shape:

```text
would rewrite baseline command.acme.place-order.1 (both-equal)
would rewrite baseline event.acme.order-placed.1 (fields-only)
CONFLICT baseline event.acme.order-refunded.1: fields and schema disagree, left untouched
would rewrite branch feature.event.acme.order-placed.1 (base) (fields-only)
would rewrite branch feature.event.acme.order-placed.1 (ours) (fields-only)
summary: empty=1 schema-only=1 fields-only=3 both-equal=1 both-different=1
dry run: nothing written; pass --apply to write
```

| Shape | Meaning | What `--apply` does |
| --- | --- | --- |
| `not-field-bearing` | A kind that never had `fields` | Nothing |
| `empty` | An Event, Command or ReadModel with neither | Nothing |
| `schema-only` | Already migrated | Nothing |
| `fields-only` | Only the retired list | Packs it into an anonymous `Schema` in `schema` |
| `both-equal` | Both, declaring the same fields | Drops the retired list |
| `both-different` | Both, disagreeing | Nothing; reported as `CONFLICT` |

## Apply them

```bash
trogon-atlas-server migrate-legacy-fields --apply
```

A branch delta whose base pointed at a baseline entity this run rewrote is
moved to the new revision, so the branch does not see the migration as a
baseline change.

A successful repair prints `no retired field lists remain`.

## Resolve conflicts

A `CONFLICT` row carries both lists, and they disagree. The command leaves it
untouched, prints `retired field lists remain unresolved` on apply and exits
non-zero. Keep writers stopped until you resolve each conflict.

Rerun with `--keep-schema-on-conflict` to keep each conflicting entity's
`schema` and discard its retired list:

```bash
trogon-atlas-server migrate-legacy-fields --apply --keep-schema-on-conflict
```

If you need values from the retired list, preserve the original bytes and
review the conflicting fields before discarding anything.

## Confirm

Repeat the preview. Check that it reports no rows to rewrite and exits
successfully before restarting writers.
