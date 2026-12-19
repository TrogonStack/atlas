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
  snapshots and the merge dry run. Unset `TROGON_ATLAS_BRANCH` and omit
  `--branch` so the CLI can read the baseline separately.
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

The CLI repeats the dry run. The ID binds the report to the pull request,
Git refs and commits, Atlas endpoint, visible baseline and branch snapshots,
and the server's assessment. If these change, exit code `3` means the CLI
refused the write. Check the target and review a fresh preview.

GitHub keeps versions under `atlas-change-assessment` for the same publisher.
Avoid concurrent publishers. On success the CLI returns the verified link
in `data.url`, the publisher in `data.creator` and the PR-scoped artifact
number in `data.number`. Save the number as `ARTIFACT_NUMBER`.

If the write outcome is unknown or verification fails, inspect the Artifacts
tab before retrying. GitHub may already have saved the report. The CLI never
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

GitHub and Atlas can change independently. A successful readback verifies
what GitHub stored at publication time. Run a new preview before relying on
the report after a change to the PR or model.
