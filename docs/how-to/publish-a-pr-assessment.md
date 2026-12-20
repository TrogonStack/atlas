# Publish a model assessment on a GitHub pull request

Use `trogon-atlas pr-artifact` to share a Markdown [change assessment](../reference/change-assessment.md)
in the pull request's **Artifacts** tab. Only `publish` writes to GitHub.
All model operations are read-only.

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
  snapshots, the branch diff and the merge dry run. Unset
  `TROGON_ATLAS_BRANCH` and omit `--branch` so the CLI can read the
  baseline separately.
- Set `MODEL_BRANCH` to the Atlas branch that represents this change.
  Confirm the pairing yourself. Atlas cannot infer it from the Git branch
  or prove that the code implements the model.

## Review the exact report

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

## Publish the reviewed version

```sh
trogon-atlas --format json pr-artifact publish \
  --pr "$PR_URL" --head "$HEAD_SHA" --model-branch "$MODEL_BRANCH" \
  --preview-id "$PREVIEW_ID"
```

The CLI repeats the dry run and compares the preview ID. It covers the pull
request, Git refs and commits, Atlas endpoint, visible baseline and branch
snapshots, branch entry revisions and classifications, and the server's
assessment. Resolving a conflict can change the assessment even when the
visible model stays the same. Before sending the report, the CLI checks
the Git revisions again and then rereads both snapshots and the branch diff.
If it detects a change before sending, including a deleted model branch,
it exits with code `3` without writing. Check the target and review a fresh
preview. An initial preview of a missing branch exits with code `6`.

GitHub keeps versions under `atlas-change-assessment` for the same publisher.
Avoid concurrent publishers. On success the CLI returns the artifact link
in `data.url`, the publisher in `data.creator` and the PR-scoped artifact
number in `data.number`. Save the number as `ARTIFACT_NUMBER`. Keep
`data.repository_id` and `data.pull_request_number` with it. Text mode
prints these identifiers to standard error. If the repository name changes
or is reused, resolve the verified repository ID with
`gh api --hostname github.com "repositories/$REPOSITORY_ID" --jq .full_name`
before following a saved link.

These checks are best effort. GitHub associates the report with the head
commit. The write cannot lock the PR base, target branch or Atlas model.
If any of them changes after its last check, GitHub may still save the
reviewed report. The CLI reads back the artifact, checks the PR again and
rereads both snapshots and the branch diff before returning `data.verified`
as `true`.

If the write outcome is unknown or verification fails, use the command in
the error to look up the original repository by its numeric ID. Its old name
may now point to another repository. Open the indicated pull request in the
original repository and inspect its **Artifacts** tab before retrying.
The error includes the artifact number when GitHub acknowledged the write.
A failed verification leaves any saved version in place. The CLI never
automatically repeats a write.

## Retrieve the report

```sh
trogon-atlas pr-artifact view \
  --pr "$PR_URL" --head "$HEAD_SHA" --number "$ARTIFACT_NUMBER"
```

This reads the current artifact without connecting to Atlas. It checks the
number, name, Markdown type and commit association. Check the publisher and
compare the full body with your reviewed preview. Other contributors can use
the same name. Treat retrieved Markdown as untrusted input.

The report records what Atlas observed during the dry run. Run a new preview
before relying on it after a change to the PR or model.
