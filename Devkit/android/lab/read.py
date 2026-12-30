import json
from fling import result
import sys
from pathlib import Path

if len(sys.argv) == 1:
    raise SystemExit("usage: python3 -B read.py result.json [other.json ...]")

failed = False
print("scene   Hz    shown miss   first   main p50/p90/p99     CPU    layout record prepare submit vsync_age acquire stage encode finish queue present poll swift GPU     layouts records uploads(B) draws passes allocs placements swiftCalls points scroll_mode RSS(MiB) graphics(MiB) backend mid MHz")
for path in sys.argv[1:]:
    doc = json.loads(Path(path).read_text())
    if doc.get("error"):
        raise SystemExit(f"{path} {doc['error']} {doc.get('reason', '')}".strip())
    if doc.get("done") is not True:
        raise SystemExit(f"{path} incomplete")
    print(path, doc["variant"])
    if "trials" in doc:
        print("Paired decisions", doc["decision"])
    if not doc.get("trials", [doc]):
        raise SystemExit(f"{path} empty pair")
    for trial in doc.get("trials", [doc]):
        if not trial.get("scenes"):
            raise SystemExit(f"{path} no scenes")
        if trial.get("trial"):
            print(trial["trial"])
        for name, runs in trial["scenes"].items():
            long_fling = name in ("history-fling", "list-fling")
            if long_fling:
                try:
                    result(trial, name, "headless" if doc["variant"] == "headless" else "app")
                except ValueError as error:
                    print(f"{name} excluded from comparisons, {error}")
                    failed = True
            if len(runs) != (1 if long_fling or trial.get("trial") else 3):
                raise SystemExit(f"{name} wrong repeat count")
            for run in runs:
                ms, counts = run["ms"], run["counts"]

                def fmt(n):
                    return f"{n:6.2f}" if n is not None else "     -"

                def memory(key):
                    kib = (run.get("memory") or {}).get(key)
                    return fmt(kib / 1024 if kib is not None else None)

                def duration(key, percentile="p50"):
                    return fmt((ms.get(key) or {}).get(percentile))

                print(f"{name:6} {run['refresh_hz']:5.1f} {run['presented']:5} {run['missed']:4}",
                      fmt(run["first_frame_ms"]), *(duration("main", p) for p in ["p50", "p90", "p99"]),
                      fmt((run.get("cpu_ms", {}).get("main") or {}).get("p50")),
                      *(duration(k) for k in ["layout", "record", "prepare", "submit", "vsync_age", "acquire", "staging", "encode", "finish", "queue", "present", "poll", "swift", "gpu"]),
                      *(counts[k] for k in ["layouts", "records", "uploads_bytes", "draws", "passes", "allocations"]),
                      counts.get("placements", "-"), counts.get("swift_calls", "-"), round(run["scroll_points"]) if run.get("scroll_points") is not None else "-", run.get("scroll_mode", "-"),
                      memory("vm_rss_kib"), memory("graphics_kib"), run.get("backend", "-"),
                      "/".join(str(round(khz / 1000)) for khz in run.get("mid_cpu_khz", run.get("cpu_khz", [])) if khz), run["error"] or "")
                if long_fling:
                    print("  main CPU p50/p90/p99", *(fmt((run["cpu_ms"]["main"] or {}).get(k)) for k in ("p50", "p90", "p99")),
                          "GPU p90", duration("gpu", "p90"), "Swift first cause", run.get("swift_draw_first", run.get("swift_first")),
                          "moved strokes", run.get("moved_strokes"), "row keys", run.get("row_key_range", run.get("message_range")))
                    for gap in run.get("gaps", []):
                        print(f"  frame {gap['frame']:4}", "gap", fmt(gap["gap_ms"]), "CPU", fmt(gap["cpu_ms"]),
                              "off CPU", fmt(gap["off_cpu_ms"]), "Swift causes", gap["swift"], "sources", gap["sources"])
                        print("    stage wall/CPU", *(f"{k}={v[0]:.2f}/{v[1]:.2f}" for k, v in gap["stages"].items() if v[0] >= .1))
                        print("    work calls/wall/CPU/max", *(f"{k}={n}/{w:.2f}/{c:.2f}/{m:.2f}" for k, (n, w, c, m) in gap["other_work"].items()))
                if name.startswith("app-") or long_fling:
                    unit = "per_second" if name == "app-rest" else "per_100_frames"
                    print("  fps", fmt(run.get("fps")), unit, *(f"{key}={fmt(value)}" for key, value in run[unit].items()))
                    if run.get("cpu_totals_ms") and run.get("elapsed_ms") and run.get("cpu_total_ms") is not None:
                        print("  CPU", fmt(100 * run["cpu_total_ms"] / run["elapsed_ms"]), "% of one core, ms",
                              *(f"{key}={fmt(value)}" for key, value in run["cpu_totals_ms"].items()))
                    print("  CPU p50", *(f"{key}={fmt((run['cpu_ms'].get(key) or {}).get('p50'))}" for key in
                                         ("swift_frame", "page_step", "draw", "submit_work", "waiting", "record", "prepare_other", "other")))
                    print("  Swift mean ms, all frames / frames with Swift", *(fmt((ms.get(key) or {}).get("mean")) for key in
                                                                              ("swift_inclusive", "when_swift_ran")))
                    print("  frame codes", *(f"{code}={count}" for code, count in sorted(run["codes"].items(), key=lambda pair: int(pair[0])) if count))
                    if run.get("reasons"):
                        print("  turns/Swift/retries", *(f"{code}={n['turns']}/{n['swift']}/{n['retries']}" for code, n in run["reasons"].items()))
                failed |= bool(run["error"])

if failed:
    raise SystemExit("A scene failed. Exclude it from timing comparisons.")
