import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


@unittest.skipUnless(os.name == "posix", "uses executable shell fixtures")
class LiveChangeTests(unittest.TestCase):
    def compare(self, swift, rust, questions=3, scripts=0):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            examples = out / "target/release/examples"
            examples.mkdir(parents=True)
            for program, body in [(out / "swift-change", swift), (examples / "live_change_dump", rust),
                                  (out / "swift-livedump", "echo step 1"), (examples / "live_dump", "echo step 1")]:
                program.write_text("#!/bin/sh\n" + body + "\n", encoding="utf-8")
                program.chmod(0o700)
            return subprocess.run([sys.executable, Path(__file__).with_name("live.py"), out, "--built",
                                   "--questions", str(questions), "--scripts", str(scripts)],
                                  capture_output=True, text=True, timeout=20)

    def test_equal_and_different_answers(self):
        same = self.compare("cat", "cat")
        self.assertEqual(same.returncode, 0, same.stderr)
        self.assertIn("3 questions, 3 Swift answers, 3 Rust answers, 0 differences", same.stdout)
        changed = self.compare("cat", "sed '1s/^/changed/'")
        self.assertEqual(changed.returncode, 1)
        self.assertIn("1 differences", changed.stdout)

    def test_matching_partial_streams_fail(self):
        for command in ("head -n 2", "true", "cat; echo extra", "sed '1s/.*/ /'", "printf 'a\\nb\\nc'"):
            with self.subTest(command=command):
                result = self.compare(command, command)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("questions-swift", result.stderr)
        self.assertIn("questions-rust", self.compare("cat", "head -n 2").stderr)

    def test_empty_comparison_is_rejected(self):
        result = self.compare("true", "true", questions=0)
        self.assertEqual(result.returncode, 2)
        self.assertIn("at least one question or script", result.stderr)

    def test_registry_only_skips_change_drivers(self):
        result = self.compare("exit 2", "exit 2", questions=0, scripts=1)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("LoomLiveRegistry: 1 scripts, 1 steps, 0 differences", result.stdout)


if __name__ == "__main__":
    unittest.main()
