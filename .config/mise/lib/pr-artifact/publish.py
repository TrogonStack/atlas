"""Hand the shared sticky-comment Action only verified Atlas links and counts."""

import json
import os
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

PREVIEW_ID = re.compile(r"[a-f0-9]{64}")
COMMIT = re.compile(r"(?:[a-f0-9]{40}|[a-f0-9]{64})")
SELECTOR = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+@[1-9][0-9]*")
STATUSES = ("added", "changed", "deleted", "conflict")


class Refused(Exception):
    pass


def require(condition, message):
    if not condition:
        raise Refused(message)


@dataclass(frozen=True)
class PullRequest:
    repository_id: int
    number: int
    url: str
    head: str
    base: str

    @classmethod
    def from_event(cls):
        require(
            os.environ["GITHUB_EVENT_NAME"] == "pull_request"
            and os.environ["GITHUB_SERVER_URL"] == "https://github.com",
            "Use a GitHub.com pull_request event.",
        )
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_bytes())
        pr = event["pull_request"]
        repo = os.environ["GITHUB_REPOSITORY"]
        repo_id = int(os.environ["GITHUB_REPOSITORY_ID"])
        require(
            pr["state"] == "open"
            and pr["draft"] is False
            and type(pr["number"]) is int
            and pr["number"] > 0
            and repo_id > 0
            and re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo)
            and all(
                source and source["id"] == repo_id and source["full_name"] == repo
                for source in (
                    event["repository"],
                    pr["head"]["repo"],
                    pr["base"]["repo"],
                )
            ),
            "Only open, ready pull requests from the same repository can publish.",
        )
        for ref in ("head", "base"):
            sha = pr[ref]["sha"]
            require(COMMIT.fullmatch(sha) and int(sha, 16), "Invalid PR revision.")
        return cls(
            repo_id,
            pr["number"],
            f"https://github.com/{repo}/pull/{pr['number']}",
            pr["head"]["sha"],
            pr["base"]["sha"],
        )

    def check_target(self, data):
        require(
            data["repository_id"] == self.repository_id
            and data["pull_request_number"] == self.number
            and data["head"] == self.head
            and data["base"] == self.base,
            "Atlas returned a different repository, pull request or revision.",
        )


@dataclass(frozen=True)
class Artifact:
    kind: str
    approval: str
    options: tuple[str, ...] = ()

    def run(self, pr, preview_id=None):
        action = "publish" if preview_id else "preview"
        command = [
            "trogon-atlas",
            "--format",
            "json",
            "pr-artifact",
            action,
            "--pr",
            pr.url,
            "--head",
            pr.head,
            "--model-branch",
            os.environ["MODEL_BRANCH"],
            *self.options,
        ]
        if preview_id:
            command.extend(["--preview-id", preview_id])
        # Errors and preview bodies can contain model details. Never forward
        # either stream to the Actions log or the step's outputs.
        result = subprocess.run(
            command, capture_output=True, stdin=subprocess.DEVNULL, check=False
        )
        require(
            result.returncode == 0,
            f"Atlas {self.kind} {action} failed. Check the PR, model branch and approval.",
        )
        response = json.loads(result.stdout)
        require(
            response["schema"] == "trogon-atlas.result.v1" and response["ok"] is True,
            "Unsupported Atlas CLI response.",
        )
        data = response["data"]
        pr.check_target(data)
        return data

    def preview(self, pr):
        data = self.run(pr)
        digest = data["preview_id"]
        require(
            PREVIEW_ID.fullmatch(digest) and self.approval in ("auto", digest),
            f"The {self.kind} preview does not match the approved ID.",
        )
        if self.kind == "board":
            check_board(data["board"])
        return digest, data.get("board")

    def publish(self, pr, digest, summary):
        receipt = self.run(pr, digest)
        number = receipt["number"]
        require(
            receipt["verified"] is True
            and receipt["preview_id"] == digest
            and type(number) is int
            and number > 0
            and receipt["url"] == f"{pr.url}/artifacts/{number}",
            f"Cannot verify the {self.kind} publication receipt.",
        )
        if self.kind == "board":
            check_board(receipt["board"])
            require(
                receipt["board"] == summary, "The board summary changed after preview."
            )
        return receipt


