import io
import unittest
from contextlib import redirect_stdout

from summary import operations, summarize


class SummaryTests(unittest.TestCase):
    def render(self, log, dagger=False):
        out = io.StringIO()
        with redirect_stdout(out):
            ok = summarize(log, dagger)
        return ok, out.getvalue()

    def test_plain_and_dagger_runs_have_the_same_inventory(self):
        lines = [
            "PASS [  0.20s] (1/1) trogon-atlas-store::sample test_one",
            "SKIP [       ] (---) trogon-atlas-store::sample test_two",
            "Summary [   0.201s] 1 test run: 1 passed, 1 skipped",
        ]
        ok, plain = self.render("\n".join(lines))
        self.assertTrue(ok)
        self.assertIn("SHA-256", plain)
        log = "12  : ┆ Container.from DONE [0.1s]\n" * 2
        log += "15  : ┆ Container.withExec CACHED [0.0s]\n"
        log += "\n".join(f"16  : ┆ [3.0s] | {line}" for line in lines)
        ok, dagger = self.render(log, True)
        self.assertTrue(ok)
        self.assertIn(plain, dagger)
        self.assertIn("1 cached, 1 executed", dagger)

    def test_shards_add_up_to_one_inventory(self):
        whole = [
            "PASS [  0.20s] (1/2) trogon-atlas-store::sample test_one",
            "FAIL [  0.30s] (2/2) trogon-atlas-store::sample test_three",
            "SKIP [       ] (---) trogon-atlas-store::sample test_two",
            "Summary [   0.301s] 2 tests run: 1 passed, 1 failed, 1 skipped",
        ]
        first = [
            "PASS [  0.20s] (1/1) trogon-atlas-store::sample test_one",
            "SKIP [       ] (---) trogon-atlas-store::sample test_two",
            "SKIP [       ] (---) trogon-atlas-store::sample test_three",
            "Summary [   0.201s] 1 test run: 1 passed, 2 skipped",
        ]
        second = [
            "SKIP [       ] (---) trogon-atlas-store::sample test_one",
            "SKIP [       ] (---) trogon-atlas-store::sample test_two",
            "FAIL [  0.30s] (1/1) trogon-atlas-store::sample test_three",
            "Summary [   0.301s] 1 test run: 0 passed, 1 failed, 2 skipped",
        ]
        _, plain = self.render("\n".join(whole))
        # Dagger prints each shard's output live and again from the export.
        ok, sharded = self.render("\n".join(first + second + first))
        self.assertTrue(ok)
        self.assertIn("0.301s across 2 shards", sharded)
        self.assertIn("1 passed, 1 failed, 1 skipped", sharded)
        digest = [line for line in plain.splitlines() if "SHA-256" in line]
        self.assertEqual(len(digest), 1)
        self.assertIn(digest[0], sharded)

    def test_timeout_is_a_failure(self):
        ok, output = self.render(
            "Summary [  12.000s] 3/4 tests run: 1 passed (1 slow), 1 failed, 1 timed out, 2 skipped"
        )
        self.assertTrue(ok)
        self.assertIn("1 passed, 2 failed, 2 skipped", output)
        self.assertNotIn("SHA-256", output)

    def test_build_failure_has_no_counts(self):
        ok, output = self.render("error: build failed")
        self.assertFalse(ok)
        self.assertIn("unavailable", output)

    def test_rerun_operation_counts(self):
        log = "\x1b[1m3  : ┆ Container.withExec CACHED [0.0s]\x1b[0m\n"
        log += "4  : ┆ Container.from DONE [0.1s]\n"
        log += "3  : ┆ Container.withExec CACHED [0.0s]\n"
        self.assertEqual(operations(log), (1, 1))
        self.assertEqual(operations(""), (0, 0))
