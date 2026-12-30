use loom_game::{GridPathfinder, line_is_clear};
use std::fmt::Write;

mod recorded;

struct Random(u64);

impl Random {
    fn below(&mut self, limit: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as i64
    }

    fn cells(&mut self, count: i64, walls: i64, kinds: i64) -> Vec<u8> {
        (0..count).map(|_| if self.below(100) < walls { 255 } else { self.below(kinds) as u8 }).collect()
    }
}

fn answers(count: i64) -> String {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let (mut finder, mut path, mut said) = (GridPathfinder::default(), Vec::new(), String::new());
    for case in 0..count {
        let limit = if case % 500 == 0 { 300 } else { 24 };
        let (width, height) = (random.below(limit) + 1, random.below(limit) + 1);
        let (walls, kinds) = (random.below(60), [1, 4, 255][random.below(3) as usize]);
        let mut cells = random.cells(width * height, walls, kinds);
        if random.below(50) == 0 {
            cells.pop();
        }
        let mut point = || [(random.below(width + 2) - 1) as i32, (random.below(height + 2) - 1) as i32];
        let (from, to) = (point(), point());
        let (diagonal, smooth) = (random.below(4) != 0, random.below(2) == 0);
        let limit = if random.below(5) == 0 { random.below(60) - 3 } else { 1 << 20 };
        let found = finder.find_path(width, height, &cells, from, to, diagonal, smooth, limit, &mut path);
        let clear = line_is_clear(width, height, &cells, from, to);
        write!(said, "{case} {width} {height} {found} {clear} {}", finder.last_expanded()).unwrap();
        path.iter().for_each(|[x, y]| write!(said, " {x},{y}").unwrap());
        said.push('\n');
    }
    said
}

#[test]
fn paths_on_cells_answer_as_swift_did() {
    let swift = recorded::read(include_bytes!("recorded/grid.zlib"), "79d6e31c53c6c19395f18864341fc646c05f76b2 5000\n");
    let said = answers(5000);
    for (number, (swift, rust)) in swift.lines().zip(said.lines()).enumerate() {
        assert_eq!(rust, swift, "line {}", number + 1);
    }
    assert_eq!(said.lines().count(), swift.lines().count());
}
