import copy
import importlib.machinery
import importlib.util
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import types
import unittest
from unittest.mock import patch

HOME = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("arena", str(HOME / "arena"))
arena = importlib.util.module_from_spec(importlib.util.spec_from_loader("arena", loader))
loader.exec_module(arena)


def report(value, **changes):
    tracks = {"time": arena.track([value * k for k in (1, 1.004, 0.996)], [value * 1.5] * 3), "instructions": arena.track([100, 100.1, 99.9]), "commits": arena.track([3])}
    bench = {"tracks": tracks, "heap": 10, "failed": {}, **changes}
    return {"repository": "r", "platform": "macos-ca", "commit": "c" * 40, "date": "2026-12-22", "machine": {"model": "m", "system": "s"}, "benches": {"fling": bench}}


class Rounds(unittest.TestCase):
    def test_each_round_pays_a_quarter_more_up_to_the_cap(self):
        self.assertEqual([arena.points(n, 0.05) for n in range(1, 11)], [50, 62, 78, 98, 122, 153, 191, 238, 298, 300])

    def test_a_large_gain_pays_half_more(self):
        self.assertEqual(arena.points(1, 0.15), 75)
        self.assertEqual(arena.points(20, 0.5), 450)
        self.assertEqual(arena.points(1, 0.5, "memory", "macos-gpui"), 150)
        self.assertEqual(arena.points(1, 0.3, "memory", "macos-gpui"), 100)
        self.assertEqual(arena.points(1, 0.15, "memory", "macos-gpui"), 75)
        self.assertEqual(arena.points(1, 0.5, "memory", "macos-ca"), 75)
        self.assertEqual(arena.points(1, 0.5, "settled-memory", "macos-gpui"), 150)
        self.assertEqual(arena.points(1, 0.5, "time", "macos-gpui"), 75)
        self.assertEqual(arena.cap([{"track": "memory", "gain": 0.6}], "macos-gpui"), 1350)


class Judging(unittest.TestCase):
    def test_the_same_numbers_win_nothing(self):
        result = arena.compare(report(10), report(10))
        self.assertFalse(result["passed"])
        self.assertEqual(result["worse"], [])

    def test_a_clear_gain_wins_the_first_round(self):
        result = arena.compare(report(10), report(9))
        self.assertTrue(result["passed"])
        self.assertEqual([(r["track"], r["round"], r["points"]) for r in result["wins"]], [("time", 1, 50)])

    def test_two_percent_is_not_enough(self):
        self.assertFalse(arena.compare(report(10), report(9.8))["passed"])

    def test_a_gain_inside_the_noise_is_not_a_win(self):
        head = report(9)
        head["benches"]["fling"]["tracks"]["time"]["batches"] = [[8, 9, 10], [10, 9.6, 8.2]]
        self.assertFalse(arena.compare(report(10), head)["passed"])

    def test_another_track_getting_worse_blocks_the_win(self):
        head = report(9)
        head["benches"]["fling"]["tracks"]["instructions"] = arena.track([110, 110.1, 109.9])
        result = arena.compare(report(10), head)
        self.assertFalse(result["passed"])
        self.assertEqual([r["track"] for r in result["worse"]], ["instructions"])

    def test_another_bench_getting_worse_blocks_the_win(self):
        one, two = report(10)["benches"], report(10)["benches"]
        two["fling"]["tracks"]["instructions"] = arena.track([110, 110.1, 109.9])
        self.assertFalse(arena.compare(report(10), report(9), ({"grid": one["fling"]}, {"grid": two["fling"]}))["passed"])

    def test_pictures_heap_failures_and_edited_benches_block_the_win(self):
        changed = {"compared": 1, "unsteady": 0, "changed": ["fling/1-day.png"], "missing": []}
        self.assertFalse(arena.compare(report(10), report(9), pictures=changed)["passed"])
        self.assertFalse(arena.compare(report(10), report(9, heap=500))["passed"])
        self.assertFalse(arena.compare(report(10), report(9, failed={"fling": "crashed"}))["passed"])
        self.assertFalse(arena.compare(report(10), report(9), edited=["tools/arena/arena"])["passed"])

    def test_times_measured_on_a_busy_machine_are_not_judged(self):
        self.assertFalse(arena.compare(report(10), report(8, busy=True))["passed"])
        self.assertEqual(arena.compare(report(10), report(12, busy=True))["worse"], [])

    def test_a_faster_time_has_to_repeat_and_the_smaller_gain_counts(self):
        def again(before, after):
            return arena.compare(report(10), report(8), repeat=(report(before)["benches"], report(after)["benches"]))
        lost = again(10, 10)
        self.assertFalse(lost["passed"])
        self.assertEqual([r["result"] for r in lost["rows"] if r["track"] == "time"], ["once"])
        self.assertIn("not when repeated", arena.markdown(lost))
        self.assertAlmostEqual(again(10, 9)["wins"][0]["gain"], 0.1)
        self.assertAlmostEqual(again(10, 7)["wins"][0]["gain"], 0.2)
        self.assertEqual(again(10, 9)["points"], 50)
        busy = arena.compare(report(10), report(8), repeat=(report(10)["benches"], report(8, busy=True)["benches"]))
        self.assertFalse(busy["passed"])

    def test_fewer_instructions_need_no_repeat(self):
        head = report(10)
        head["benches"]["fling"]["tracks"]["instructions"] = arena.track([90, 90.1, 89.9])
        same = report(10)["benches"]
        self.assertEqual([r["track"] for r in arena.compare(report(10), head, repeat=(same, same))["wins"]], ["instructions"])

    def test_reaching_a_target_wins(self):
        head = report(10)
        head["benches"]["fling"]["tracks"]["commits"] = arena.track([1])
        self.assertEqual([r["track"] for r in arena.compare(report(10), head)["wins"]], ["commits"])

    def test_a_target_that_only_gets_closer_does_not_win(self):
        head = report(10)
        head["benches"]["fling"]["tracks"]["commits"] = arena.track([2])
        self.assertFalse(arena.compare(report(10), head)["passed"])


