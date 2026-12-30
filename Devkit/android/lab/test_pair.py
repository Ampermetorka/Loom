import copy
import unittest

from pair import decide, response


def run(i, cpu=4., frames=80):
    sample = {"presented": frames, "elapsed_ms": 1000, "refresh_hz": 90, "viewport": [360, 800],
              "cpu_ms": {"main": {"mean": cpu}}, "missed": 90-frames, "backend": "vulkan", "error": None}
    return {"trial": f"demo-{i}", "variant": "rust", "done": True, "scenes": {"list": [sample]}}


class Pair(unittest.TestCase):
    def check_runs(self, docs):
        return decide("demo", "rust", ["list"], docs)

    def test_relay_bounds_and_profile(self):
        for name, scenes in (("a"*61, ["list"]), ("demo", ["app-start"]), ("demo", ["list-fling", "app-chat"])):
            with self.assertRaises(ValueError):
                decide(name, "app", scenes, [])
        self.assertEqual(decide("demo", "app", ["history-fling"], [])["scene"], "pair-demo-0,history-fling")

    def test_alternate(self):
        docs = []
        for i in range(4):
            task = self.check_runs(docs)
            self.assertEqual(task["action"], "run")
            self.assertEqual(task["slot"], "ab"[i % 2])
            self.assertEqual(task["scene"], f"pair-demo-{i},list")
            docs.append(run(i, 3 if i % 2 else 4))
        result = self.check_runs(docs)
        self.assertEqual(result["decision"]["list"], "faster")
        self.assertEqual(result["trials"], docs)
        self.assertTrue(result["done"])

    def test_tie_and_harm(self):
        docs = [run(i) for i in range(4)]
        self.assertEqual(self.check_runs(docs)["decision"]["list"], "similar")
        self.assertEqual(self.check_runs([run(i, 5 if i%2 else 4) for i in range(4)])["decision"]["list"], "slower")
        docs[3]["scenes"]["list"][0]["missed"] = 44
        self.assertEqual(self.check_runs(docs)["action"], "run")

    def test_disagreement_is_inconclusive(self):
        docs = [run(i, cpu) for i, cpu in enumerate([4, 3, 4, 5, 4, 3])]
        self.assertEqual(self.check_runs(docs[:4])["slot"], "a")
        self.assertEqual(self.check_runs(docs)["decision"]["list"], "inconclusive")
        conflict = [run(i, 3, 60) if i%2 else run(i) for i in range(4)]
        self.assertEqual(self.check_runs(conflict)["action"], "run")

    def test_invalid_results(self):
        for k, value in [("trial", "demo-0"), ("variant", "app"), ("done", False), ("scenes", {})]:
            broken = run(1)
            broken[k] = value
            with self.assertRaises(ValueError):
                self.check_runs([run(0), broken])
        for k, value in [("error", "bad"), ("elapsed_ms", 0), ("presented", 0), ("refresh_hz", 60), ("viewport", [20]), ("backend", "gl")]:
            broken = run(1)
            broken["scenes"]["list"][0][k] = value
            with self.assertRaises(ValueError):
                self.check_runs([run(0), broken])

    def test_mismatched_configuration_is_diagnostic_only(self):
        for key, value in (("viewport", [370, 740]), ("refresh_hz", 60), ("backend", "metal"),
                           ("scroll_mode", "swift-per-frame")):
            docs = [run(0), run(1)]
            for doc in docs:
                doc["scenes"]["list"][0]["scroll_mode"] = "retained"
            docs[1]["scenes"]["list"][0][key] = value
            result = response("demo", "rust", ["list"], docs)
            self.assertEqual(result["action"], "done")
            self.assertTrue(result["done"])
            self.assertEqual(result["error"], "invalid pair")
            self.assertIn(key, result["reason"])
            self.assertEqual(result["diagnostics"], docs)
            self.assertNotIn("trials", result)
            self.assertNotIn("decision", result)

    def test_diagnostics_do_not_accept_another_job(self):
        docs = [run(0), run(1)]
        docs[1]["trial"] = "other-1"
        docs[1]["scenes"]["list"][0]["backend"] = "metal"
        with self.assertRaisesRegex(ValueError, "wrong trial"):
            response("demo", "rust", ["list"], docs)

    def test_each_scene_must_agree(self):
        docs = [run(i) for i in range(4)]
        for doc in docs:
            doc["scenes"]["chat"] = copy.deepcopy(doc["scenes"]["list"])
        docs[1]["scenes"]["chat"][0]["cpu_ms"]["main"]["mean"] = 3
        self.assertEqual(decide("demo", "rust", ["list", "chat"], docs)["action"], "run")
