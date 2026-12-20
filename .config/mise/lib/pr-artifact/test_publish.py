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
if "failure" in data:
    print(json.dumps({"schema": "trogon-atlas.result.v1", "ok": False, "failure": data["failure"]}))
    sys.exit(70)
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

    def fail_publish(self, kind, **recovery):
        self.replies[kind]["publish"] = {
            "failure": {
                "message": "unpublished error details",
                "details": {"pr_artifact": recovery},
            },
        }

    def invoke(self, *, success=False, **inputs):
        (self.root / "event").write_text(json.dumps(self.event))
        (self.root / "replies").write_text(json.dumps(self.replies))
        calls, output = self.root / "calls", self.root / "output"
        previous_comments = set(self.root.glob("*.md"))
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
        self.stderr = result.stderr
        self.calls = [json.loads(line) for line in calls.read_text().splitlines()]
        self.outputs = dict(
            line.split("=", 1) for line in output.read_text().splitlines()
        )
        if not success:
            self.assertEqual(self.outputs, {})
            self.assertEqual(set(self.root.glob("*.md")), previous_comments)
            self.assertNotIn("Traceback", result.stderr)
        comment = Path(self.outputs["comment-path"]).read_text() if success else ""
        if success:
            self.assertEqual(self.outputs["repository-id"], "21")
            self.assertEqual(self.outputs["pull-request-number"], "17")
            self.assertIn("repository ID 21", comment)
            self.assertIn("pull request 17", comment)
            self.assertIn(f"`{self.pr['head']['sha']}`", comment)
        for private in (
            "unpublished",
            self.env["MODEL_BRANCH"],
            inputs.get("TROGON_ATLAS_ENDPOINT", self.env["TROGON_ATLAS_ENDPOINT"]),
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
        self.assertEqual(self.outputs["board-number"], "3")
        self.assertNotIn("assessment-url", self.outputs)
        self.assertNotIn("assessment-number", self.outputs)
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

    def test_comment_distinguishes_heads_with_the_same_short_sha(self):
        first = self.invoke(success=True)
        next_head = HEAD[:-1] + "e"
        self.pr["head"]["sha"] = next_head
        for data in self.replies["board"].values():
            data["head"] = next_head
        updated = self.invoke(success=True)
        self.assertNotIn(HEAD, updated)
        self.assertNotIn(next_head, first)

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
        self.assertEqual(self.outputs["assessment-number"], "4")
        self.assertIn(self.outputs["assessment-url"], comment)
        self.assertNotIn("board-url", self.outputs)
        self.assertNotIn("board-number", self.outputs)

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
        self.assertEqual(self.outputs["board-number"], "3")
        self.assertEqual(self.outputs["assessment-number"], "4")
        self.assertIn("artifact 3", comment)
        self.assertIn("artifact 4", comment)

    def test_requires_https_before_sending_atlas_credentials_to_the_cli(self):
        for endpoint in (
            "http://atlas.invalid",
            "http://127.0.0.1",
            "HTTPS://atlas.invalid",
        ):
            with self.subTest(endpoint=endpoint):
                self.invoke(
                    TROGON_ATLAS_ENDPOINT=endpoint,
                    TROGON_ATLAS_AUTH_TOKEN="unpublished fixture",
                )
                self.assertEqual(self.calls, [])
        self.invoke(success=True, TROGON_ATLAS_AUTH_TOKEN="unpublished fixture")
        self.invoke(success=True, TROGON_ATLAS_ENDPOINT="http://127.0.0.1")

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

    def test_reports_the_write_outcome_without_replaying_cli_diagnostics(self):
        target = {"repository_id": 21, "pull_request_number": 17}
        for outcome, details in (
            ("not_sent", {}),
            ("unknown", target),
            ("unverified", target | {"number": 3}),
        ):
            with self.subTest(outcome=outcome):
                self.fail_publish("board", outcome=outcome, **details)
                self.invoke()
                self.assertEqual(
                    [c["mode"] for c in self.calls], ["preview", "publish"]
                )
                self.assertIn(outcome.replace("_", " "), self.stderr.lower())
                self.assertIn("repository ID 21", self.stderr)
                self.assertIn("pull request 17", self.stderr)
                if outcome == "unverified":
                    self.assertIn("artifact 3", self.stderr)
                else:
                    self.assertNotIn("artifact 3", self.stderr)

    def test_does_not_forward_untrusted_recovery_metadata(self):
        target = {"repository_id": 21, "pull_request_number": 17}
        acknowledged = target | {"outcome": "unverified", "number": 3}
        for details in (
            {},
            {"outcome": "unverified"},
            acknowledged | {"outcome": "unpublished status"},
            acknowledged | {"repository_id": 22},
            acknowledged | {"pull_request_number": 18},
            acknowledged | {"number": "3\nunpublished text"},
            acknowledged | {"number": False},
        ):
            with self.subTest(details=details):
                self.fail_publish("board", **details)
                self.invoke()
                self.assertIn("unknown", self.stderr)
                self.assertNotIn("repository ID 22", self.stderr)
                self.assertNotIn("pull request 18", self.stderr)
                self.assertNotIn("artifact 3", self.stderr)

    def test_reports_an_earlier_verified_write_if_the_second_outcome_is_unknown(self):
        self.fail_publish(
            "assessment", outcome="unknown", repository_id=21, pull_request_number=17
        )
        self.invoke(ASSESSMENT_PREVIEW_ID=ASSESSMENT)
        self.assertIn("repository ID 21", self.stderr)
        self.assertIn("pull request 17", self.stderr)
        self.assertIn("artifact 3", self.stderr)
        self.assertIn("unknown", self.stderr.lower())
        self.assertEqual([c["mode"] for c in self.calls].count("publish"), 2)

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
