use loom_game::{BLOCKED, Cell, GridPathfinder, MAX_CELLS, line_is_clear};

struct Map {
    width: i64,
    height: i64,
    cells: Vec<u8>,
}

fn map(rows: &[&str]) -> Map {
    let value = |byte: u8| match byte {
        b'#' => BLOCKED,
        b'$' => 254,
        _ => 0,
    };
    Map {
        width: rows[0].len() as i64,
        height: rows.len() as i64,
        cells: rows.iter().flat_map(|row| row.bytes().map(value)).collect(),
    }
}

impl Map {
    fn open(width: i64, height: i64) -> Self {
        Self { width, height, cells: vec![0; (width * height) as usize] }
    }

    fn at(&self, [x, y]: Cell) -> u8 {
        self.cells[(i64::from(y) * self.width + i64::from(x)) as usize]
    }

    fn find(&self, from: Cell, to: Cell, diagonal: bool, smooth: bool) -> Option<Vec<Cell>> {
        let mut path = vec![[7, 7]];
        let found = GridPathfinder::default().find_path(
            self.width,
            self.height,
            &self.cells,
            from,
            to,
            diagonal,
            smooth,
            1 << 20,
            &mut path,
        );
        assert_eq!(found, !path.is_empty());
        found.then_some(path)
    }

    fn is_clear(&self, from: Cell, to: Cell) -> bool {
        line_is_clear(self.width, self.height, &self.cells, from, to)
    }

    fn cost(&self, path: &[Cell]) -> f64 {
        path.windows(2)
            .map(|pair| {
                let [a, b] = [pair[0], pair[1]];
                let (dx, dy) = (a[0].abs_diff(b[0]), a[1].abs_diff(b[1]));
                assert!(dx <= 1 && dy <= 1 && dx + dy > 0 && self.at(b) != BLOCKED);
                if dx + dy == 2 {
                    assert!(self.at([a[0], b[1]]) != BLOCKED && self.at([b[0], a[1]]) != BLOCKED);
                }
                f64::from(dx + dy).sqrt() * (1.0 + f64::from(self.at(b)) / 16.0)
            })
            .sum()
    }
}

#[test]
fn straight_lines() {
    let line = Map::open(10, 1);
    assert_eq!(line.find([0, 0], [9, 0], true, false), Some((0..10).map(|x| [x, 0]).collect()));
    assert_eq!(line.find([0, 0], [9, 0], true, true), Some(vec![[0, 0], [9, 0]]));
    assert_eq!(line.find([3, 0], [3, 0], true, false), Some(vec![[3, 0]]));
}

#[test]
fn exact_lengths_around_a_wall() {
    let map = map(&["..#..", "..#..", "..#..", "..#..", "....."]);
    let straight = map.find([0, 0], [4, 0], false, false).unwrap();
    assert_eq!((straight.len(), straight[0], straight[12]), (13, [0, 0], [4, 0]));
    assert!((map.cost(&straight) - 12.0).abs() < 1e-6);
    assert!(straight.windows(2).all(|pair| pair[0][0] == pair[1][0] || pair[0][1] == pair[1][1]));
    let diagonal = map.find([0, 0], [4, 0], true, false).unwrap();
    assert!((map.cost(&diagonal) - (8.0 + 2.0 * 2f64.sqrt())).abs() < 1e-5);
}

#[test]
fn corners_are_not_cut() {
    assert_eq!(map(&[".#", "#."]).find([0, 0], [1, 1], true, false), None);
    let ring = map(&["...", ".#.", "..."]);
    assert!((ring.cost(&ring.find([0, 0], [2, 2], true, false).unwrap()) - 4.0).abs() < 1e-6);
    assert_eq!(ring.find([0, 0], [2, 2], true, true).unwrap().len(), 3);
    let corner = map(&[".#", ".."]);
    assert!(!corner.is_clear([0, 0], [1, 1]) && !corner.is_clear([0, 1], [1, 0]));
    assert!(Map::open(2, 2).is_clear([0, 0], [1, 1]));
}

#[test]
fn closed_places_and_wrong_sizes_have_no_path() {
    assert_eq!(map(&["..#..", "..#..", "..#.."]).find([0, 0], [4, 2], true, false), None);
    let map = map(&[".#.", "..."]);
    for (from, to) in [([1, 0], [2, 1]), ([0, 0], [1, 0]), ([-1, 0], [2, 1]), ([0, 0], [3, 1]), ([0, 0], [2, 2])] {
        assert_eq!(map.find(from, to, true, false), None);
    }
    for end in [i32::MIN, -1, 3, i32::MAX] {
        assert_eq!(map.find([0, 0], [end, end], true, true), None);
        assert!(!map.is_clear([0, 0], [end, end]));
    }
    let huge = [(i64::MIN, 1), (i64::MAX, i64::MAX), (1 << 32, 1 << 32), (1 << 21, 1)];
    for (width, height) in [(4, 2), (0, 2), (3, 0), (-3, -2)].into_iter().chain(huge) {
        let map = Map { width, height, cells: map.cells.clone() };
        assert_eq!(map.find([0, 0], [0, 0], true, false), None);
        assert!(!map.is_clear([0, 0], [0, 0]));
    }
}

