import hashlib
import io
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


class CompareTests(unittest.TestCase):
    def test_capture_batch_matches_seed_360_at_4bad2bf32(self):
        script = Path(__file__).with_name("compare.py")
        last_batch = {}

        def run(command, *, input=None, **kwargs):
            if input is None:
                return subprocess.CompletedProcess(command, 0, b"")
            last_batch[command[0]] = input
            return subprocess.CompletedProcess(command, 0, "-\n" * input.count("\n"))

        with tempfile.TemporaryDirectory() as out, patch.object(sys, "argv", [str(script), out, "--cases", "0", "--seed", "0"]), \
                patch.object(sys, "path", [str(script.parent), *sys.path]), patch("subprocess.run", run), patch("sys.stdout", io.StringIO()) as log, \
                self.assertRaises(SystemExit) as result:
            runpy.run_path(str(script), run_name="__main__")
        self.assertEqual(result.exception.code, 0)
        self.assertTrue(log.getvalue().splitlines()[-1].startswith("captures: 24 cases,"), log.getvalue())
        self.assertEqual(len(last_batch), 2)
        for driver, batch in last_batch.items():
            rows = batch.splitlines()
            self.assertEqual(len(rows), 24, driver)
            self.assertEqual([row.split()[0] for row in rows], ["m", "t", "f"] * 8, driver)
            self.assertEqual(hashlib.sha256(batch.encode()).hexdigest(),
                             "406f2d5e6c81b2a9fb7355e9dfaafa1e6482cebc8b344b923ed0fff945f8615a",
                             f"{driver} received different capture rows than written() at 4bad2bf32 with seed 360")


if __name__ == "__main__":
    unittest.main()
