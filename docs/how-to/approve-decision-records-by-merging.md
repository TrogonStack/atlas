# Approve decision records by merging a pull request

Let a merge on GitHub approve a decision record: the pull request shows the
record as files, a check proves that Atlas would land exactly those files, and
the merge lands them.

For why it works this way, read
[Authoring decision records in Atlas](../explanation/authoring-decision-records.md#approving-by-merging-a-pull-request).
For the exact rules, read the
[decision record files reference](../reference/decision-record-files.md#approval-request).

## Before you start

You need:

- a repository that already
  [generates its decision record files](generate-decision-record-files.md)
- the namespaces of the log in `--require-approval-namespaces` on the server
- a principal with the `approves` grant for those namespaces, and no `parent`
- a principal for the check, with the `writer` role, `namespaces` limited to
  those of the log, and no `parent`, so that it sees every draft and every
  landing
- an Atlas server that the repository's runners can reach

## Protect the approval

A merge now approves a record, so whoever can merge can approve.

1. Allow only your approvers to merge into `main`. An agent that uses an
   approver's Git credential can merge, and so can approve. Give agents a
   credential of their own.
2. Create a GitHub environment named `decision-records`, and limit its
   deployment branches to `main`.
3. Store the approver's token in that environment as `ATLAS_APPROVER_TOKEN`. Do
   not make it a repository secret: a pull request can change the workflow, and
   a changed workflow can read those.
4. Store the writer's token as the repository secret `ATLAS_WRITER_TOKEN`.

## Add the workflow

Replace the address and `<commit>`, which is the Atlas commit to build the
command from:

```yaml
name: Decision records

on:
  pull_request:
  push:
    branches: [main]
    paths: [docs/adrs/**, adr.yaml]
  workflow_dispatch:

permissions: {}

env:
  TROGON_ATLAS_ENDPOINT: https://atlas.example.com
  INSTALL: cargo install --locked --git https://github.com/TrogonStack/atlas --rev <commit> trogon-atlas-cli

jobs:
  check:
    if: github.event_name == 'pull_request'
    runs-on: ubuntu-latest
    permissions:
      contents: read
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 2
          fetch-tags: true
          persist-credentials: false
      # A required check has to report on every pull request, so it always runs
      # and does nothing when no record changed.
      - id: records
        run: git diff --quiet HEAD^1 -- docs/adrs adr.yaml || echo changed=true >>"$GITHUB_OUTPUT"
      - uses: bufbuild/buf-action@v1
        if: steps.records.outputs.changed
        with:
          setup_only: true
      - run: $INSTALL
        if: steps.records.outputs.changed
      - run: trogon-atlas --format json adr land --layout adr.yaml --dry-run | tee landing.json
        if: steps.records.outputs.changed
        shell: bash
        env:
          TROGON_ATLAS_AUTH_TOKEN: ${{ secrets.ATLAS_WRITER_TOKEN }}
      # A revision that was replaced before it got its tag never gets one.
      - name: Every revision in force has its tag
        if: steps.records.outputs.changed
        run: |
          jq -r '.data.revisions[] | "adr-\(.record_id)-r\(.revision)"' landing.json |
            while read -r tag; do
              if ! git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
                echo "::error::$tag is missing; run the land job on main again"
                exit 1
              fi
            done

  land:
    if: github.event_name != 'pull_request' && github.ref == 'refs/heads/main'
    runs-on: ubuntu-latest
    environment: decision-records
    concurrency:
      group: decision-records
    permissions:
      contents: write
    steps:
      # The newest commit, so a run that waited lands everything merged so far.
      - uses: actions/checkout@v7
        with:
          ref: main
          fetch-tags: true
      - uses: bufbuild/buf-action@v1
        with:
          setup_only: true
      - run: $INSTALL
      - run: trogon-atlas --format json adr land --layout adr.yaml | tee landing.json
        shell: bash
        env:
          TROGON_ATLAS_AUTH_TOKEN: ${{ secrets.ATLAS_APPROVER_TOKEN }}
      - name: Tag every revision that has no tag yet
        run: |
          jq -r '.data.revisions[] | "adr-\(.record_id)-r\(.revision)"' landing.json |
            while read -r tag; do
              if ! git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
                git tag "$tag"
                git push origin "refs/tags/$tag"
              fi
            done
```

Pin the actions to a commit, as you do in your other workflows. Then require the
`check` job in the rules for `main`.

The tag must match the `revision_url` of your layout. If the repository already
shows records without tags, run the `land` job once before you require the
check. It tags every revision in force on the newest commit.

## Open a pull request

An agent, or you, drafts the record on an Atlas branch. Then render it with its
approval request:

```sh
git switch -c adr-0007-revision-2
trogon-atlas --branch @alice:adr-0007 adr render --layout adr.yaml --request-approval
git add docs/adrs adr.yaml
git commit -m "Retry failed work twice"
```

The command also writes `docs/adrs/0007/.approval.yaml`, which names the branch
and the digest of everything it would land. Commit it with the other files.

After any change to the draft, run the command again. The check fails until the
files and the request match the branch.

## Review it

The files show the text and what the front matter carries. A Decision also has
fields that no file shows, such as its options and consequences. Read them with:

```sh
trogon-atlas branch diff @alice:adr-0007
```

Merge the pull request to approve all of it.

## When a landing fails

The `land` job fails and names the reason, for example that the branch changed
between the last check and the merge. The record is not in force yet: the files
on `main` are ahead of Atlas.

| Reason | What to do |
| --- | --- |
| Atlas could not be reached | Run the job again. |
| The branch changed after the request was written | Render the draft again in a new pull request. |
| It conflicts with what is in Atlas now | Run `trogon-atlas branch update <branch>`, settle each entry it lists with `trogon-atlas branch resolve`, then render the draft again in a new pull request. |
| The branch is gone | Draft it again, or revert the merge. If it did land and Atlas lost the record of it, for example in a restore, delete the `.approval.yaml` file. |

Running the job again is always safe. It lands only what has not landed yet, and
a later merge lands an earlier one that failed for a passing reason.

## Through MCP

An agent can do each step with tools:

1. Write the files from `render_decision_records` with `branch` set to the
   draft.
2. Call `prepare_decision_approval` with the same branch, and write the file it
   returns into the folder of every record it names.
3. After the pull request merges, check that the files still match
   `render_decision_records` for that branch.
4. Call `merge_branch` with `approval_digest` set to the digest in
   `.approval.yaml`. Atlas refuses it when the branch changed since.

The last step needs a credential that may approve, and Atlas never gives that
grant to an agent principal. Let `trogon-atlas adr land` run it after the merge,
or have a person's own session do it.
