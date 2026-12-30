"""Time 1,500 swept box casts of the Rust world and check the one-way slope."""

from __future__ import annotations

import argparse
import subprocess
import sys
import time
from pathlib import Path
from struct import unpack, unpack_from
from tempfile import TemporaryDirectory

sys.dont_write_bytecode = True

from world_bench import build_rust
from world_script import Op, Scene, box

CASTS = 1500


def slope_world() -> Scene:
    world = Scene("swept-box-slope", gravity=(0, -9.8), workers=1)
    slope = world.body("slope", kind="static", position=(0, -1.5), angle=0.37)
    world.shape(slope, box(12, 0.4), friction=0.8, one_way=True, category=2, mask=1)
    wall = world.body("wall", kind="static", position=(7, 2))
    world.shape(wall, box(0.3, 5), friction=0.5, category=4, mask=1)
    return world


def scene() -> Scene:
    world = slope_world()
    for i in range(CASTS):
        x = -10.0 + (i % 75) * 0.23
        y = 7.0 + (i // 75) * 0.17
        world.box_cast(
            half_size=(0.45 + (i % 5) * 0.03, 0.3 + (i % 7) * 0.02),
            radius=0.04,
            position=(x, y),
            translation=(2.0 + (i % 11) * 0.08, -8.0 - (i % 13) * 0.04),
            category=1,
            mask=2 | 4,
            one_way=(i % 3 == 0),
            skips_separating=(i % 2 == 0),
        )
    return world


def run(program: Path, source: Path, output: Path) -> bytes:
    subprocess.run([program, source, output], check=True, timeout=300)
    return output.read_bytes()


def check_crossings(world: Scene, data: bytes) -> None:
    offset = 0
    casts = []
    for command in world.commands:
        end = offset + 4 + unpack_from("<I", data, offset)[0] * 4
        record, offset = data[offset + 4:end], end
        if command.op == Op.BOX_CAST:
            casts.append(record)
    if offset != len(data):
        raise ValueError("trailing output")
    hit, miss = casts
    if len(hit) != 32 or unpack_from("<I", hit)[0] != 1:
        raise ValueError("expected a hit moving toward positive y")
    _, fraction, nx, ny, body, vx, vy, one_way = unpack("<I3fi2fI", hit)
    if (body, one_way) != (0, 1):
        raise ValueError(f"expected slope body 0 with oneWay=1, got body {body} with oneWay={one_way}")
    if not (0 < fraction < 1 and 0 < nx < 1 and -1 < ny <= -0.5 and vx == vy == 0):
        raise ValueError(f"unexpected slope hit, fraction {fraction}, normal {(nx, ny)}, velocity {(vx, vy)}")
    if miss != bytes(4):
        raise ValueError("expected to pass through the slope moving toward negative y")


def check_slope(out: Path, rust: Path) -> None:
    world = slope_world()
    for y, dy in ((-5, 7), (2, -7)):
        world.box_cast((0.45, 0.3), (0, y), (0, dy), radius=0.04, category=1, mask=2 | 4, one_way=True)
    with TemporaryDirectory(dir=out) as folder:
        source = Path(folder) / "one-way.bin"
        world.write(source)
        data = run(rust, source, source.with_suffix(".rust.bin"))
        try:
            check_crossings(world, data)
        except ValueError as error:
            raise SystemExit(f"one-way slope: {error}") from error


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--rust", type=Path)
    parser.add_argument("--repeats", type=int, default=5)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    source = out / "swept-box-slope.bin"
    scene().write(source)
    rust = args.rust.resolve() if args.rust else build_rust(out, "world")
    benchmark(out, source, rust, args.repeats)
    check_slope(out, rust)


def benchmark(out: Path, source: Path, rust: Path, repeats: int) -> None:
    rust_runs = []
    rust_bytes = None
    for _ in range(repeats):
        target = out / "swept-box-slope.rust.bin"
        started = time.perf_counter_ns()
        current = run(rust, source, target)
        rust_runs.append(time.perf_counter_ns() - started)
        if rust_bytes is None:
            rust_bytes = current
        elif current != rust_bytes:
            raise SystemExit("Rust output changed between runs")
    print(f"casts {CASTS} rust median_ms {sorted(rust_runs)[len(rust_runs) // 2] / 1e6:.3f}")


if __name__ == "__main__":
    main()
