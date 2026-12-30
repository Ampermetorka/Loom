import unittest
from startup import interval_costs, launches, stages


def run(phase, pid):
    return {"error": None, "refresh_hz": 90, "presented": 3, "memory": {"vm_rss_kib": 2048},
            "startup": {"phase": phase, "pid": pid, "background_ms": 230, "first_ms": 10, "rows_ms": 40,
                        "gesture_ms": 51, "smooth_ms": None, "frames": [[10, 9, 8], [40, 24, 15], [90, 5, 4]],
                        "events": [{"name": "main.task", "at": 20, "elapsed": 9, "thread_ms": 5}]}}


class Startup(unittest.TestCase):
    def setUp(self):
        self.rows = [run("cold", 21), run("warm", 47), run("resume", 47)]
        self.doc = {"variant": "app", "done": True, "setup": run("setup", 19), "scenes": {"app-start": self.rows}}

    def test_requires_real_restarts_and_return(self):
        self.assertEqual(len(launches(self.doc)), 4)
        for key, value in (("background_ms", 0), ("pid", 88), ("gesture_ms", 8)):
            with self.subTest(key=key):
                row = self.rows[-1]["startup"]
                previous = row[key]
                row[key] = value
                with self.assertRaises(ValueError):
                    launches(self.doc)
                row[key] = previous
        self.rows[0]["startup"]["pid"] = 47
        with self.assertRaises(ValueError):
            launches(self.doc)

    def test_alternating_launches(self):
        self.doc["prior"] = [run("cold", 7), run("warm", 16), run("resume", 16)]
        self.assertEqual([r["startup"]["pid"] for r in launches(self.doc)], [19, 7, 16, 16, 21, 47, 47])
        self.doc["prior"][2]["error"] = "missing background"
        with self.assertRaises(ValueError):
            launches(self.doc)

    def test_same_process_between_pairs(self):
        self.doc["prior"] = [run("cold", 7), run("warm", 21), run("resume", 21)]
        with self.assertRaises(ValueError):
            launches(self.doc)

    def test_fail_closed(self):
        self.doc["variant"] = "rust"
        with self.assertRaises(ValueError):
            launches(self.doc)
        self.doc["variant"] = "app"
        self.rows[1]["error"] = "no motion"
        with self.assertRaises(ValueError):
            launches(self.doc)

    def test_counts_after_first_frame(self):
        stats = stages(self.rows[0])
        self.assertEqual((stats["frames_over"], stats["tasks_over"], stats["max_cpu"]), (1, 1, 15))
        self.assertIsNone(stats["smooth"])

    def test_optional_process_memory(self):
        row = self.rows[0]
        for memory, expected in (
                ({"vm_rss_kib": None, "vm_hwm_kib": 3072}, (None, 3)),
                ({"vm_rss_kib": 2048, "vm_hwm_kib": None}, (2, None)),
                ({"vm_rss_kib": 0}, (0, None))):
            with self.subTest(memory=memory):
                row["memory"] = memory
                stats = stages(row)
                self.assertEqual((stats["rss"], stats["hwm"]), expected)

    def test_worker_interleaving(self):
        def event(name, thread, at, cpu):
            return dict(name=name, at=at, cpu_ms=cpu, thread=thread)
        events = [event("gpu.render_pipeline", "A", 11, 1), event("gpu.render_pipeline", "B", 13, 12),
                  event("gpu.render_pipeline.end", "A", 40, 8), event("gpu.render_pipeline.end", "B", 46, 38)]
        self.assertEqual(interval_costs(events)["gpu.render_pipeline"], (2, 62, 33))


if __name__ == "__main__":
    unittest.main()
