from collections import defaultdict
import json
from pathlib import Path
import sys


def launches(doc):
    if doc.get("variant") != "app" or doc.get("done") is not True:
        raise ValueError("Expected a complete offline app run")
    runs = [doc["scenes"]["app-start"]]
    if "prior" in doc:
        runs.insert(0, doc["prior"])
    if any(len(group) != 3 for group in runs):
        raise ValueError("Incomplete launch sequence")
    rows = [doc["setup"], *(row for group in runs for row in group)]
    phases = ("setup",) + ("cold", "warm", "resume") * len(runs)
    previous = None
    for phase, row in zip(phases, rows):
        launch = row["startup"]
        if row["error"] or row["presented"] <= 0 or launch["phase"] != phase:
            raise ValueError(f"Bad {phase} run, {row.get('error')}")
        if not 0 <= launch["first_ms"] <= launch["rows_ms"] <= launch["gesture_ms"]:
            raise ValueError(f"Invalid {phase} clock order")
        resume = phase == "resume"
        if (previous == launch["pid"]) != resume or (resume and (launch["background_ms"] or 0) <= 0):
            raise ValueError("Missing process restart or background transition")
        previous = launch["pid"]
    return rows


def interval_costs(events):
    totals = {}
    started = defaultdict(list)
    for event in sorted(events, key=lambda e: e["at"]):
        name = event["name"]
        if "thread" not in event:
            continue
        if not name.endswith(".end"):
            started[name, event["thread"]].append(event)
            continue
        name = name[:-4]
        stack = started[name, event["thread"]]
        if stack:
            begin = stack.pop()
            count, wall, cpu = totals.get(name, (0, 0, 0))
            totals[name] = count + 1, wall + event["at"] - begin["at"], cpu + event["cpu_ms"] - begin["cpu_ms"]
    return totals


def stages(row):
    s = row["startup"]
    later = [frame for frame in s["frames"] if frame[0] > s["first_ms"]]
    steps = [e for e in s["events"] if e.get("elapsed", 0) > 8 and e["at"] > s["first_ms"]]
    def mib(key):
        kib = row["memory"].get(key)
        return kib / 1024 if kib is not None else None
    return dict(first=s["first_ms"], rows=s["rows_ms"], touch=s["gesture_ms"], smooth=s["smooth_ms"],
                frames_over=sum(ms > 8 for _, ms, _ in later), tasks_over=len(steps),
                max_wall=max([ms for _, ms, _ in later] + [e["elapsed"] for e in steps], default=0),
                max_cpu=max([ms for _, _, ms in later] + [e["thread_ms"] for e in steps], default=0),
                rss=mib("vm_rss_kib"), hwm=mib("vm_hwm_kib"))


def number(n):
    return "-" if n is None else f"{n:.2f}"


def timeline(row):
    s = row["startup"]
    print("   at ms   Δwall    Δcpu   Δproc read KiB   rchar KiB  thread or stage")
    print("  Java activity", number(s["activity_ms"]), "CPU", number(s["activity_cpu_ms"]),
          "resume", number(s["resume_ms"]), "CPU", number(s["resume_cpu_ms"]), "background", number(s["background_ms"]))
    prior = {}
    for e in sorted(s["events"], key=lambda e: e["at"]):
        if "elapsed" in e:
            print(f'{e["at"]:8.2f} {e["elapsed"]:7.2f} {e["thread_ms"]:7.2f} {e["name"]:>36}')
            continue
        if e["name"].startswith(("gpu.", "page.")) and not e["name"].startswith("gpu.cache"):
            continue
        last = prior.get(e["thread"])
        values = []
        for key, scale in (("at", 1), ("cpu_ms", 1), ("process_ms", 1), ("read_bytes", 1024), ("rchar", 1024)):
            values.append(number((e[key] - last[key]) / scale if last and key in last and key in e else None))
        print(f'{e["at"]:8.2f}', *(f"{v:>8}" for v in values), e["thread"], e["name"])
        if "read_bytes" in e or "cpu_ms" in e and not e["name"].startswith("gpu."):
            prior[e["thread"]] = e
    for key, (count, ms, cpu) in interval_costs(s["events"]).items():
        print(f"  {key} x{count} summed wall {ms:.2f} thread CPU {cpu:.2f}")
    print("  slowest frames after first [at, wall, CPU]",
          [[round(n, 2) for n in frame] for frame in sorted(s["frames"][1:], key=lambda f: -f[1])[:5]])


if __name__ == "__main__":
    for path in sys.argv[1:]:
        if path.startswith("--"):
            continue
        for row in launches(json.loads(Path(path).read_text())):
            values = " ".join(f"{key}={number(value)}" for key, value in stages(row).items())
            print(Path(path).stem, row["startup"]["phase"], "pid", int(row["startup"]["pid"]), values)
            if "--timeline" in sys.argv:
                timeline(row)