#[test]
fn expensive_cells_are_avoided() {
    let mut map = map(&[".......", ".$$$$$.", "......."]);
    for diagonal in [false, true] {
        let path = map.find([0, 1], [6, 1], diagonal, false).unwrap();
        assert!(path.iter().all(|cell| map.at(*cell) == 0));
    }
    map.cells.iter_mut().for_each(|cell| *cell = (*cell).min(2));
    assert_eq!(map.find([0, 1], [6, 1], false, false).unwrap().len(), 7);
}

#[test]
fn smoothed_paths_stay_clear() {
    let mut map = Map::open(30, 30);
    (0..24).for_each(|y| map.cells[y * 30 + 10] = BLOCKED);
    (6..30).for_each(|y| map.cells[y * 30 + 20] = BLOCKED);
    for diagonal in [false, true] {
        let raw = map.find([0, 0], [29, 29], diagonal, false).unwrap();
        let smooth = map.find([0, 0], [29, 29], diagonal, true).unwrap();
        assert!(smooth.len() < raw.len() && smooth.len() <= 6);
        assert_eq!((smooth[0], smooth[smooth.len() - 1]), ([0, 0], [29, 29]));
        assert!(smooth.windows(2).all(|pair| map.is_clear(pair[0], pair[1])));
        for pair in smooth.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let (sx, sy) = (f64::from(a[0]) + 0.5, f64::from(a[1]) + 0.5);
            let (ex, ey) = (f64::from(b[0]) + 0.5, f64::from(b[1]) + 0.5);
            for sample in 0..=2000 {
                let t = f64::from(sample) / 2000.0;
                let x = (sx + (ex - sx) * t).floor() as usize;
                let y = (sy + (ey - sy) * t).floor() as usize;
                assert_ne!(map.cells[y * 30 + x], BLOCKED);
            }
        }
    }
}

#[test]
fn sight_along_rows_and_columns_includes_both_ends() {
    let row = map(&["#####", ".$.#.", "#####"]);
    let column = map(&["##...#", "##$###", "##.###", "######"]);
    for (map, from, to, expected) in [
        (&row, [0, 1], [2, 1], true),
        (&row, [2, 1], [0, 1], true),
        (&row, [2, 1], [4, 1], false),
        (&row, [4, 1], [3, 1], false),
        (&row, [3, 1], [3, 1], false),
        (&row, [4, 1], [4, 1], true),
        (&column, [2, 0], [2, 2], true),
        (&column, [2, 2], [2, 0], true),
        (&column, [2, 0], [2, 3], false),
        (&column, [2, 3], [2, 0], false),
        (&column, [2, 1], [2, 1], true),
        (&column, [2, 3], [2, 3], false),
        (&column, [2, -1], [2, 2], false),
        (&column, [2, 2], [2, 4], false),
        (&column, [6, 0], [6, 2], false),
    ] {
        assert_eq!(map.is_clear(from, to), expected, "{from:?} {to:?}");
    }
}

#[test]
fn the_limit_of_work_ends_a_search_and_the_finder_can_be_used_again() {
    let cells = vec![0; 100 * 100];
    let (mut finder, mut path) = (GridPathfinder::default(), Vec::new());
    assert!(!finder.find_path(100, 100, &cells, [0, 0], [99, 99], true, false, 10, &mut path));
    assert!(path.is_empty() && finder.last_expanded() <= 11);
    assert!(finder.find_path(100, 100, &cells, [0, 0], [99, 99], true, false, 1 << 20, &mut path));
    assert_eq!(path.len(), 100);
    assert!(finder.last_expanded() > 0);
}

#[test]
fn the_longest_and_most_expensive_way_is_found() {
    let side = 1023;
    let mut map = Map { width: side, height: side, cells: vec![254; (side * side) as usize] };
    for y in (1..side).step_by(2) {
        let gap = if y % 4 == 1 { side - 1 } else { 0 };
        (0..side).filter(|x| *x != gap).for_each(|x| map.cells[(y * side + x) as usize] = BLOCKED);
    }
    let end = [if side / 2 % 2 == 0 { side as i32 - 1 } else { 0 }, side as i32 - 1];
    assert_eq!(map.find([0, 0], end, true, false).unwrap().len() as i64, side * (side / 2 + 1) + side / 2);
}

