import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HELPER = Path(__file__).resolve().with_name("publish.py")
PR = "https://github.com/example/project/pull/17"
HEAD = "a" * 40
BASE = "b" * 40
BOARD = "c" * 64
ASSESSMENT = "d" * 64

CLI = r"""
import argparse
import json
import sys
from pathlib import Path

parser = argparse.ArgumentParser(allow_abbrev=False)
parser.add_argument("--format", required=True, choices=["json"])
parser.add_argument("command", choices=["pr-artifact"])
parser.add_argument("mode", choices=["preview", "publish"])
for option in ("pr", "head", "model-branch", "domain", "event-model", "studio-runtime", "preview-id"):
    parser.add_argument("--" + option)
args = parser.parse_args()
root = Path(__file__).parent
with (root / "calls").open("a") as log:
    print(json.dumps(vars(args)), file=log)
kind = "board" if args.event_model else "assessment"
data = json.loads((root / "replies").read_text())[kind][args.mode]
print("unpublished diagnostics", file=sys.stderr)
print(json.dumps({"schema": "trogon-atlas.result.v1", "ok": True, "data": data}))
sys.exit(data.get("exit_status", 0))
"""


class PublishTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        cli = self.root / "trogon-atlas"
        cli.write_text(f"#!{sys.executable}\n{CLI}")
        cli.chmod(0o700)
        repo = {"id": 21, "full_name": "example/project"}
        self.pr = {
            "number": 17,
            "state": "open",
            "draft": False,
            "head": {"repo": repo.copy(), "sha": HEAD},
            "base": {"repo": repo, "sha": BASE},
        }
        self.event = {"repository": repo, "pull_request": self.pr}
        self.env = {
            "PATH": str(self.root),
            "GITHUB_EVENT_NAME": "pull_request",
            "GITHUB_SERVER_URL": "https://github.com",
            "GITHUB_REPOSITORY": repo["full_name"],
            "GITHUB_REPOSITORY_ID": "21",
            "GITHUB_EVENT_PATH": str(self.root / "event"),
            "GITHUB_OUTPUT": str(self.root / "output"),
            "RUNNER_TEMP": str(self.root),
            "GH_TOKEN": "offline",
            "TROGON_ATLAS_ENDPOINT": "https://atlas.invalid",
            "MODEL_BRANCH": "review/checkout",
            "DOMAIN": "shop/sales@1",
            "EVENT_MODEL": "shop/checkout@2",
            "STUDIO_RUNTIME": str(self.root / "trusted viewer"),
            "BOARD_PREVIEW_ID": BOARD,
            "ASSESSMENT_PREVIEW_ID": "",
        }
        self.replies = {}
        for kind, preview, number in [
            ("board", BOARD, 3),
            ("assessment", ASSESSMENT, 4),
        ]:
            data = {
                "repository_id": 21,
                "pull_request_number": 17,
                "head": HEAD,
                "base": BASE,
                "preview_id": preview,
            }
            field = "markdown"
            if kind == "board":
                field = "html"
                data["board"] = {
                    "domain": self.env["DOMAIN"],
                    "event_model": self.env["EVENT_MODEL"],
                    "added": 2,
                    "changed": 5,
                    "deleted": 6,
                    "conflict": 1,
                }
            self.replies[kind] = {
                "preview": {**data, field: "unpublished model content"},
                "publish": {
                    **data,
                    "verified": True,
                    "number": number,
                    "url": f"{PR}/artifacts/{number}",
                },
            }

    def invoke(self, *, success=False, **inputs):
        (self.root / "event").write_text(json.dumps(self.event))
        (self.root / "replies").write_text(json.dumps(self.replies))
        calls, output = self.root / "calls", self.root / "output"
        calls.write_text("")
        output.write_text("")
        result = subprocess.run(
            [sys.executable, "-I", "-B", HELPER],
            env=self.env | inputs,
            check=False,
            capture_output=True,
            text=True,
            timeout=15,
        )
        self.assertEqual(result.returncode == 0, success, result.stderr)
        self.calls = [json.loads(line) for line in calls.read_text().splitlines()]
        self.outputs = dict(
            line.split("=", 1) for line in output.read_text().splitlines()
        )
        if not success:
            self.assertEqual(self.outputs, {})
            self.assertNotIn("Traceback", result.stderr)
        comment = Path(self.outputs["comment-path"]).read_text() if success else ""
        for private in (
            "unpublished",
            self.env["MODEL_BRANCH"],
            self.env["TROGON_ATLAS_ENDPOINT"],
        ):
            self.assertNotIn(
                private, result.stdout + result.stderr + output.read_text() + comment
            )
        return comment

    def test_reviewed_board(self):
        comment = self.invoke(success=True)
        self.assertEqual([c["mode"] for c in self.calls], ["preview", "publish"])
        self.assertEqual(self.calls[-1]["preview_id"], BOARD)
        for call in self.calls:
            self.assertEqual((call["pr"], call["head"]), (PR, HEAD))
            for field in ("domain", "event_model", "model_branch", "studio_runtime"):
                self.assertEqual(call[field], self.env[field.upper()])
        self.assertEqual(self.outputs["board-url"], f"{PR}/artifacts/3")
        self.assertNotIn("assessment-url", self.outputs)
        for value in (
            self.outputs["board-url"],
            self.env["DOMAIN"],
            self.env["EVENT_MODEL"],
            "**2** added",
            "**5** changed",
            "**6** deleted",
            "**1** in conflict",
        ):
            self.assertIn(value, comment)

    def test_automated_assessment_only(self):
        comment = self.invoke(
            success=True,
            BOARD_PREVIEW_ID="",
            ASSESSMENT_PREVIEW_ID="auto",
            DOMAIN="",
            EVENT_MODEL="",
            STUDIO_RUNTIME="",
        )
        self.assertEqual(self.calls[-1]["preview_id"], ASSESSMENT)
        for call in self.calls:
            for field in ("domain", "event_model", "studio_runtime"):
                self.assertIsNone(call[field])
        self.assertEqual(self.outputs["assessment-url"], f"{PR}/artifacts/4")
        self.assertIn(self.outputs["assessment-url"], comment)
        self.assertNotIn("board-url", self.outputs)

    def test_two_artifacts_one_comment(self):
        comment = self.invoke(
            success=True, BOARD_PREVIEW_ID="auto", ASSESSMENT_PREVIEW_ID="auto"
        )
        self.assertEqual(
            [c["mode"] for c in self.calls], ["preview"] * 2 + ["publish"] * 2
        )
        self.assertCountEqual(
            [c["preview_id"] for c in self.calls[2:]], [BOARD, ASSESSMENT]
        )
        for key in ("board-url", "assessment-url"):
            self.assertIn(self.outputs[key], comment)

    def test_rejects_invalid_inputs_before_calling_cli(self):
        for inputs in (
            {"BOARD_PREVIEW_ID": ""},
            {"BOARD_PREVIEW_ID": "true"},
            {"DOMAIN": "shop/sales"},
            {"EVENT_MODEL": "shop/checkout@latest"},
            {"STUDIO_RUNTIME": "relative"},
            {"GITHUB_EVENT_NAME": "pull_request_target"},
        ):
            with self.subTest(inputs=inputs):
                self.invoke(**inputs)
                self.assertEqual(self.calls, [])

    def test_rejects_drafts_and_forks_before_calling_cli(self):
        self.pr["draft"] = True
        self.invoke()
        self.assertEqual(self.calls, [])
        self.pr["draft"] = False
        self.pr["head"]["repo"] = {"id": 22, "full_name": "fork/project"}
        self.invoke()
        self.assertEqual(self.calls, [])

    def test_requires_complete_event_revisions(self):
        for sha in ("a" * 7, "0" * 40, "invalid"):
            with self.subTest(sha=sha):
                self.pr["base"]["sha"] = sha
                self.invoke()
                self.assertEqual(self.calls, [])

    def test_cli_failure_keeps_diagnostics_private(self):
        self.replies["board"]["preview"]["exit_status"] = 1
        self.invoke()
        self.assertEqual([c["mode"] for c in self.calls], ["preview"])

    def test_all_previews_must_match_before_first_write(self):
        original = self.replies["assessment"]["preview"]
        for mismatch in (
            {"head": BASE},
            {"base": HEAD},
            {"repository_id": 22},
            {"pull_request_number": 18},
            {"preview_id": BOARD},
        ):
            with self.subTest(mismatch=mismatch):
                self.replies["assessment"]["preview"] = original | mismatch
                self.invoke(ASSESSMENT_PREVIEW_ID=ASSESSMENT)
                self.assertEqual([c["mode"] for c in self.calls], ["preview"] * 2)

    def test_suppresses_comment_for_unverified_or_misdirected_receipt(self):
        original = self.replies["board"]["publish"]
        for mismatch in (
            {"verified": False},
            {"head": BASE},
            {"repository_id": 22},
            {"preview_id": ASSESSMENT},
            {"board": original["board"] | {"changed": -1}},
            {"board": original["board"] | {"changed": 10}},
            {"board": original["board"] | {"domain": "shop/other@2"}},
            {"url": "https://example.invalid/wrong"},
            {"url": f"{PR}/artifacts/4"},
        ):
            with self.subTest(mismatch=mismatch):
                self.replies["board"]["publish"] = original | mismatch
                self.invoke()
                self.assertEqual(self.calls[-1]["mode"], "publish")

    def test_partial_publication_produces_no_comment(self):
        self.replies["assessment"]["publish"]["verified"] = False
        self.invoke(ASSESSMENT_PREVIEW_ID=ASSESSMENT)
        self.assertEqual([c["mode"] for c in self.calls].count("publish"), 2)
