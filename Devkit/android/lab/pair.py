import json
import math
from pathlib import Path
import re
import sys

from fling import result as fling_result


def sample(scene, row):
    if row["error"] is not None:
        raise ValueError(f"{scene}: {row['error']}")
    seconds = row["elapsed_ms"] / 1000
    hz, count, missed = row["refresh_hz"], row["presented"], row["missed"]
    if not all(math.isfinite(x) for x in [seconds, hz, count, missed]) or min(seconds, hz) <= 0 or min(count, missed) < 0:
        raise ValueError("invalid counters")
    if scene in ("idle", "app-rest"):
        return None
    if count < 1:
        raise ValueError("no presentations")
    cpu = row["cpu_ms"]["main"]["mean"]
    if not math.isfinite(cpu) or cpu <= 0:
        raise ValueError("invalid CPU time")
    return cpu, count / seconds, missed / (count + missed)


def compare(a, b):
    if a is None or b is None:
        return "inconclusive"
    cpu = 1 - b[0] / a[0]
    fps = b[1] / a[1] - 1
    misses = a[2] - b[2]
    if max(abs(cpu), abs(fps), abs(misses)) <= .03:
        return "similar"
    if min(cpu, fps, misses) >= -.03 and max(cpu, fps) >= .08:
        return "faster"
    if max(cpu, fps, misses) <= .03 and min(cpu, fps) <= -.08:
        return "slower"
    return "inconclusive"


class DisplayMismatch(ValueError):
    pass


def decide(name, variant, scenes, docs):
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,60}", name) or not re.fullmatch(r"[A-Za-z0-9_-]{1,60}", variant):
        raise ValueError("invalid request")
    if not scenes or len(set(scenes)) != len(scenes) or len(docs) > 6:
        raise ValueError("invalid trial count or scene list")
    if any(s == "all" or s.startswith("pair-") or not re.fullmatch(r"[a-z][a-z0-9-]{0,63}", s) for s in scenes):
        raise ValueError("use explicit scene names")
    if "app-start" in scenes or (len(scenes) > 1 and {"history-fling", "list-fling"}.intersection(scenes)):
        raise ValueError("send app-start as a single ordinary request, and each long fling separately")
    samples = {s: [] for s in scenes}
    config = {}
    for i, doc in enumerate(docs):
        if doc.get("trial") != f"{name}-{i}" or doc.get("done") is not True or doc.get("variant") != variant:
            raise ValueError("wrong trial, variant or incomplete result")
        if set(doc["scenes"]) != set(scenes):
            raise ValueError("mismatched scenes")
    for i, doc in enumerate(docs):
        for s in scenes:
            if s in ("history-fling", "list-fling"):
                row = fling_result(doc, s, variant)
            else:
                row, = doc["scenes"][s]
            samples[s].append(sample(s, row))
            for key in ("refresh_hz", "viewport", "backend", "scroll_mode"):
                value = row.get(key) if key == "scroll_mode" else row[key]
                if value != config.setdefault((s, key), value):
                    raise DisplayMismatch(f"{s} trial {i} changed {key}")
    n = len(docs)
    if n in (4, 6):
        decision = {}
        for s, rows in samples.items():
            votes = {compare(a, b) for a, b in zip(rows[::2], rows[1::2])}
            decision[s] = votes.pop() if len(votes) == 1 else "inconclusive"
        if n == 6 or "inconclusive" not in decision.values():
            return {"action": "done", "done": True, "variant": variant, "decision": decision, "trials": docs}
    return {"action": "run", "slot": "ab"[n % 2], "scene": f"pair-{name}-{n}," + ",".join(scenes)}


def response(name, variant, scenes, docs):
    try:
        return decide(name, variant, scenes, docs)
    except DisplayMismatch as error:
        return {"action": "done", "done": True, "variant": variant, "error": "invalid pair",
                "reason": str(error), "diagnostics": docs}


if __name__ == "__main__":
    name, variant, scenes, *files = sys.argv[1:]
    print(json.dumps(response(name, variant, scenes.split(","), [json.loads(Path(f).read_bytes()) for f in files]), allow_nan=False))
