import unittest

from fling import result


class LongFling(unittest.TestCase):
    def setUp(self):
        self.history = {"error": None, "presented": 801, "counts": {"swift_frames": 500}, "swift_first": {"114": 490, "12": 10},
                        "checkpoints": [[str(1200 - 20 * min(i, 10-i))] for i in range(11)],
                        "input": ["f8597704992", *(["history"] * 10)],
                        "gaps": [{"gap_ms": n, "frame": n, "stages": {"swift": [12, 10]}} for n in range(120, 110, -1)]}
        self.doc = {"variant": "app", "done": True, "scenes": {"history-fling": [self.history]}}

    def test_crosses_load_edge(self):
        self.assertIs(result(self.doc, "history-fling", "app"), self.history)
        self.history["checkpoints"] = [["1200"], ["1189"]] * 5 + [["1200"]]
        with self.assertRaisesRegex(ValueError, "50"):
            result(self.doc, "history-fling", "app")

    def test_check_both_directions(self):
        self.history["checkpoints"][6:] = [["1100"]] * 5
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "app")

    def test_reject_mismatched_causes(self):
        self.history["swift_first"]["67"] = 1
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "app")

    def test_reject_failed_or_wrong_build(self):
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "headless")
        self.history["error"] = "tap failed"
        with self.assertRaises(ValueError):
            result(self.doc, "history-fling", "app")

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
