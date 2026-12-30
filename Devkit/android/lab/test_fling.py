import unittest

from fling import result
from pair import decide


class LongFling(unittest.TestCase):
    def setUp(self):
        self.history = {"error": None, "presented": 801, "counts": {"swift_frames": 500}, "swift_first": {"114": 490, "12": 10},
                        "checkpoints": [[str(1 + 20 * min(i, 10-i))] for i in range(11)],
                        "input": ["cp8597704993.8597704993.-1", *(["history"] * 10)],
                        "gaps": [{"gap_ms": n, "frame": n, "stages": {"swift": [12, 10]}} for n in range(120, 110, -1)]}
        self.doc = {"variant": "app", "done": True, "scenes": {"history-fling": [self.history]}}

    def test_crosses_load_edge(self):
        self.assertIs(result(self.doc, "history-fling", "app"), self.history)
        self.history["checkpoints"] = [["1"], ["43"]] * 5 + [["1200"]]
        with self.assertRaisesRegex(ValueError, "50"):
            result(self.doc, "history-fling", "app")

    def test_row_keys_are_allocated_by_the_binding(self):
        self.history["checkpoints"] = [[str(key)] for key in (1, 33, 21, 12, 107, 96, 111, 10, 23, 39, 3)]
        result(self.doc, "history-fling", "app")

    def test_check_both_directions(self):
        self.history["checkpoints"][6:] = [["101"]] * 5
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "app")

    def test_reject_mismatched_causes(self):
        self.history["swift_first"]["67"] = 1
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "app")

    def test_count_at_most_one_entry_per_draw(self):
        self.history["counts"]["swift_draws"] = 411
        self.history["swift_draw_first"] = {"114": 407, "12": 4}
        result(self.doc, "history-fling", "app")
        for wrong in (410, 501, 802):
            with self.subTest(draws=wrong), self.assertRaisesRegex(ValueError, "draws"):
                self.history["counts"]["swift_draws"] = wrong
                if wrong > 411:
                    self.history["swift_draw_first"] = {"114": wrong}
                result(self.doc, "history-fling", "app")

    def test_reject_failed_or_wrong_build(self):
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "headless")
        self.history["error"] = "tap failed"
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "app")

    def test_pair_requires_valid_long_fling_trials(self):
        for scene, touches in (("history-fling", self.history["input"]), ("list-fling", ["list"] * 10)):
            with self.subTest(scene=scene):
                visits = self.history["checkpoints"] if scene == "history-fling" else [[f"cp{min(i, 10-i)}"] for i in range(11)]
                rows = [dict(self.history, input=touches, checkpoints=visits, refresh_hz=90, elapsed_ms=12000, missed=279,
                             viewport=[400, 800], backend="vulkan", cpu_ms={"main": {"mean": cpu}})
                        for cpu in (4, 3, 4, 3)]
                docs = [dict(self.doc, trial=f"demo-{i}", scenes={scene: [row]}) for i, row in enumerate(rows)]
                self.assertEqual(decide("demo", "app", [scene], docs)["decision"], {scene: "faster"})
                for row in rows:
                    row.update(presented=10, missed=1070, gaps=[{"frame": n, "gap_ms": 1000} for n in range(2, 11)])
                with self.assertRaisesRegex(ValueError, "insufficient presentations"):
                    decide("demo", "app", [scene], docs)

    def test_list_requires_ten_longest_gaps(self):
        self.doc["scenes"] = {"list-fling": [self.history]}
        self.history["input"] = ["list"] * 10
        self.history["checkpoints"] = [[f"cp{min(i, 10-i)}"] for i in range(11)]
        result(self.doc, "list-fling", "app")
        self.history["gaps"].pop()
        with self.assertRaises(ValueError):
            result(self.doc, "list-fling", "app")


if __name__ == "__main__":
    unittest.main()
