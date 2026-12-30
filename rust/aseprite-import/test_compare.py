import gzip
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class ReplayTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.source = self.root / "input.gz"
        self.output = self.root / "output.gz"
        self.data = gzip.compress(b"YQ==\n")
        self.source.write_bytes(self.data)

    def refuse(self, *args):
        script = Path(__file__).with_name("compare.py")
        result = subprocess.run([sys.executable, script, self.root, "--replay", self.source, *args],
                                capture_output=True, text=True, timeout=10)
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertNotIn("zero differences", result.stdout)
        return result.stderr

    def check_alias(self, path):
        error = self.refuse("--save-inputs", path)
        self.assertEqual(self.source.read_bytes(), self.data)
        self.assertIn("--replay and --save-inputs", error)

    def test_same_path(self):
        self.check_alias(self.source)

    def test_parent_directory(self):
        sub = self.root / "sub"
        sub.mkdir()
        self.check_alias(sub / ".." / self.source.name)

    def test_hard_link(self):
        os.link(self.source, self.output)
        self.check_alias(self.output)

    def test_symbolic_link(self):
        try:
            self.output.symlink_to(self.source)
        except OSError as error:
            self.skipTest(str(error))
        self.check_alias(self.output)

    def test_missing_input_keeps_destination(self):
        self.source.unlink()
        self.refuse("--save-inputs", self.output)
        self.assertFalse(self.output.exists())
        self.output.write_bytes(self.data)
        self.refuse("--save-inputs", self.output)
        self.assertEqual(self.output.read_bytes(), self.data)

    def test_empty_replay(self):
        self.source.write_bytes(gzip.compress(b""))
        self.assertIn("no cases compared", self.refuse())
        self.output.write_bytes(self.data)
        self.assertIn("no cases compared", self.refuse("--save-inputs", self.output))
        self.assertEqual(self.output.read_bytes(), self.data)


if __name__ == "__main__":
    unittest.main()
