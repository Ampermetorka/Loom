import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


DEVKIT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(os.name == "nt" and shutil.which("powershell"), "requires Windows PowerShell")
class RustLibraryCheckTests(unittest.TestCase):
    def test_freshness_check_uses_literal_paths(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work) / "Рабочая [копия]"
            root.mkdir()
            source = root / "код [страницы].rs"
            library = root / "loom_bridge.lib"
            depfile = root / "loom_bridge.d"
            stamp = root / "готово [rust].stamp"
            source.touch()
            library.touch()
            escaped_source = source.as_posix().replace(" ", "\\ ")
            depfile.write_text(f"loom_bridge.lib: {escaped_source}\n", encoding="utf-8")

            older, newer = 1_700_000_000, 1_700_000_100
            os.utime(source, (older, older))
            os.utime(library, (newer, newer))
            environment = {**os.environ, "LOOM_RUST_LIBRARY": str(root)}
            script = DEVKIT.parent / "Scripts" / "build-rust.ps1"
            command = [
                "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                str(script), "-Check", "-Stamp", str(stamp),
            ]
            result = subprocess.run(command, env=environment, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(stamp.is_file())

            os.utime(source, (newer + 100, newer + 100))
            result = subprocess.run(command, env=environment, capture_output=True)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn(b"is older than", result.stderr)
            self.assertFalse(stamp.exists())


@unittest.skipUnless(os.name == "posix" and shutil.which("bash") and shutil.which("sh"),
                     "requires POSIX shells")
class BuildCDPATHTests(unittest.TestCase):
    def test_relative_build_scripts_use_their_own_checkout(self):
        scripts = (
            ("bash", "desktop/package.sh", "gpui"),
        )
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            checkout, shadow = root / "checkout", root / "shadow"
            for tree in (checkout, shadow):
                (tree / "Devkit" / "gpui").mkdir(parents=True, exist_ok=True)
                for name in [*(script for _, script, _ in scripts), "desktop/built-program.py"]:
                    target = tree / "Devkit" / name
                    target.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy(DEVKIT / name, target)
            tools = root / "bin"
            tools.mkdir()
            log = root / "cargo-directory"
            cargo = tools / "cargo"
            cargo.write_text('#!/bin/sh\npwd -P > "$LOOM_TEST_LOG"\nexit 42\n', encoding="utf-8")
            cargo.chmod(0o755)
            environment = {
                **os.environ,
                "HOME": str(root),
                "CDPATH": str(shadow),
                "PATH": f"{tools}{os.pathsep}{os.environ['PATH']}",
                "LOOM_TEST_LOG": str(log),
            }
            for shell, script, expected in scripts:
                with self.subTest(script=script):
                    if log.exists():
                        log.unlink()
                    result = subprocess.run(
                        [shell, f"Devkit/{script}"], cwd=checkout,
                        env=environment, capture_output=True, text=True, check=False,
                    )
                    self.assertNotEqual(result.returncode, 0)
                    self.assertTrue(log.exists(), result.stderr)
                    self.assertEqual(Path(log.read_text().strip()), checkout / "Devkit" / expected)

    def test_windows_tests_run_in_their_own_checkout(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            checkout, shadow = root / "checkout", root / "shadow"
            for tree in (checkout, shadow):
                (tree / "Devkit/desktop/windows").mkdir(parents=True)
                (tree / "Devkit/gpui/target/release").mkdir(parents=True)
                shutil.copy(DEVKIT / "desktop/windows/test.sh", tree / "Devkit/desktop/windows")
            tools = root / "bin"
            tools.mkdir()
            log = root / "swift-directory"
            swift = tools / "swift"
            swift.write_text('#!/bin/sh\npwd -P > "$LOOM_TEST_LOG"\n', encoding="utf-8")
            swift.chmod(0o755)
            environment = {
                **os.environ,
                "CDPATH": str(shadow / "Devkit/desktop"),
                "PATH": f"{tools}{os.pathsep}{os.environ['PATH']}",
                "LOOM_TEST_LOG": str(log),
                "BASH_FUNC_pwd%%": '() { [ "${1:-}" != -W ] || shift; builtin pwd "$@"; }',
            }
            environment.pop("LOOM_HOST_LIBRARY", None)
            result = subprocess.run(
                ["bash", "windows/test.sh"], cwd=checkout / "Devkit/desktop",
                env=environment, capture_output=True, text=True, check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(Path(log.read_text().strip()), checkout / "Devkit/desktop")
