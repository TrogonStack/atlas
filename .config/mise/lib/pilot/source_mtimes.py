"""Keep a restored Cargo target fresh for source files that did not change.

Cargo decides freshness from mtimes, and a checkout gives every file the
current time, so a restored target would rebuild the whole workspace. The
job that builds a target records the tracked files' blob IDs next to it.
After a restore, every file whose blob ID still matches gets an old mtime,
so Cargo keeps its artifacts, while changed and new files keep the
checkout's mtime and rebuild.
"""

import os
import subprocess
import sys
from pathlib import Path

# 2000-01-01, older than any artifact a restored target can hold.
OLD_MTIME = 946684800


def entries(root):
    out = subprocess.run(
        ["git", "-C", root, "ls-files", "-s", "-z"], check=True, capture_output=True
    ).stdout
    return {entry for entry in out.split(b"\0") if entry}


def record(root, manifest):
    Path(manifest).write_bytes(b"\0".join(sorted(entries(root))))


def restore(root, manifest):
    try:
        recorded = set(Path(manifest).read_bytes().split(b"\0"))
    except FileNotFoundError:
        print("source mtimes: no manifest, Cargo rebuilds the workspace")
        return
    current = entries(root)
    unchanged = current & recorded
    for entry in unchanged:
        path = os.path.join(root, os.fsdecode(entry.split(b"\t", 1)[1]))
        os.utime(path, (OLD_MTIME, OLD_MTIME), follow_symlinks=False)
    changed = len(current) - len(unchanged)
    print(
        f"source mtimes: {len(unchanged)} unchanged files kept fresh, {changed} changed"
    )


if __name__ == "__main__":
    command, root, manifest = sys.argv[1:]
    {"record": record, "restore": restore}[command](root, manifest)
