"""Summarize plain nextest output and Dagger's plain progress stream."""

import hashlib
import os
import re
import sys
import time
from pathlib import Path

SUMMARY = re.compile(
    r"Summary\s+\[\s*([\d.]+)s\]\s+(\d+)(?:/\d+)? tests? run:\s+(.+)", re.MULTILINE
)
# Plain progress can repeat completed nodes when interleaving output.
NODE = re.compile(r"^(\d+)\s*:\s+[^|\n]+? (DONE|CACHED) \[", re.MULTILINE)


def operations(log):
    nodes = dict(NODE.findall(re.sub(r"\x1b\[[0-9;]*m", "", log)))
    cached = sum(state == "CACHED" for state in nodes.values())
    return cached, len(nodes) - cached


def summarize(log, dagger):
    log = re.sub(r"\x1b\[[0-9;]*m", "", log)
    if dagger:
        cached, executed = operations(log)
        print(f"- Dagger operations: {cached} cached, {executed} executed")

    builds = re.findall(r"Finished `test` profile .* in ([\d.ms ]+)", log)
    if builds:
        print(f"- Cargo test build: {builds[-1].strip()}")

    summaries = SUMMARY.findall(log)
    if not summaries:
        print("- Test counts unavailable (no nextest summary)")
        return False

    seconds, ran, results = summaries[-1]
    totals = {
        label: int(count)
        for count, label in re.findall(r"(\d+) (passed|skipped)", results)
    }
    passed = totals.get("passed", 0)
    skipped = totals.get("skipped", 0)
    print(f"- Nextest execution: {seconds}s")
    print(f"- Tests: {passed} passed, {int(ran) - passed} failed, {skipped} skipped")
    cases = set(
        re.findall(
            r"\b(PASS|FAIL|SKIP)\s+\[[^\]\n]*\]\s+(?:\([^)]*\)\s+)?(trogon-atlas[^ \n]* [^\n]+)",
            log,
        )
    )
    if len(cases) == int(ran) + skipped and cases:
        inventory = "\n".join(sorted(f"{status} {name}" for status, name in cases))
        print(
            f"- Test names and outcomes (SHA-256): `{hashlib.sha256(inventory.encode()).hexdigest()}`"
        )
    else:
        print("- Test inventory incomplete. Verify the logs before comparing runs.")
    return "passed" in totals and "skipped" in totals


def main():
    arm, suite = sys.argv[1], sys.argv[2]
    root = Path(os.environ["RUNNER_TEMP"])
    start = int((root / "setup-start").read_text())
    now = int(time.time())
    print(f"## pilot / {arm} ({suite})\n")
    run = root / "run-start"
    if not run.exists():
        print(f"- Setup failed after {now - start}s")
        return False

    measured = int(run.read_text())
    # Stop at the first suite run so the cached rerun stays out of the comparison.
    end = root / "run-end"
    finished = int(end.read_text()) if end.exists() else now
    print(f"- Setup: {measured - start}s")
    print(
        f"- Suite including service startup, build, tests and artifacts: {finished - measured}s"
    )
    print(f"- Compared interval (setup and first suite run): {finished - start}s")
    rerun = root / "rerun-seconds"
    if arm == "dagger" and rerun.exists():
        log = root / "rerun.log"
        cached, executed = operations(
            log.read_text(errors="replace") if log.exists() else ""
        )
        print(
            f"- Identical rerun from the exec cache: {rerun.read_text().strip()}s "
            f"({cached} cached, {executed} executed)"
        )
    log = root / "pilot.log"
    return summarize(
        log.read_text(errors="replace") if log.exists() else "", arm == "dagger"
    )


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
