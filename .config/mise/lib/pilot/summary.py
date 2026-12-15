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


def seconds_text(seconds):
    return f"{seconds:.3f}".rstrip("0").rstrip(".")


def summarize(log, dagger):
    log = re.sub(r"\x1b\[[0-9;]*m", "", log)
    if dagger:
        cached, executed = operations(log)
        print(f"- Dagger operations: {cached} cached, {executed} executed")

    # Each shard builds, and all but one find the target already built.
    builds = dict.fromkeys(
        build.strip()
        for build in re.findall(r"Finished `test` profile .* in ([\d.ms ]+)", log)
    )
    if builds:
        print(f"- Cargo test build: {', '.join(builds)}")

    # Dagger prints a run's output twice, once live and once as the returned
    # value, and a sharded run prints one summary per shard.
    summaries = sorted(set(SUMMARY.findall(log)))
    if not summaries:
        print("- Test counts unavailable (no nextest summary)")
        return False

    seconds = ran = passed = reported_skips = 0
    complete = True
    for shard_seconds, shard_ran, results in summaries:
        totals = {
            label: int(count)
            for count, label in re.findall(r"(\d+) (passed|skipped)", results)
        }
        complete = complete and "passed" in totals and "skipped" in totals
        seconds = max(seconds, float(shard_seconds))
        ran += int(shard_ran)
        passed += totals.get("passed", 0)
        reported_skips += totals.get("skipped", 0)

    # A shard reports the tests other shards own as skipped, so a test is
    # skipped only when no shard ran it.
    outcomes = {}
    for status, name in re.findall(
        r"\b(PASS|FAIL|SKIP)\s+\[[^\]\n]*\]\s+(?:\([^)]*\)\s+)?(trogon-atlas[^ \n]* [^\n]+)",
        log,
    ):
        if outcomes.get(name, "SKIP") == "SKIP":
            outcomes[name] = status
    executed = sum(status != "SKIP" for status in outcomes.values())
    skipped = len(outcomes) - executed if outcomes else reported_skips
    shards = f" across {len(summaries)} shards" if len(summaries) > 1 else ""
    print(f"- Nextest execution: {seconds_text(seconds)}s{shards}")
    print(f"- Tests: {passed} passed, {ran - passed} failed, {skipped} skipped")
    if outcomes and executed == ran:
        inventory = "\n".join(
            sorted(f"{status} {name}" for name, status in outcomes.items())
        )
        print(
            f"- Test names and outcomes (SHA-256): `{hashlib.sha256(inventory.encode()).hexdigest()}`"
        )
    else:
        print("- Test inventory incomplete. Verify the logs before comparing runs.")
    return complete


def main():
    arm, suite = sys.argv[1], sys.argv[2]
    root = Path(os.environ["RUNNER_TEMP"])
    start = int((root / "setup-start").read_text())
    now = int(time.time())
    partition = os.environ.get("PILOT_PARTITION")
    print(f"## pilot / {arm} ({suite}{' ' + partition if partition else ''})\n")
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