#[test]
fn shortcuts_do_not_cross_expensive_cells() {
    let dear = |cells: &[u8], width, height| Map { width, height, cells: cells.to_vec() };
    let around = dear(&[0, 240, 0, 0, 0, 0], 3, 2);
    assert_eq!(around.find([0, 0], [2, 0], false, true).unwrap(), [[0, 0], [0, 1], [2, 1], [2, 0]]);
    assert!(around.is_clear([0, 0], [2, 0]));
    assert_eq!(dear(&[0, 240, 0], 3, 1).find([0, 0], [2, 0], true, true).unwrap(), [[0, 0], [2, 0]]);
    assert_eq!(Map::open(3, 2).find([0, 0], [2, 1], false, true).unwrap(), [[0, 0], [2, 1]]);
    for (cost, diagonal) in [(10, false), (10, true), (254, false), (254, true)] {
        let even = dear(&[cost; 400], 20, 20);
        assert_eq!(even.find([0, 0], [19, 7], diagonal, true).unwrap(), [[0, 0], [19, 7]]);
    }
}

fn maze(size: usize, seed: u64) -> Vec<u8> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        state >> 33
    };
    let mut cells: Vec<u8> = (0..size * size)
        .map(|_| match next() % 100 {
            0..28 => BLOCKED,
            28..35 => (next() % 200) as u8,
            _ => 0,
        })
        .collect();
    cells[0] = 0;
    cells[size * size - 1] = 0;
    cells
}

#[test]
fn straight_runs_and_turns_match_stepwise_smoothing() {
    let side = 64usize;
    let mut cells = vec![0u8; side * side];
    for y in 0..48 {
        cells[y * side + 32] = BLOCKED;
    }
    for y in 22..64 {
        cells[y * side + 50] = BLOCKED;
    }
    let mut finder = GridPathfinder::default();
    let targets = [[0, 63], [31, 31], [63, 63], [63, 0]];
    for target in targets {
        for diagonal in [false, true] {
            let mut raw = Vec::new();
            assert!(finder.find_path(side as i64, side as i64, &cells, [0, 0], target, diagonal, false, MAX_CELLS as i64, &mut raw));
            let expanded = finder.last_expanded();
            let mut expected = vec![[0, 0]];
            for i in 2..raw.len() {
                if !line_is_clear(side as i64, side as i64, &cells, *expected.last().unwrap(), raw[i]) {
                    expected.push(raw[i - 1]);
                }
            }
            expected.push(target);
            assert!(finder.find_path(side as i64, side as i64, &cells, [0, 0], target, diagonal, true, MAX_CELLS as i64, &mut raw));
            assert_eq!(raw, expected);
            assert_eq!(finder.last_expanded(), expanded);
        }
    }
}

#[test]
fn repeated_and_fresh_searches_give_the_same_path() {
    let cells = maze(64, 7);
    let (mut first, mut second) = (GridPathfinder::default(), GridPathfinder::default());
    let (mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
    let found_a = first.find_path(64, 64, &cells, [0, 0], [63, 63], true, false, MAX_CELLS as i64, &mut a);
    let found_b = first.find_path(64, 64, &cells, [0, 0], [63, 63], true, false, MAX_CELLS as i64, &mut b);
    let found_c = second.find_path(64, 64, &cells, [0, 0], [63, 63], true, false, MAX_CELLS as i64, &mut c);
    assert_eq!(found_a, found_b);
    assert_eq!(found_a, found_c);
    assert_eq!(a, b);
    assert_eq!(a, c);
}

#[test]
fn a_random_256_maze_finds_a_path() {
    let size = 256usize;
    let mut seed = 3u64;
    let mut cells = maze(size, seed);
    let mut finder = GridPathfinder::default();
    let mut path = Vec::new();
    while !finder.find_path(size as i64, size as i64, &cells, [0, 0], [255, 255], true, false, MAX_CELLS as i64, &mut path) {
        seed += 1;
        cells = maze(size, seed);
    }
    assert!(finder.find_path(size as i64, size as i64, &cells, [0, 0], [255, 255], true, false, MAX_CELLS as i64, &mut path));
    assert!(!path.is_empty());
    assert!(finder.last_expanded() > 0);
    let map = Map { width: size as i64, height: size as i64, cells };
    assert!(map.cost(&path) > 0.0);
}

#[test]
fn long_and_short_paths_of_one_finder_are_whole() {
    let (mut finder, mut path) = (GridPathfinder::default(), Vec::new());
    for length in [2, 32, 33, 500, 1, 34, 501, 3] {
        let row = vec![0; length as usize];
        assert!(finder.find_path(length, 1, &row, [0, 0], [length as i32 - 1, 0], true, false, 1 << 20, &mut path));
        assert_eq!(path, (0..length as i32).map(|x| [x, 0]).collect::<Vec<_>>());
    }
}