def check_board(board):
    require(
        board["domain"] == os.environ["DOMAIN"]
        and board["event_model"] == os.environ["EVENT_MODEL"]
        and all(type(board[key]) is int and board[key] >= 0 for key in STATUSES),
        "Atlas returned an unexpected board scope or change counts.",
    )


def selected_artifacts():
    board = os.getenv("BOARD_PREVIEW_ID", "")
    assessment = os.getenv("ASSESSMENT_PREVIEW_ID", "")
    domain, model, runtime = (
        os.getenv(key, "") for key in ("DOMAIN", "EVENT_MODEL", "STUDIO_RUNTIME")
    )
    require(board or assessment, "Set board-preview-id or assessment-preview-id.")
    for approval in (board, assessment):
        require(
            approval in ("", "auto") or PREVIEW_ID.fullmatch(approval),
            "Use a reviewed preview ID or explicitly select auto.",
        )
    artifacts = []
    if board:
        require(
            SELECTOR.fullmatch(domain)
            and SELECTOR.fullmatch(model)
            and Path(runtime).is_absolute(),
            "A board requires exact domain and event-model versions and an absolute studio-runtime path.",
        )
        artifacts.append(
            Artifact(
                "board",
                board,
                (
                    "--domain",
                    domain,
                    "--event-model",
                    model,
                    "--studio-runtime",
                    runtime,
                ),
            )
        )
    else:
        require(
            not (domain or model or runtime),
            "Specify board-preview-id when selecting a board.",
        )
    if assessment:
        artifacts.append(Artifact("assessment", assessment))
    return artifacts


def comment(receipts):
    lines = ["### Atlas · Model review", ""]
    if "board" in receipts:
        board = receipts["board"]["board"]
        counts = [f"**{board[key]}** {key}" for key in STATUSES[:3]]
        if board["conflict"]:
            counts.append(f"**{board['conflict']}** in conflict")
        lines += [
            f"Domain `{board['domain']}` · Event Model `{board['event_model']}`",
            "",
            " · ".join(counts),
            "",
            f"[Open interactive Event Model]({receipts['board']['url']})",
        ]
    if "assessment" in receipts:
        lines += ["", f"[View change assessment]({receipts['assessment']['url']})"]
    return "\n".join(lines) + "\n"


def main():
    pr = PullRequest.from_event()
    require(
        all(
            os.getenv(key)
            for key in ("GH_TOKEN", "MODEL_BRANCH", "TROGON_ATLAS_ENDPOINT")
        ),
        "Provide github-token, model-branch and endpoint.",
    )
    if not os.getenv("TROGON_ATLAS_AUTH_TOKEN"):
        os.environ.pop("TROGON_ATLAS_AUTH_TOKEN", None)
    # Reject a stale approval for either document before the first write.
    previews = [(item, item.preview(pr)) for item in selected_artifacts()]
    receipts = {item.kind: item.publish(pr, *preview) for item, preview in previews}
    with tempfile.NamedTemporaryFile(
        mode="w",
        encoding="utf-8",
        dir=os.environ["RUNNER_TEMP"],
        prefix="atlas-review-",
        suffix=".md",
        delete=False,
    ) as body:
        body.write(comment(receipts))
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        for kind, receipt in receipts.items():
            print(f"{kind}-url={receipt['url']}", file=output)
        print(f"comment-path={body.name}", file=output)


if __name__ == "__main__":
    try:
        main()
    except (Refused, OSError, KeyError, TypeError, ValueError) as error:
        message = (
            str(error)
            if isinstance(error, Refused)
            else "Check the runner tools, event and Atlas CLI response."
        )
        sys.exit(
            f"{message} Inspect the PR Artifacts tab before retrying any publication."
        )
