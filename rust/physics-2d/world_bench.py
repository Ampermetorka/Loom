import argparse
import ctypes
import os
import shutil
import signal
import subprocess
import sys
from functools import cache
from pathlib import Path
from statistics import median
from struct import unpack

sys.dont_write_bytecode = True

from bench_scenes import scenes
from build_reference import build_bench, build_rust


def peak_memory(process):
    if os.name == "nt":
        counters = (ctypes.c_size_t * 10)()
        counters[0] = ctypes.sizeof(counters)
        ctypes.WinDLL("psapi").GetProcessMemoryInfo(ctypes.c_void_p(int(process._handle)), counters, counters[0])
        return counters[1]
    return 0


@cache
def linux_timer():
    if sys.platform == "linux":
        timer = shutil.which("time")
        if timer and b"GNU Time" in subprocess.run([timer, "--version"], capture_output=True, timeout=5).stdout:
            return timer


def run(program, source, target):
    command = [program, source, target]
    timer = linux_timer()
    if timer:
        report = target.with_suffix(".rss")
        command = [timer, "-f", "%M", "-o", report, *command]
    with subprocess.Popen(command, start_new_session=bool(timer)) as process:
        try:
            if process.wait(timeout=300):
                raise SystemExit(f"{program} failed on {source}")
        except (subprocess.TimeoutExpired, KeyboardInterrupt):
            if timer:
                os.killpg(process.pid, signal.SIGKILL)
            else:
                process.kill()
            raise
        memory = int(report.read_text()) * 1024 if timer else peak_memory(process)
    data = target.read_bytes()
    words = unpack(f"<{len(data) // 4}I", data)
    steps = words[0]
    return words[1:steps + 1], words[steps + 1], memory, words[steps + 2:]


def measure(programs, source, repeats):
    runs = {name: [] for name in programs}
    for _ in range(repeats):
        for name, program in programs.items():
            runs[name].append(run(program, source, source.with_suffix(f".{name}.bin")))
    states = {result[3] for results in runs.values() for result in results}
    if len(states) != 1:
        raise SystemExit(f"{source.stem}: the final positions differ")
    rows = {}
    for name, results in runs.items():
        steps = [min(times) / 1e6 for times in zip(*(result[0] for result in results))]
        rows[name] = median(steps), max(steps), sum(steps), results[0][1], min(result[2] for result in results)
    return rows


def main():
    parser = argparse.ArgumentParser(description="Time the same heavy 2D scenes in Swift and Rust.")
    parser.add_argument("out", type=Path)
    parser.add_argument("--workers", type=int, default=1)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--scene", action="append")
    parser.add_argument("--rust", type=Path, help="use a finished Rust program")
    args = parser.parse_args()
    out = args.out.resolve()
    programs = {"swift": build_bench(out), "rust": args.rust.resolve() if args.rust else build_rust(out, "bench")}
    folder = out / "bench-scripts"
    folder.mkdir(parents=True, exist_ok=True)
    print(f"{args.workers} workers, best of {args.repeats} runs, milliseconds per step")
    print(f"{'scene':<16}{'language':<9}{'typical':>9}{'worst':>9}{'total':>9}{'world KB':>10}{'process KB':>12}")
    for scene, name, steps in scenes(args.workers):
        if args.scene and name not in args.scene:
            continue
        scene.steps(steps)
        source = folder / f"{name}-{args.workers}.bin"
        scene.write(source)
        rows = measure(programs, source, args.repeats)
        for language, (typical, worst, total, world, process) in rows.items():
            peak = process // 1024 if process else "n/a"
            print(f"{name:<16}{language:<9}{typical:>9.3f}{worst:>9.3f}{total:>9.1f}{world:>10}{peak:>12}")
        print(f"{'':<16}{'ratio':<9}" + "".join(f"{a / b:>9.2f}" for a, b in zip(rows["swift"][:3], rows["rust"][:3])),
              flush=True)


if __name__ == "__main__":
    main()
