import io
import os
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

from source_mtimes import OLD_MTIME, record, restore


def git(root, *args):
    subprocess.run(["git", "-C", root, *args], check=True, capture_output=True)


class SourceMtimeTests(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp()
        git(self.root, "init", "-q")
        for name in ("same.rs", "edited.rs"):
            Path(self.root, name).write_text(name)
        git(self.root, "add", ".")
        self.manifest = os.path.join(tempfile.mkdtemp(), "manifest")

    def restore(self):
        out = io.StringIO()
        with redirect_stdout(out):
            restore(self.root, self.manifest)
        return out.getvalue()

    def test_only_unchanged_files_get_the_old_mtime(self):
        record(self.root, self.manifest)
        Path(self.root, "edited.rs").write_text("changed")
        Path(self.root, "new.rs").write_text("new")
        git(self.root, "add", ".")
        self.assertIn("1 unchanged files kept fresh, 2 changed", self.restore())
        self.assertEqual(os.stat(Path(self.root, "same.rs")).st_mtime, OLD_MTIME)
        self.assertGreater(os.stat(Path(self.root, "edited.rs")).st_mtime, OLD_MTIME)
        self.assertGreater(os.stat(Path(self.root, "new.rs")).st_mtime, OLD_MTIME)

    def test_a_target_without_a_manifest_changes_nothing(self):
        self.assertIn("no manifest", self.restore())
        self.assertGreater(os.stat(Path(self.root, "same.rs")).st_mtime, OLD_MTIME)


if __name__ == "__main__":
    unittest.main()
