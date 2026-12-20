# Comment on a pull request with Atlas artifacts

Use the Atlas PR artifacts Action to give reviewers a link to the interactive
Event Model, the Markdown change assessment, or both. Each successful run
updates a single comment for the publishing account on that pull request.
The comment includes the reviewed commit and a link to the workflow run.

## Choose what to share

[Preview the artifacts locally](publish-a-pr-assessment.md) for an open,
non-draft GitHub.com pull request from the same repository. Pair the PR
with its Atlas model branch explicitly. The Action does not infer the
branch, domain or model from changed files.

- For a board, set `board-preview-id` to the reviewed preview ID. Set
  `domain` and `event-model` to the exact `namespace/slug@version` IDs you
  previewed. The comment names both and shows change counts, including
  conflicts when present. Counts include changes to the model itself and
  members entering or leaving the board.
- For an assessment, set `assessment-preview-id` to its own reviewed
  preview ID. Omit the board inputs, including `studio-runtime`, for an
  assessment alone.
- For automatic publication on every eligible run, set the corresponding
  preview ID input to `auto`. Use this only for a scope approved for ongoing
  disclosure. Anyone who can read the board can see both revisions,
  including removed and unchanged members.

Omitting both preview IDs stops the run. A reviewed ID binds the PR
revisions, model state and content. After a change, preview again and
update the ID before approving publication.

## Prepare a trusted runner

The `atlas-review` label routes jobs to matching runners. Environment
approval applies only to jobs that declare the environment. Another job
in the same repository can request the label without that approval
unless a runner group restricts access.

Provision a fresh, isolated self-hosted Linux runner for each job and
destroy it afterward, even on failure or cancellation. Keep credentials
out of the image and grant the runner no standing access to Atlas.
Never share writable tools, workspaces or caches across jobs. Otherwise
an earlier job could replace the CLI before an approved run uses it.

Install Bash, Python 3.10 or newer, mise and GitHub CLI (`gh`). Ensure
the approved job can reach the Atlas endpoint. Build the CLI and viewer
from the same trusted Atlas commit you pin in the workflow. Run these
commands in that checkout when preparing the runner image.

```sh
(cd rsworkspace && mise exec -- cargo build --release --locked -p trogon-atlas-cli)
(cd tsworkspace && mise exec -- pnpm install --frozen-lockfile)
(cd tsworkspace/webapps/studio && mise exec -- pnpm run build:review)
```

Place the resulting `trogon-atlas` binary on `PATH`. For a board, install
`review.js` and `review.css` from `tsworkspace/webapps/studio/dist/review`
in a trusted directory. Set `STUDIO_RUNTIME` to its absolute path. Leave
`TROGON_ATLAS_BRANCH` unset.

## Configure the workflow

Create a protected GitHub environment named `atlas-review` with required
reviewers. Set the repository variable `ATLAS_PR_NUMBER` to the PR number.
Set the remaining variables in the environment for that PR. Use nonsecret
values for these inputs because the runner can display them in the job log.
For multiple PRs, supply a trusted per-PR mapping for the model branch,
selectors and approvals.

If Atlas requires authentication, store the credential as the `ATLAS_TOKEN`
environment secret and set `ATLAS_ENDPOINT` to a trusted `https://` URL.
The Action refuses a token over plaintext before starting the CLI.
For a board alone, use a reader with access to both
snapshots, the branch diff, domain listing and Event Model projection.
An assessment calls `MergeBranch` in dry-run mode. The server requires a
writer authorized for the branch and affected namespaces even though the
command leaves the model unchanged. Omit `assessment-preview-id` to keep
the job read-only on Atlas.

Replace `<full-reviewed-commit-sha>` with the full Atlas commit ID and
assign the `atlas-review` label to the prepared runner. Review changes to
the workflow before approving the job. Keep PR code, branch names and
comment text out of the publisher's configuration. The job needs no
checkout and uses the built-in GitHub token by default.

```yaml
name: Atlas model review
on:
  pull_request:
    types: [opened, synchronize, reopened, ready_for_review]

permissions:
  pull-requests: write

concurrency:
  group: atlas-review-${{ github.event.pull_request.number }}
  cancel-in-progress: false

jobs:
  review:
    if: >-
      github.event.pull_request.head.repo.id == github.event.repository.id &&
      !github.event.pull_request.draft &&
      github.event.pull_request.number == vars.ATLAS_PR_NUMBER
    environment: atlas-review
    runs-on: [self-hosted, linux, atlas-review]
    steps:
      - uses: TrogonStack/atlas/.github/actions/pr-artifact@<full-reviewed-commit-sha>
        id: atlas
        with:
          endpoint: ${{ vars.ATLAS_ENDPOINT }}
          atlas-token: ${{ secrets.ATLAS_TOKEN }}
          model-branch: ${{ vars.ATLAS_MODEL_BRANCH }}
          domain: ${{ vars.ATLAS_DOMAIN }}
          event-model: ${{ vars.ATLAS_EVENT_MODEL }}
          studio-runtime: ${{ vars.STUDIO_RUNTIME }}
          board-preview-id: ${{ vars.ATLAS_BOARD_PREVIEW_ID }}
          assessment-preview-id: ${{ vars.ATLAS_ASSESSMENT_PREVIEW_ID }}
```

The caller must set a per-PR `concurrency` group with
`cancel-in-progress: false` as shown above. Use the same group in every
workflow that publishes this comment. Overlapping runs can both see no
comment and create duplicates. Use one invocation for both links.
If you override `github-token`, keep the publishing account consistent.
The Action updates only a visible comment by that account with the
`atlas-pr-artifacts` marker. Another invocation for a different board
replaces the links in that comment.

## Verify the review

Compare the full SHA next to **Reviewed PR head** with the current PR head.
If they differ, the comment describes an earlier revision. The **Full log**
link in the footer opens the workflow run that posted the comment.

Follow the board link or open **Artifacts** to compare **Baseline** and **Proposed**.
If the host blocks embedded scripts, use the expandable change summaries
or [retrieve a trusted copy](publish-a-pr-assessment.md#retrieve-an-artifact).
Later steps can read `steps.atlas.outputs.board-url`,
`steps.atlas.outputs.assessment-url` and `steps.atlas.outputs.comment-id`.
Keep `repository-id`, `pull-request-number` and the corresponding
`board-number` or `assessment-number` with each link. The comment also
includes these numbers. Repository names can be reused. If the name has
changed, resolve the original repository ID before opening a saved link.

```sh
gh api --hostname github.com "repositories/$REPOSITORY_ID" --jq .full_name
```

## Recover from a failed run

The Action checks every requested preview before writing and updates the
comment only after the CLI verifies each publication. Writes are independent.
If a later step fails, the comment may still describe an earlier revision.
The job log retains the numeric IDs for each verified write, even if a
subsequent publication fails. Check the status of the failed publication.

- **Not sent** means the CLI refused that write before sending it.
- **Outcome unknown** means the Action cannot tell whether GitHub saved it.
- **Unverified** means GitHub acknowledged the write. The log includes the
  artifact number so you can find the saved version.

For uncertain or unverified writes, open the original repository's PR by
number and inspect **Artifacts** before retrying. The Action does not
retry writes or roll back earlier versions.
Reproduce a failed preview locally to see details that the Action keeps
out of the workflow log.
