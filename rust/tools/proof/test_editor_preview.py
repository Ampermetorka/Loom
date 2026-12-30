import contextlib
import io
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

if __package__:
    from . import editor_reference
else:
    import editor_reference


class EditorPreviewTests(unittest.TestCase):
    def compare(self, name, swift, rust):
        script = Path(__file__).with_name(name + ".py")
        with tempfile.TemporaryDirectory() as out:
            settings = SimpleNamespace(out=Path(out), built=False)
            program = editor_reference.swift_program(name, settings, lambda _, file: file.write_bytes(b"fixture"))
            if swift in ("replaced", "recorded"):
                program.write_bytes(b"other")
            sheet = Path(out) / "sheet.png"
            if name == "preview":
                sheet.write_bytes(b"stale")

            def driver(args, stdin, stdout, check):
                self.assertTrue(check)
                count = len(stdin.readlines())
                mode = swift if Path(args[0]).name.startswith("swift-") else rust
                if name == "preview":
                    self.assertFalse(sheet.exists())
                    if mode != "missing sheet":
                        sheet.write_bytes(b"changed" if mode == "wrong sheet" else b"png\x00\x01")
                if swift == "recorded":
                    self.assertEqual(Path(args[0]).stem, f"{name}_dump")
                    expected = (Path(out) / "swift.txt").read_bytes()
                    if name == "preview":
                        self.assertEqual(expected.count(str(sheet.resolve()).encode().hex().encode()), 1)
                    stdout.buffer.write(expected)
                    return subprocess.CompletedProcess(args, 0)
                replies = [f"{i} one\u2028line" for i in range(count)]
                if mode == "short":
                    replies.pop()
                elif mode == "extra":
                    replies.append("extra")
                elif mode == "blank":
                    replies[0] = " "
                elif mode == "different":
                    replies[0] = "different"
                elif mode == "reordered":
                    replies[:2] = reversed(replies[:2])
                elif mode == "unknown":
                    replies[0] = "unknown"
                text = "".join(reply + "\n" for reply in replies)
                if mode == "unterminated":
                    text = text[:-1]
                if mode == "crlf":
                    text = text.replace("\n", "\r\n")
                stdout.write("" if mode == "empty" else text)
                return subprocess.CompletedProcess(args, 0)

            argv = [str(script), out, "--built"]
            if swift != "recorded":
                argv.extend(["--cases", "3"])
            with (
                patch.object(sys, "argv", argv),
                patch.object(sys, "path", [str(script.parent), *sys.path]),
                patch.object(subprocess, "run", side_effect=driver),
                contextlib.redirect_stdout(io.StringIO()) as output,
                self.assertRaises(SystemExit) as stopped,
            ):
                runpy.run_path(str(script), run_name="__main__")
            return stopped.exception.code, output.getvalue(), (Path(out) / "commands.txt").read_bytes().count(b"\n")

    def test_one_complete_reply_per_command(self):
        for name in ("editor_window", "preview"):
            with self.subTest(name=name):
                code, output, count = self.compare(name, "complete", "complete")
                self.assertEqual(code, 0)
                self.assertIn(f"{count} commands, {count} answers: 0 differ", output)
                code, output, _ = self.compare(name, "complete", "different")
                self.assertEqual(code, 1)
                self.assertIn("1 differ", output)

    def test_matching_incomplete_replies_and_one_sided_truncation_fail(self):
        for name in ("editor_window", "preview"):
            for mode in ("short", "extra", "empty", "blank", "unterminated"):
                with self.subTest(name=name, mode=mode):
                    code, output, _ = self.compare(name, mode, mode)
                    self.assertNotEqual(code, 0)
                    self.assertNotIn("0 differ", output)
            self.assertNotEqual(self.compare(name, "complete", "short")[0], 0)
            self.assertNotEqual(self.compare(name, "short", "complete")[0], 0)

    def test_order_and_raw_bytes_matter(self):
        for name in ("editor_window", "preview"):
            for mode in ("reordered", "crlf"):
                with self.subTest(name=name, mode=mode):
                    self.assertNotEqual(self.compare(name, "complete", mode)[0], 0)

    def test_unknown_commands_and_replaced_programs_fail(self):
        for name in ("editor_window", "preview"):
            with self.subTest(name=name):
                self.assertNotEqual(self.compare(name, "unknown", "unknown")[0], 0)
                self.assertNotEqual(self.compare(name, "replaced", "complete")[0], 0)
                with self.assertRaisesRegex(SystemExit, "no Swift counterpart"):
                    editor_reference.compare(name, SimpleNamespace(out=None), ["UNSUPPORTED"], None)

    def test_each_preview_must_write_its_own_sheet(self):
        for mode in ("wrong sheet", "missing sheet"):
            with self.subTest(mode=mode):
                self.assertNotEqual(self.compare("preview", "complete", mode)[0], 0)

    def test_default_streams_replay_without_a_swift_program(self):
        for name, count in (("editor_window", 15028), ("preview", 23314)):
            with self.subTest(name=name):
                result, _, commands = self.compare(name, "recorded", "complete")
                self.assertEqual((result, commands), (0, count))
                with self.assertRaisesRegex(SystemExit, "commands do not match"):
                    editor_reference.replay(name, None, b"different commands", b"")


if __name__ == "__main__":
    unittest.main()
