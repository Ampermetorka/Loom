import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class MockProofTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)

    def compare(self, left, right, count):
        programs = []
        for name, body in [('swift', left), ('rust', right)]:
            program = self.folder / name
            program.write_text('#!/bin/sh\n' + body + '\n')
            program.chmod(0o755)
            programs.append(program)
        result = subprocess.run(
            [sys.executable, '-B', Path(__file__).with_name('mocks.py'), *programs],
            capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(result.returncode, int(count != 10), result.stdout + result.stderr)
        self.assertEqual(result.stdout.splitlines()[-1], f'{count}/10 equal mock transcripts')
        self.assertEqual(result.stderr, '')

    def test_equal_success(self):
        self.compare('printf same', 'printf same', 10)

    def test_different_output(self):
        for left, right in [('printf left', 'printf right'), ('printf same', 'printf same; printf warning >&2')]:
            with self.subTest(left=left, right=right):
                self.compare(left, right, 0)

    def test_equal_failure(self):
        self.compare('printf failed >&2; exit 1', 'printf failed >&2; exit 1', 0)

    def test_one_side_failure(self):
        for left, right in [('exit 0', 'exit 1'), ('exit 1', 'exit 0')]:
            with self.subTest(left=left, right=right):
                self.compare(left, right, 0)

    def test_partial_failure(self):
        body = 'for arg in "$@"; do if [ "$arg" = --json ]; then exit 1; fi; done'
        self.compare(body, body, 5)


if __name__ == '__main__':
    unittest.main()
