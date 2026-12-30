import argparse
import ctypes
import os
import subprocess
import sys
from pathlib import Path
from statistics import median
from struct import unpack

sys.dont_write_bytecode = True

from bench_scenes import scenes


def build_rust(out, example):
    target = out / "target"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    manifest = Path(__file__).resolve().parent / "Cargo.toml"
    subprocess.run(["cargo", "build", "--release", "--offline", "-j", "6", "--manifest-path", manifest,
                    "--example", example], env=env, check=True, timeout=600)
    return target / "release" / "examples" / (example + (".exe" if os.name == "nt" else ""))


def peak_memory(process):
    if os.name == "nt":
        counters = (ctypes.c_size_t * 10)()
        counters[0] = ctypes.sizeof(counters)
        ctypes.WinDLL("psapi").GetProcessMemoryInfo(ctypes.c_void_p(int(process._handle)), counters, counters[0])
        return counters[1]
    return 0


def run(program, source, target):
    process = subprocess.Popen([program, source, target])
    if process.wait(timeout=300):
        raise SystemExit(f"{program} failed on {source}")
    memory = peak_memory(process)
    data = target.read_bytes()
    words = unpack(f"<{len(data) // 4}I", data)
    steps = words[0]
    return words[1:steps + 1], words[steps + 1], memory, words[steps + 2:]


def measure(program, source, repeats):
    results = [run(program, source, source.with_suffix(".rust.bin")) for _ in range(repeats)]
    if len({result[3] for result in results}) != 1:
        raise SystemExit(f"{source.stem}: the final positions differ")
    steps = [min(times) / 1e6 for times in zip(*(result[0] for result in results))]
    return median(steps), max(steps), sum(steps), results[0][1], min(result[2] for result in results)


def main():
    parser = argparse.ArgumentParser(description="Time heavy 2D scenes in Rust.")
    parser.add_argument("out", type=Path)
    parser.add_argument("--workers", type=int, default=1)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--scene", action="append")
    parser.add_argument("--rust", type=Path, help="use a finished Rust program")
    args = parser.parse_args()
    out = args.out.resolve()
    program = args.rust.resolve() if args.rust else build_rust(out, "bench")
    folder = out / "bench-scripts"
    folder.mkdir(parents=True, exist_ok=True)
    print(f"{args.workers} workers, best of {args.repeats} runs, milliseconds per step")
    print(f"{'scene':<16}{'typical':>9}{'worst':>9}{'total':>9}{'world KB':>10}{'process KB':>12}")
    for scene, name, steps in scenes(args.workers):
        if args.scene and name not in args.scene:
            continue
        scene.steps(steps)
        source = folder / f"{name}-{args.workers}.bin"
        scene.write(source)
        typical, worst, total, world, process = measure(program, source, args.repeats)
        print(f"{name:<16}{typical:>9.3f}{worst:>9.3f}{total:>9.1f}{world:>10}{process // 1024:>12}", flush=True)


if __name__ == "__main__":
    main()
