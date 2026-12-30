#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use loom_game::{NavGrid, NavShape, Point};
use std::fmt::Write;

mod recorded;

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.below(1_000_000) as f32 / 1_000_000.0)
    }

    fn pick(&mut self, values: &[f32]) -> f32 {
        values[self.below(values.len())]
    }
}

struct Area {
    origin: Point,
    size: Point,
    cell: f32,
}

impl Area {
    fn grid(&self, limit: usize) -> Option<NavGrid> {
        NavGrid::new(self.origin, self.size, self.cell, limit, None)
    }

    fn point(&self, random: &mut Random, margin: f32) -> Point {
        [0, 1].map(|axis| random.between(self.origin[axis] - margin, self.origin[axis] + self.size[axis] + margin))
    }

    fn shape(&self, random: &mut Random, size: f32) -> Option<NavShape> {
        let [x, z] = self.point(random, self.cell * 2.0);
        if random.below(2) == 0 {
            return NavShape::circle(x, z, random.between(0.05, size) * self.cell);
        }
        let width = random.between(0.05, size * 3.0) * self.cell;
        let depth = random.between(0.05, size) * self.cell;
        let any = random.between(-400.0, 400.0);
        let degrees = random.pick(&[0.0, 0.0, 90.0, 180.0, 270.0, 45.0, -30.0, any]);
        NavShape::rectangle(x, z, width, depth, degrees)
    }
}

fn text(points: &[Point]) -> String {
    points.iter().fold(String::new(), |mut text, [x, z]| {
        write!(text, " {},{}", x.to_bits(), z.to_bits()).unwrap();
        text
    })
}

fn ask(random: &mut Random, area: &Area, grid: &mut NavGrid, radii: &[f32], broken: &[f32]) -> String {
    let radius = random.pick(radii);
    let mut a = area.point(random, area.cell);
    let margin = if random.below(4) == 0 { area.cell } else { 0.0 };
    let mut b = area.point(random, margin);
    if random.below(200) == 0 {
        a[0] = random.pick(broken);
    }
    if random.below(200) == 0 {
        b[1] = random.pick(broken);
    }
    if random.below(40) == 0 {
        b = a;
    }
    match random.below(6) {
        0 => format!("clearance {}", grid.clearance_at(a).to_bits()),
        1 => format!("free{}", grid.nearest_free(a, radius).map_or(" none".into(), |free| text(&[free]))),
        2 | 3 => format!("reachable {}", grid.reachable(a, b, radius)),
        _ => {
            let expanded = if random.below(5) == 0 { random.below(40) as i64 - 2 } else { 20_000 };
            let smoothing = if random.below(5) == 0 { random.below(30) as i64 - 2 } else { 50_000 };
            let path = grid.path(a, b, radius, expanded, smoothing);
            let path = path.map_or("none".into(), |path| format!("{}{}", path.reached, text(&path.points)));
            format!("path {path} {}", grid.last_expanded())
        }
    }
}

fn answers(count: usize, seed: u64, said: &mut String) {
    let mut random = Random(seed);
    let broken = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e6, -1e6, 1e7, 0.0, -1.0];
    for index in 0..count {
        let side = match index % 1000 {
            7 => 600.0,
            place if place % 100 == 0 => 280.0,
            _ => 34.0,
        };
        let cell = random.pick(&[0.1, 0.25, 0.3, 0.5, 0.7, 1.0, 1.0, 3.0]);
        let origin = [0, 1].map(|_| random.pick(&[0.0, -8.0, 13.37, 50_000.0]));
        let size = [0, 1].map(|_| random.between(if side == 600.0 { 400.0 } else { 0.1 }, side) * cell);
        let area = Area { origin, size, cell: if random.below(100) == 0 { random.pick(&broken) } else { cell } };
        let limit = if random.below(50) == 0 { 100 } else { 1 << 20 };
        let Some(mut grid) = area.grid(limit) else {
            writeln!(said, "{index} refused").unwrap();
            continue;
        };
        let (columns, rows, budget) = (grid.columns(), grid.rows(), grid.shape_cell_budget());
        writeln!(said, "{index} {columns} {rows} {} {budget}", grid.max_radius().to_bits()).unwrap();
        let (mut blocked, mut open) = (Vec::<NavShape>::new(), Vec::new());
        let size = if random.below(6) == 0 { 20.0 } else { 3.0 };
        let most = if random.below(4) == 0 { 60 } else { 14 };
        for _ in 0..5 {
            match random.below(5) {
                0 => (blocked, open) = (Vec::new(), Vec::new()),
                1 if !blocked.is_empty() => drop(blocked.remove(random.below(blocked.len()))),
                2 if !blocked.is_empty() => blocked.push(blocked[random.below(blocked.len())]),
                _ => {}
            }
            for _ in 0..random.below(most) {
                let size = if random.below(100) == 0 { size * 5000.0 } else { size };
                let Some(shape) = area.shape(&mut random, size) else {
                    writeln!(said, "no shape").unwrap();
                    continue;
                };
                match random.below(8) {
                    0 => open.push(shape),
                    1 if !blocked.is_empty() => {
                        let slot = random.below(blocked.len());
                        blocked[slot] = shape;
                    }
                    _ => blocked.push(shape),
                }
            }
            let updated = grid.update(&blocked, &open);
            let hash = grid.clearance().iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, value| {
                (hash ^ u64::from(value.to_bits())).wrapping_mul(0x100_0000_01B3)
            });
            let (last, version, ignored) = (grid.last_updated_cells(), grid.version(), grid.ignored_shapes());
            let counts = format!("{} {} {}", grid.blocked().len(), grid.open().len(), grid.work());
            writeln!(said, "update {updated} {last} {version} {ignored} {counts} {hash}").unwrap();
            let radii = [
                0.0,
                random.between(0.0, 0.6) * cell,
                random.between(0.0, 6.0) * cell,
                if random.below(10) == 0 { random.pick(&broken) } else { 0.3 * cell },
            ];
            for _ in 0..12 {
                let answer = ask(&mut random, &area, &mut grid, &radii, &broken);
                writeln!(said, "{answer} {}", grid.work()).unwrap();
            }
        }
    }
}

#[test]
fn navigation_grids_answer_as_swift_did() {
    let source = "79d6e31c53c6c19395f18864341fc646c05f76b2 200 1, 3 18, 3 472, 3 630\n";
    let swift = recorded::read(include_bytes!("recorded/nav.zlib"), source);
    let mut said = String::new();
    for (count, seed) in [(200, 1), (3, 18), (3, 472), (3, 630)] {
        answers(count, seed, &mut said);
    }
    for (number, (swift, rust)) in swift.lines().zip(said.lines()).enumerate() {
        assert_eq!(rust, swift, "line {}", number + 1);
    }
    assert_eq!(said.lines().count(), swift.lines().count());
}
