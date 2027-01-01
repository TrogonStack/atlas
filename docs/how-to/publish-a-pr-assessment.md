# Share an Event Model or assessment on a GitHub pull request

Use `trogon-atlas pr-artifact` to share an interactive Event Model or a
Markdown [change assessment](../reference/change-assessment.md) in the
pull request's **Artifacts** tab. You can publish both independently.
Only `publish` writes to GitHub. All model operations are read-only.
To keep the links in a single pull request comment, use the
[Atlas GitHub Action](comment-on-pr-artifacts.md).

## Before you start

- Sign in to GitHub.com with `gh auth login`. Check the active account with
  `gh auth status`. You need pull request read access to preview or view
  and write access to publish. Check [Pull Request Artifacts availability](https://docs.github.com/en/pull-requests/reference/pull-request-artifacts)
  if the tab is missing. The CLI uses `gh api` directly.
- Set `PR_URL` to the full URL `https://github.com/<owner>/<repo>/pull/<number>`.
  Preview and publish require an open pull request from the same repository.
- Set `HEAD_SHA` to the full lowercase commit ID of the reviewed PR head.
  A synthetic merge commit has a different ID.
- Select the Atlas server with `TROGON_ATLAS_ENDPOINT` and configure
  `TROGON_ATLAS_AUTH_TOKEN` if required. You need access to both model
  snapshots and the branch diff. Boards also require domain listing and
  Event Model projection access. Assessments require writer access for
  the merge dry run, including the branch and affected namespaces. Unset
  `TROGON_ATLAS_BRANCH` and omit `--branch` so the CLI can read the
  baseline separately.
- Set `MODEL_BRANCH` to the Atlas branch that represents this change.
  Confirm the pairing yourself. Atlas cannot infer it from the Git branch
  or prove that the code implements the model.

## Preview an interactive board

Build the viewer from a trusted Atlas checkout. The CLI embeds its JavaScript
and CSS directly in the artifact. Never take these files from an untrusted
pull request. From the repository root, run the following commands.

```sh
(cd tsworkspace && mise exec -- pnpm install --frozen-lockfile)
(cd tsworkspace/webapps/studio && mise exec -- pnpm run build:review)
STUDIO_RUNTIME="$PWD/tsworkspace/webapps/studio/dist/review"
```

Set `DOMAIN` and `EVENT_MODEL` to the exact IDs you want to share, each in
`namespace/slug@version` form. Atlas checks [domain membership](../reference/domain-scoped-listing.md)
on the baseline and the proposed branch. It refuses unrelated or unchanged
boards and incomplete listings or projections. Repeat for each affected model.

```sh
trogon-atlas pr-artifact preview \
  --pr "$PR_URL" --head "$HEAD_SHA" --model-branch "$MODEL_BRANCH" \
  --domain "$DOMAIN" --event-model "$EVENT_MODEL" \
  --studio-runtime "$STUDIO_RUNTIME" > review.html
```

Open `review.html` locally. Select a change to find it on the board. Switch
between **Baseline** and **Proposed** to compare the timeline, swimlanes,
commands, events and read models. Select cards and connections to inspect
their details. Removed members open on the baseline. **Added** and **Deleted**
also cover entering or leaving the selected board. **Conflict** identifies
an unresolved branch conflict. The board does not predict the merge result.

**Review the entire file before sharing.** Everyone with access to the
artifact can read both revisions, including removed and unchanged members.
The file includes Git revisions, the selected IDs, local board member IDs,
titles, field and slot names, ordering, transitions and connections. It omits
other namespaces' members, undeclared entities, free-form documentation,
scenarios, metadata and source files. Changes to omitted details can still
mark a member as changed.

Save the preview ID printed to standard error as `PREVIEW_ID`. With
`--format json`, read `data.html` and `data.preview_id` instead. The viewer
needs no Atlas connection. If the host blocks scripts, expand the change
summaries to compare titles and field names. The full canvas requires a
browser that allows the embedded script.

## Preview a Markdown assessment

```sh
trogon-atlas pr-artifact preview \
  --pr "$PR_URL" --head "$HEAD_SHA" --model-branch "$MODEL_BRANCH"
```

Read the proposed Markdown before sharing it. It includes the Git revisions,
an opaque preview ID, the advisory verdict, reason codes and available counts.
These include references still pinned to retired versions without a successor.
For a full dependency analysis, [assess the impact separately](assess-change-impact.md).
Model identifiers, the model branch name, raw snapshot IDs and finding text
stay local to Atlas.

The command succeeds when it produces a report, including when the verdict
is `needs_review` or `reject`. A conflict can prevent validation from running.
For scripts, add `--format json` to read `data.markdown`, `data.verdict`,
`data.reasons` and `data.preview_id`. Save the ID of the report you reviewed
as `PREVIEW_ID`.

Both JSON previews include `data.repository_id` and
`data.pull_request_number`. Board previews and verified board publications
also include `data.board` with the exact `domain` and `event_model` IDs and
the `added`, `changed`, `deleted` and `conflict` counts shown on the board.

## Publish the reviewed version

For **a board**, keep the same selectors and viewer files. The preview ID
binds the exact HTML, including the viewer, to the reviewed PR and Atlas state.

```sh
trogon-atlas --format json pr-artifact publish \
  --pr "$PR_URL" --head "$HEAD_SHA" --model-branch "$MODEL_BRANCH" \
  --domain "$DOMAIN" --event-model "$EVENT_MODEL" \
  --studio-runtime "$STUDIO_RUNTIME" --preview-id "$PREVIEW_ID"
```

For **a Markdown assessment**, omit the three board options.

```sh
trogon-atlas --format json pr-artifact publish \
  --pr "$PR_URL" --head "$HEAD_SHA" --model-branch "$MODEL_BRANCH" \
  --preview-id "$PREVIEW_ID"
```

The CLI rebuilds the preview and compares its ID. It covers the pull
request, Git refs and commits, Atlas endpoint, visible baseline and branch
snapshots, branch entry revisions and classifications, and the board or
assessment. Resolving a conflict can change the ID even when the
visible model stays the same. Before sending the artifact, the CLI checks
the Git revisions again and then rereads both snapshots and the branch diff.
If it detects a change before sending, including a deleted model branch,
it exits with code `3` without writing. Check the target and review a fresh
preview. An initial preview of a missing branch exits with code `6`.

GitHub keeps versions under `atlas-change-assessment` for the same publisher.
Boards use `atlas-event-model-<short-model-slug>-<scope-hash>`. The suffix
distinguishes exact domain and model versions even when the slugs match.
Avoid concurrent publishers. On success the CLI returns the artifact link
in `data.url`, the publisher in `data.creator` and the PR-scoped artifact
number in `data.number`. Save the number as `ARTIFACT_NUMBER`. Keep
`data.repository_id` and `data.pull_request_number` with it. Text mode
prints these identifiers to standard error. If the repository name changes
or is reused, resolve the verified repository ID with
`gh api --hostname github.com "repositories/$REPOSITORY_ID" --jq .full_name`
before following a saved link.

These checks are best effort. GitHub associates the artifact with the head
commit. The write cannot lock the PR base, target branch or Atlas model.
If any of them changes after its last check, GitHub may still save the
reviewed artifact. The CLI reads back the artifact, checks the PR again and
rereads both snapshots and the branch diff before returning `data.verified`
as `true`.

If the write outcome is unknown or verification fails, use the command in
the error to look up the original repository by its numeric ID. Its old name
may now point to another repository. Open the indicated pull request in the
original repository and inspect its **Artifacts** tab before retrying.
The error includes the artifact number when GitHub acknowledged the write.
A failed verification leaves any saved version in place. The CLI never
automatically repeats a write.

For a failed `publish` command in JSON mode, inspect
`failure.details.pr_artifact.outcome`. The CLI reports `not_sent` before
the write, `unknown` without a confirmed response, or `unverified` if the
write was acknowledged but verification failed. The latter two include
`repository_id` and `pull_request_number` in the same object. An acknowledged
write also includes `number`. Treat missing or incomplete output as unknown.

## Retrieve an artifact

```sh
trogon-atlas pr-artifact view \
  --pr "$PR_URL" --head "$HEAD_SHA" --number "$ARTIFACT_NUMBER"
```

This reads the current artifact without connecting to Atlas. It checks the
number, name, artifact type and commit association. Check the publisher and
compare the full body with your reviewed preview. Other contributors can use
the same name. Treat retrieved content as untrusted input. For HTML, text
mode prints the link and publisher without executing the board. To save a
trusted copy for local review, extract the HTML from the JSON response.

```sh
trogon-atlas --format json pr-artifact view \
  --pr "$PR_URL" --head "$HEAD_SHA" --number "$ARTIFACT_NUMBER" \
  | jq -ej '.data.html' > saved-review.html
```

Both formats capture a point in time. Run a new preview before relying on
the artifact after a change to the PR or model.

## Through MCP

- `render_change_assessment` returns the same Markdown for a model branch and
  the two Git commits you name. It has no preview ID, because it does not read
  the pull request.
- `compare_event_model` returns the data behind the interactive board: one
  Event Model on baseline and on the branch, and what differs.
- `check_pr_artifact` is `pr-artifact view` for an agent: it checks that an
  artifact is an Atlas report or board for the commit you reviewed, and names
  its publisher.

Atlas holds no GitHub credential, because every reader of Atlas could then read
GitHub through it. The agent reads the artifact with its own GitHub access and
passes the metadata to `check_pr_artifact`. Publishing is an upload, so it stays
outside MCP: use `pr-artifact publish`, or send the Markdown with your own
GitHub client under the `pr_artifact` name, type and commit that
`render_change_assessment` returns.
