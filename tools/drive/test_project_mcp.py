import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


class ProjectToolsTests(unittest.TestCase):
    def run_tools(self, folder, *calls, prelude=None):
        requests = [{"method": "initialize", "params": {"protocolVersion": "2025-03-26"}},
                    {"method": "tools/list"}]
        requests += [dict(method="tools/call", params=dict(name=name, arguments=args)) for name, args in calls]
        payload = "".join(json.dumps(dict(jsonrpc="2.0", id=i, **request)) + "\n" for i, request in enumerate(requests))
        command = [sys.executable, "-I", "-B", str(Path(__file__).with_name("drive.py")), "--mcp", folder]
        if prelude:
            command.extend(["--prelude", prelude])
        result = subprocess.run(command,
                                input=payload, encoding="utf-8", capture_output=True, timeout=120)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], list(range(len(requests))))
        self.assertEqual(replies[0]["result"]["protocolVersion"], "2025-03-26")
        self.assertEqual([t["name"] for t in replies[1]["result"]["tools"]], ["loom_drive", "loom_survey", "loom_run_check"])
        return [r["result"] for r in replies[2:]]

    def test_drive_and_survey(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "test.loom"
            path.write_text('Button("Save") { emit("saved") }.id("save")', encoding="utf-8")
            step = dict(press=dict(role="button", text="Save"))
            drive, survey = self.run_tools(folder, ("loom_drive", dict(screen="test.loom", steps=[step], motion=True, duration=200, strip=True)),
                                           ("loom_survey", dict(screens=["test.loom"], cases=["default"], jobs=1)))
            self.assertFalse(drive["isError"], drive)
            self.assertIn("saved", drive["content"][0]["text"])
            self.assertIn("12 frames", drive["content"][0]["text"])
            self.assertEqual([x["mimeType"] for x in drive["content"][1:]], ["image/png"] * 5)
            self.assertFalse(survey["isError"], survey)
            self.assertIn('"actions": 1', survey["content"][0]["text"])

    @unittest.skipIf(os.name == "nt", "runs a shell script")
    def test_running_check_reports_findings_without_an_error(self):
        with tempfile.TemporaryDirectory() as folder:
            tools = Path(folder, "loom-tools")
            tools.write_text('#!/bin/sh\n[ "$2" = --check ] || exit 2\ngrep -q broken "$1" && exit 2\necho "$1:7: rows-jump"\nexit 1\n')
            tools.chmod(0o755)
            Path(folder, "page.loom").write_text('Text("a")', encoding="utf-8")
            Path(folder, "broken.loom").write_text("broken", encoding="utf-8")
            with mock.patch.dict(os.environ, LOOM_TOOLS=str(tools)):
                found, broken = self.run_tools(folder, ("loom_run_check", dict(screen="page.loom")), ("loom_run_check", dict(screen="broken.loom")))
            self.assertFalse(found["isError"], found)
            self.assertEqual(found["content"][0]["text"], "page.loom:7: rows-jump\n")
            self.assertTrue(broken["isError"], broken)

    def test_project_prelude_keeps_its_contracts_only(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            profile = root / "profile"
            (profile / "families").mkdir(parents=True)
            (profile / "prelude.loom").write_text('component CoreButton() { Text("Button") }', encoding="utf-8")
            (profile / "families" / "buttons.loom").write_text('component Other() { Text("Other") }', encoding="utf-8")
            registry = {"contracts": {"Pill": {"base": "CoreButton", "parameters": []}}}
            (profile / "contracts.json").write_text(json.dumps(registry), encoding="utf-8")
            (root / "contracts.json").write_text('{"unrelated":true}', encoding="utf-8")
            screen = root / "screen.loom"
            screen.write_text("""
import json
from pathlib import Path
import sys
prelude = Path(sys.argv[sys.argv.index("--prelude") + 1])
contracts = prelude.with_name("contracts.json")
if not contracts.is_file():
    print("missing prelude contracts")
    raise SystemExit(2)
assert (prelude.parent / "families" / "buttons.loom").is_file()
print(json.dumps(json.loads(contracts.read_text(encoding="utf-8"))))
print("unrelated copied:", (Path(__file__).parent / "contracts.json").is_file())
""", encoding="utf-8")
            driver = str(Path(__file__).with_name("drive.py").resolve())
            with mock.patch.dict(os.environ, LOOM_TOOLS=sys.executable):
                direct = subprocess.run([sys.executable, "-I", "-B", driver, str(screen), "--check",
                                         "--prelude", str(profile / "prelude.loom")],
                                        capture_output=True, encoding="utf-8", timeout=30)
                self.assertEqual(direct.returncode, 0, direct.stderr)
                self.assertIn(json.dumps(registry), direct.stdout)
                self.assertIn("unrelated copied: True", direct.stdout)
                checked, = self.run_tools(folder, ("loom_run_check", dict(screen="screen.loom")),
                                          prelude="profile/prelude.loom")
            self.assertFalse(checked["isError"], checked)
            self.assertIn(json.dumps(registry), checked["content"][0]["text"])
            self.assertIn("unrelated copied: False", checked["content"][0]["text"])
            contracts = profile / "contracts.json"
            contracts.write_bytes(b" " * ((2 << 20) + 1))
            with mock.patch.dict(os.environ, LOOM_TOOLS=sys.executable):
                too_large, = self.run_tools(folder, ("loom_run_check", dict(screen="screen.loom")),
                                            prelude="profile/prelude.loom")
                self.assertTrue(too_large["isError"], too_large)
                self.assertIn("project exceeds", too_large["content"][0]["text"])
                contracts.unlink()
                try:
                    contracts.symlink_to(root / "contracts.json")
                except OSError:
                    pass
                else:
                    linked, = self.run_tools(folder, ("loom_run_check", dict(screen="screen.loom")),
                                             prelude="profile/prelude.loom")
                    self.assertTrue(linked["isError"], linked)
                    self.assertIn("missing prelude contracts", linked["content"][0]["text"])

    def test_cannot_leave_project(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp) / "game"
            folder.mkdir()
            outside = Path(tmp) / "other.loom"
            outside.write_text('Text("PRIVATE")', encoding="utf-8")
            try:
                (folder / "link.loom").symlink_to(outside)
            except OSError:
                pass
            results = self.run_tools(folder, ("loom_drive", dict(screen="../other.loom")),
                                     ("loom_drive", dict(screen="link.loom")),
                                     ("loom_drive", dict(screen=str(outside))),
                                     ("loom_drive", dict(screen="main.loom", strip="attack.svg")),
                                     ("loom_survey", dict(screens=["../other.loom"])),
                                     ("loom_run_check", dict(screen="../other.loom")),
                                     ("loom_run_check", dict(screen="link.loom")),
                                     ("loom_drive", dict(screen="main.loom", request="../token")),
                                     ("loom_drive", dict(screen="main.loom", steps="--all")))
            for result in results:
                self.assertTrue(result["isError"], result)
                self.assertNotIn("PRIVATE", str(result))


if __name__ == "__main__":
    unittest.main()