class Pictures(unittest.TestCase):
    def test_a_picture_changed_only_if_it_never_matches(self):
        with tempfile.TemporaryDirectory() as name:
            folder = pathlib.Path(name)
            for take, shots in {"base": "ax", "base-2": "bx", "head": "by", "head-2": "cz"}.items():
                (folder / take).mkdir()
                for file, text in zip(("flicker.png", "steady.png"), shots):
                    (folder / take / file).write_text(text)
            result = arena.compare_pictures(folder)
            self.assertEqual((result["changed"], result["missing"], result["unsteady"]), (["steady.png"], [], 1))


class Records(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        self.records = str(self.folder / "records.json")
        self.save("base.json", report(10))
        arena.record(types.SimpleNamespace(records=self.records, reports=[str(self.folder / "base.json")], force=False))

    def save(self, name, value):
        (self.folder / name).write_text(json.dumps(value))
        return str(self.folder / name)

    def entry(self):
        return arena.load(self.records)["benches"]["fling"]["macos-ca"]["time"]

    def win(self, number, before, after, unpaid=False):
        result = self.save("result.json", arena.compare(report(before), report(after), records=arena.load(self.records)))
        arena.win(types.SimpleNamespace(records=self.records, results=[result], pr=number, login="someone", unpaid=unpaid))

    def test_a_win_opens_the_next_round_and_a_revoke_reopens_it(self):
        first = copy.deepcopy(self.entry())
        self.win("a#1", 10, 9)
        self.assertEqual((self.entry()["round"], self.entry()["won"][0]["points"]), (2, 50))
        self.win("a#2", 9, 8.5)
        self.assertEqual((self.entry()["round"], self.entry()["won"][1]["points"]), (3, 62))
        arena.revoke(types.SimpleNamespace(records=self.records, pr="a#2"))
        self.assertEqual(self.entry()["round"], 2)
        arena.revoke(types.SimpleNamespace(records=self.records, pr="a#1"))
        self.assertEqual(self.entry(), first)

    def test_an_unpaid_win_still_moves_the_record(self):
        self.win("a#3", 10, 9, unpaid=True)
        self.assertEqual((self.entry()["won"][0]["points"], self.entry()["median"]), (0, 9))

    def judged(self, before, after, instructions=(100, 100)):
        one, two = report(before), report(after)
        for side, value in zip((one, two), instructions):
            side["benches"]["fling"]["tracks"]["instructions"] = arena.track([value] * 3)
        return arena.compare(one, two, records=arena.load(self.records))

    def test_instructions_must_beat_the_record_itself(self):
        self.assertFalse(self.judged(10, 10, (120, 105))["passed"])
        self.assertEqual([r["track"] for r in self.judged(10, 10, (100, 90))["wins"]], ["instructions"])

    def test_times_are_judged_against_the_base_beside_them(self):
        result = self.judged(20, 18)
        self.assertTrue(result["passed"])
        arena.win(types.SimpleNamespace(records=self.records, results=[self.save("slow.json", result)], pr="a#1", login="someone", unpaid=False))
        self.assertAlmostEqual(self.entry()["median"], 9)

    def test_undoing_a_regression_wins_no_time(self):
        self.assertEqual(self.judged(11, 10, (110, 109))["wins"], [])

    def test_a_result_from_before_the_last_win_is_measured_again(self):
        early = self.save("early.json", self.judged(10, 8))
        self.win("a#1", 10, 9)
        arena.win(types.SimpleNamespace(records=self.records, results=[early], pr="a#2", login="someone", unpaid=False))
        self.assertEqual((self.entry()["round"], len(self.entry()["won"])), (2, 1))

    def test_a_track_that_is_mostly_noise_gets_no_record(self):
        loud = report(10, tracks={"time": arena.track([10, 10, 10]), "memory": arena.track([1, 2, 5])})
        path = str(self.folder / "loud.json.records")
        arena.record(types.SimpleNamespace(records=path, reports=[self.save("loud.json", loud)], force=False))
        self.assertEqual(list(arena.load(path)["benches"]["fling"]["macos-ca"]), ["time"])

    def test_a_track_without_a_record_has_no_rounds(self):
        records = arena.load(self.records)
        del records["benches"]["fling"]["macos-ca"]["time"]
        self.assertFalse(arena.compare(report(10), report(9), records=records)["passed"])

    def test_one_pull_request_wins_a_track_once(self):
        self.win("a#1", 10, 9)
        with self.assertRaises(SystemExit):
            self.win("a#1", 9, 8)


class Table(unittest.TestCase):
    def test_redirected_table_uses_utf8(self):
        with tempfile.TemporaryDirectory() as name:
            records = pathlib.Path(name) / "records.json"
            records.write_text(json.dumps({"benches": {"fling": {"windows": {"commits": {
                "median": 3, "p95": 3, "noise": 0, "round": 1, "won": []
            }}}}}), encoding="utf-8")
            command = [sys.executable, "-B", str(HOME / "arena"), "table", "fling", "--records", str(records)]
            reference = subprocess.run(command, env={**os.environ, "PYTHONIOENCODING": "utf-8"}, capture_output=True, check=True)
            result = subprocess.run(command, env={**os.environ, "PYTHONIOENCODING": "cp1251"}, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr.decode("utf-8", "replace"))
            self.assertEqual(result.stdout, reference.stdout)
            self.assertIn("goal ≤ 1".encode("utf-8"), result.stdout)
            self.assertIn("–".encode("utf-8"), result.stdout)


class Files(unittest.TestCase):
    def test_screen_metrics_from_rust(self):
        run = dict(firstFrameMs=2, settleMs=3, updateMs=4, scrollMs=5, openMs=1, longestFrameMs=2,
                   millijoules=0.5, megaInstructions=11, megabytes=3, heapBlocks=80)
        report = dict(screens={"card": [run]}, runs=1, leakedBlocksPerOpen=None, failed={})
        report["processSamples"] = [
            dict(instructions=12000000, cycles=20000000, nanojoules=500000, heapBlocks=1000),
            dict(instructions=23000000, cycles=30000000, nanojoules=1000000, heapBlocks=1080),
        ]
        result = arena.screen_tracks(report, ["one"], "rust")["one"]
        self.assertEqual(result["tracks"]["time"]["batches"], [[14]])
        self.assertEqual(result["tracks"]["instructions"]["batches"], [[11]])
        self.assertEqual(result["heap"], 80)
        self.assertNotIn("commits", result["tracks"])
        self.assertEqual(result["tracks"]["memory"]["batches"], [[3]])
        run["megabytes"] = None
        self.assertNotIn("memory", arena.screen_tracks(report, ["one"], "rust")["one"]["tracks"])
        del report["processSamples"][1]["heapBlocks"]
        with self.assertRaisesRegex(SystemExit, "process counters"):
            arena.screen_tracks(report, ["one"], "rust")
        del report["processSamples"]
        with self.assertRaisesRegex(SystemExit, "process counters"):
            arena.screen_tracks(report, ["one"], "rust")

    def test_a_screen_can_name_its_scenario(self):
        with tempfile.TemporaryDirectory() as root:
            folder = pathlib.Path(root).resolve() / "packages/A/Sources/A/Loom"
            folder.mkdir(parents=True)
            for name in ("a.one.loom", "a.two.loom", "a.two.test.loom"):
                (folder / name).touch()
            with patch.object(arena, "load", return_value={}):
                found = arena.Suite(root).screens({"screens": ["a.one@full state", "a.two", "a.gone"]})
            self.assertEqual(found, [f"{folder / 'a.one.loom'}@full state", str(folder / "a.two.loom")])

    def test_screens_skip_the_loom_package(self):
        with tempfile.TemporaryDirectory() as root:
            packages = pathlib.Path(root).resolve() / "packages"
            for package in ("Loom", "LoomChat"):
                folder = packages / package / "Sources/Shared/Loom"
                folder.mkdir(parents=True)
                (folder / f"{package}.loom").touch()
            with patch.object(arena, "load", return_value={}):
                found = arena.Suite(root).screens({"screens": ["Loom", "LoomChat"]})
            self.assertEqual(found, [str(packages / "LoomChat/Sources/Shared/Loom/LoomChat.loom")])


if __name__ == "__main__":
    unittest.main()
