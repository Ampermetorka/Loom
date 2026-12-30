use loom_game::{NavGrid, NavPath, NavShape, Point};

struct Random(u64);

impl Random {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % 1_000_000) as f32 / 1_000_000.0
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    fn point(&mut self, limit: f32) -> Point {
        [self.range(-limit, limit), self.range(-limit, limit)]
    }

    fn quarter(&mut self) -> f32 {
        [0.0, 90.0, 180.0, 270.0][(self.unit() * 4.0) as usize % 4]
    }
}

fn turned(x: f32, z: f32, width: f32, depth: f32, degrees: f32) -> NavShape {
    NavShape::rectangle(x, z, width, depth, degrees).unwrap()
}

fn rectangle(x: f32, z: f32, width: f32, depth: f32) -> NavShape {
    turned(x, z, width, depth, 0.0)
}

fn circle(x: f32, z: f32, radius: f32) -> NavShape {
    NavShape::circle(x, z, radius).unwrap()
}

fn empty(origin: Point, size: Point, cell: f32) -> NavGrid {
    NavGrid::new(origin, size, cell, 1 << 20, None).unwrap()
}

fn square(size: f32, blocked: &[NavShape], open: &[NavShape]) -> NavGrid {
    let mut grid = empty([-size / 2.0; 2], [size; 2], 0.5);
    grid.update(blocked, open);
    grid
}

fn find(grid: &mut NavGrid, from: Point, to: Point, radius: f32) -> Option<NavPath> {
    grid.path(from, to, radius, 20_000, 50_000)
}

fn true_clearance(point: Point, blocked: &[NavShape], open: &[NavShape]) -> f32 {
    let near = blocked.iter().map(|shape| shape.distance(point)).fold(f32::INFINITY, f32::min);
    open.iter().map(|shape| -shape.distance(point)).fold(near, f32::max)
}

fn between(a: Point, b: Point, part: f32) -> Point {
    [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
}

fn distance(a: Point, b: Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn assert_clear(points: &[Point], radius: f32, blocked: &[NavShape], open: &[NavShape]) {
    for pair in points.windows(2) {
        for step in 0..=64 {
            let point = between(pair[0], pair[1], step as f32 / 64.0);
            assert!(true_clearance(point, blocked, open) >= radius - 0.04, "{pair:?} at {point:?}");
        }
    }
}

fn crossing(points: &[Point]) -> f32 {
    let pair = points.windows(2).find(|pair| (pair[0][1] < 0.0) != (pair[1][1] < 0.0)).unwrap();
    between(pair[0], pair[1], -pair[0][1] / (pair[1][1] - pair[0][1]))[0]
}

fn random_shape(random: &mut Random, limit: f32, circles: f32, radius: Point, side: Point) -> NavShape {
    let [x, z] = random.point(limit);
    if random.unit() < circles {
        return circle(x, z, random.range(radius[0], radius[1]));
    }
    let (width, depth) = (random.range(side[0], side[1]), random.range(side[0], side[1]));
    turned(x, z, width, depth, random.quarter())
}

#[test]
fn an_open_grid_gives_a_straight_line() {
    let path = find(&mut square(20.0, &[], &[]), [-8.0, -7.0], [7.0, 6.0], 0.3).unwrap();
    assert_eq!(path, NavPath { points: vec![[-8.0, -7.0], [7.0, 6.0]], reached: true });
}

#[test]
fn a_path_goes_through_the_gap_of_a_wall() {
    let wall = [rectangle(-5.5, 0.0, 9.0, 0.4), rectangle(5.5, 0.0, 9.0, 0.4)];
    let path = find(&mut square(20.0, &wall, &[]), [-6.0, -6.0], [6.0, 6.0], 0.4).unwrap();
    assert!(path.reached && path.points.len() <= 5);
    assert_eq!((path.points[0], path.points[path.points.len() - 1]), ([-6.0, -6.0], [6.0, 6.0]));
    assert_clear(&path.points, 0.4, &wall, &[]);
    assert!(crossing(&path.points).abs() < 0.6);
    assert!(path.points.windows(2).map(|pair| distance(pair[0], pair[1])).sum::<f32>() < 18.5);
}

#[test]
fn the_radius_decides_whether_a_gap_is_passable() {
    let wall = [rectangle(-5.125, 0.0, 9.75, 0.4), rectangle(5.375, 0.0, 9.25, 0.4)];
    let mut grid = square(20.0, &wall, &[]);
    let (from, to) = ([0.0, -6.0], [0.0, 6.0]);
    let thin = find(&mut grid, from, to, 0.3).unwrap();
    assert!(thin.reached);
    assert_clear(&thin.points, 0.3, &wall, &[]);
    let wide = find(&mut grid, from, to, 0.6).unwrap();
    let end = wide.points[wide.points.len() - 1][1];
    assert!(!wide.reached && end < 0.0 && end > -1.5);
    assert!(grid.reachable(from, to, 0.3));
    assert!(!grid.reachable(from, to, 0.6));
}

#[test]
fn small_agents_do_not_tunnel_through_thin_obstacles() {
    let fence = [rectangle(0.0, 0.0, 20.0, 0.05), rectangle(0.0, 0.0, 0.05, 20.0)];
    let mut grid = square(20.0, &fence, &[]);
    for radius in [0.0, 0.05, 0.1] {
        let path = find(&mut grid, [-3.0, -3.0], [3.0, 3.0], radius).unwrap();
        assert!(!path.reached && !grid.reachable([-3.0, -3.0], [3.0, 3.0], radius));
        for pair in path.points.windows(2) {
            for step in 0..=64 {
                let point = between(pair[0], pair[1], step as f32 / 64.0);
                assert!(true_clearance(point, &fence, &[]) >= radius - 0.035);
            }
        }
    }
    let post = [circle(0.25, 0.25, 0.02)];
    let path = find(&mut square(20.0, &post, &[]), [-2.0, -2.0], [2.5, 2.5], 0.3).unwrap();
    assert_clear(&path.points, 0.3, &post, &[]);
}

#[test]
fn an_unreachable_target_ends_at_the_nearest_reachable_point() {
    let pen = [
        rectangle(4.0, 2.0, 4.4, 0.4),
        rectangle(4.0, 6.0, 4.4, 0.4),
        rectangle(2.0, 4.0, 0.4, 4.4),
        rectangle(6.0, 4.0, 0.4, 4.4),
    ];
    let mut grid = square(20.0, &pen, &[]);
    let path = find(&mut grid, [-6.0, -6.0], [4.0, 4.0], 0.3).unwrap();
    let end = path.points[path.points.len() - 1];
    assert!(!path.reached && true_clearance(end, &pen, &[]) >= 0.299 && distance(end, [4.0, 4.0]) < 3.2);
    assert_clear(&path.points, 0.3, &pen, &[]);
    assert!(!grid.reachable([-6.0, -6.0], [4.0, 4.0], 0.3));
    assert!(grid.reachable([-6.0, -6.0], [8.0, 8.0], 0.3));
}

#[test]
fn the_nearest_free_place_is_found_across_clipped_rings() {
    for size in [[1.0, 257.0], [9.0, 127.0], [127.0, 9.0], [33.0, 33.0]] {
        let mut grid = empty([0.0; 2], size, 1.0);
        let center = [size[0] / 2.0, size[1] / 2.0];
        let wall = [rectangle(center[0], center[1], size[0] + 2.0, size[1] + 2.0)];
        grid.update(&wall, &[]);
        assert_eq!(grid.nearest_free(center, 0.25), None);
        let (first, last) = ([0.5, 0.5], [size[0] - 0.5, size[1] - 0.5]);
        grid.update(&wall, &[circle(0.5, 0.5, 0.75), circle(last[0], last[1], 0.75)]);
        assert_eq!(grid.nearest_free(center, 0.25), Some(first));
        assert_eq!(grid.nearest_free([center[0], center[1] + 1.0], 0.25), Some(last));
        assert_eq!(grid.nearest_free(first, 0.25), Some(first));
    }
}

#[test]
fn blocked_targets_and_blocked_starts() {
    let rock = [circle(3.0, 0.0, 1.5)];
    let mut grid = square(20.0, &rock, &[]);
    let to_rock = find(&mut grid, [-6.0, 0.0], [3.0, 0.0], 0.3).unwrap();
    let end = to_rock.points[to_rock.points.len() - 1];
    assert!(!to_rock.reached && true_clearance(end, &rock, &[]) >= 0.3 && distance(end, [3.0, 0.0]) < 2.0);
    let from_rock = find(&mut grid, [3.0, 0.2], [-6.0, 0.0], 0.3).unwrap();
    assert!(from_rock.reached);
    assert_eq!(from_rock.points[0], [3.0, 0.2]);
    assert_clear(&from_rock.points[1..], 0.3, &rock, &[]);
    assert!(!grid.reachable([-6.0, 0.0], [3.0, 0.0], 0.3));
    let free = grid.nearest_free([3.0, 0.5], 0.3).unwrap();
    assert!(true_clearance(free, &rock, &[]) >= 0.3);
    assert_eq!(grid.nearest_free([-5.0, -5.0], 0.3), Some([-5.0, -5.0]));
    let mut walled = square(20.0, &[rectangle(0.0, 0.0, 40.0, 40.0)], &[]);
    assert_eq!(find(&mut walled, [0.0, 0.0], [1.0, 1.0], 0.3), None);
    assert_eq!(walled.nearest_free([0.0, 0.0], 0.3), None);
}

#[test]
fn open_shapes_cut_through_blocked_ones() {
    let (pond, bridge) = ([rectangle(0.0, 0.0, 20.0, 4.0)], [rectangle(2.0, 0.0, 1.6, 6.0)]);
    let (from, to) = ([-6.0, -5.0], [-6.0, 5.0]);
    let mut grid = square(20.0, &pond, &bridge);
    let path = find(&mut grid, from, to, 0.3).unwrap();
    assert!(path.reached && (crossing(&path.points) - 2.0).abs() <= 0.5);
    assert_clear(&path.points, 0.3, &pond, &bridge);
    assert!(!find(&mut grid, from, to, 0.9).unwrap().reached);
    assert!(!find(&mut square(20.0, &pond, &[]), from, to, 0.3).unwrap().reached);
}

#[test]
fn turned_boxes_follow_the_rotation() {
    let quarter = turned(0.0, 0.0, 4.0, 1.0, 90.0);
    assert!((quarter.distance([0.0, 1.5]) + 0.5).abs() <= 1e-5);
    assert!((quarter.distance([1.5, 0.0]) - 1.0).abs() <= 1e-5);
    let thirty = turned(0.0, 0.0, 4.0, 1.0, 30.0);
    let (sine, cosine) = std::f64::consts::FRAC_PI_6.sin_cos();
    let (x, z) = (cosine as f32 * 1.9, -sine as f32 * 1.9);
    assert!(thirty.distance([x, z]) < 0.0 && thirty.distance([-x, z]) > 0.0);
    assert_eq!(turned(0.0, 0.0, 4.0, 1.0, 450.0), quarter);
    assert!(NavShape::rectangle(0.0, 0.0, -1.0, 1.0, 0.0).is_none());
    assert!(NavShape::circle(f32::NAN, 0.0, 1.0).is_none());
}

#[test]
fn layout_changes_rebuild_only_nearby_cells() {
    let mut random = Random(7);
    let shapes: Vec<_> = (0..60).map(|_| random_shape(&mut random, 28.0, 0.3, [0.2, 1.0], [0.5, 3.0])).collect();
    let (from, to) = ([-29.0, -29.0], [29.0, 29.0]);
    let mut grid = square(60.0, &shapes, &[]);
    assert_eq!(grid.last_updated_cells(), 120 * 120);
    let before = find(&mut grid, from, to, 0.3).unwrap();
    let mut moved = shapes.clone();
    moved[10] = rectangle(5.0, 5.0, 2.0, 2.0);
    moved.push(rectangle(0.0, 0.0, 30.0, 0.5));
    let rebuilt = grid.update(&moved, &[]);
    assert!(rebuilt > 0 && rebuilt < 120 * 120 / 3);
    assert_eq!(grid.update(&moved, &[]), 0);
    let mut fresh = square(60.0, &moved, &[]);
    assert_eq!(grid.clearance(), fresh.clearance());
    assert_eq!(grid.clearance_at([5.0, 5.0]), -1.0);
    let after = find(&mut grid, from, to, 0.3).unwrap();
    assert_eq!(Some(&after), find(&mut fresh, from, to, 0.3).as_ref());
    assert_ne!(after, before);
    assert_clear(&after.points, 0.3, &moved, &[]);
    grid.update(&shapes, &[]);
    assert_eq!(find(&mut grid, from, to, 0.3), Some(before));
}

#[test]
fn moved_and_repeated_shapes_match_fresh_grids() {
    let (a, b, c) = (rectangle(-5.0, 0.0, 2.0, 2.0), circle(0.0, 0.0, 1.0), turned(5.0, 0.0, 2.0, 2.0, 45.0));
    let mut grid = square(20.0, &[a, b, b, c], &[a]);
    for shapes in [vec![c, b, b, a], vec![c, a, b], vec![c, a, b, b, a], vec![c, a], vec![], vec![b]] {
        let cuts = &shapes[..shapes.len().min(1)];
        grid.update(&shapes, cuts);
        assert_eq!(grid.clearance(), square(20.0, &shapes, cuts).clearance());
        assert_eq!((grid.blocked(), grid.open()), (&shapes[..], cuts));
    }
}

#[test]
fn the_clearance_of_every_cell_matches_the_distance_to_all_shapes() {
    let mut random = Random(41);
    for turn in [0.0, 90.0, 45.0, 0.02, 89.98, 200.0, -33.0] {
        let blocked: Vec<_> = (0..9)
            .map(|k| {
                let [x, z] = random.point(11.0);
                if k % 3 == 0 {
                    circle(x, z, random.range(0.05, 3.0))
                } else {
                    turned(x, z, random.range(0.05, 9.0), random.range(0.05, 2.0), turn)
                }
            })
            .collect();
        let [x, z] = random.point(8.0);
        let open = [turned(x, z, 5.0, 1.5, turn), circle(random.range(-8.0, 8.0), 0.0, 1.5)];
        let grid = square(20.0, &blocked, &open);
        let cap = grid.max_radius() + grid.cell();
        for (index, clearance) in grid.clearance().iter().enumerate() {
            let center =
                [index % grid.columns(), index / grid.columns()].map(|place| (place as f32 + 0.5) * 0.5 - 10.0);
            let near = true_clearance(center, &blocked, &[]).min(cap);
            let depth = open.iter().map(|shape| -shape.distance(center)).fold(f32::NEG_INFINITY, f32::max);
            let expected = if depth >= 0.0 { near.max(depth) } else { near };
            assert!((clearance - expected).abs() <= 1e-5, "{turn} {index}");
        }
    }
}

#[test]
fn every_kind_of_layout_change_matches_a_fresh_grid() {
    let mut random = Random(97);
    let shape = |random: &mut Random| {
        let [x, z] = random.point(12.0);
        if random.unit() < 0.4 {
            circle(x, z, random.range(0.1, 2.0))
        } else {
            turned(x, z, random.range(0.1, 6.0), random.range(0.1, 6.0), random.range(0.0, 360.0))
        }
    };
    let mut blocked: Vec<_> = (0..12).map(|_| shape(&mut random)).collect();
    let mut open: Vec<_> = (0..3).map(|_| shape(&mut random)).collect();
    let mut grid = square(20.0, &blocked, &open);
    for step in 0..240 {
        let k = random.range(0.0, blocked.len() as f32 - 0.5) as usize;
        match step % 8 {
            0 => blocked[k] = shape(&mut random),
            1 => drop(blocked.remove(k)),
            2 => blocked.insert(k, shape(&mut random)),
            3 => blocked.swap(0, k),
            4 => open[step % 3] = shape(&mut random),
            5 => std::mem::swap(&mut blocked[k], &mut open[0]),
            _ => {
                let [x, z] = blocked[k].center();
                blocked[k] = circle(x * 0.98, z * 0.98, 0.4);
            }
        }
        grid.update(&blocked, &open);
        let mut fresh = square(20.0, &blocked, &open);
        assert_eq!(grid.clearance(), fresh.clearance(), "step {step}");
        for _ in 0..20 {
            let point = random.point(10.0);
            assert_eq!(grid.clearance_at(point), fresh.clearance_at(point), "step {step} at {point:?}");
        }
        let (from, to) = ([-9.0, -9.0], [9.0, 9.0]);
        assert_eq!(find(&mut grid, from, to, 0.4), find(&mut fresh, from, to, 0.4));
    }
}

#[test]
fn an_ignored_shape_does_not_confuse_the_shapes_behind_it() {
    let budgeted = || NavGrid::new([0.0; 2], [10.0; 2], 1.0, 1 << 20, Some(170)).unwrap();
    let (wide, small) = (rectangle(5.0, 5.0, 10.0, 10.0), rectangle(5.0, 5.0, 1.0, 1.0));
    let (corner, moved) = (rectangle(2.0, 2.0, 1.0, 1.0), circle(1.5, 1.0, 0.5));
    let mut grid = budgeted();
    for (blocked, ignored) in [
        (vec![wide, small, corner], 1),
        (vec![wide, small, moved], 1),
        (vec![small, corner], 0),
        (vec![small, moved], 0),
        (vec![wide, small, moved], 1),
    ] {
        let mut fresh = budgeted();
        fresh.update(&blocked, &[]);
        assert!(grid.update(&blocked, &[]) > 0);
        for _ in 0..2 {
            assert_eq!(grid.clearance(), fresh.clearance());
            assert_eq!((grid.blocked(), grid.ignored_shapes()), (fresh.blocked(), ignored));
            let version = grid.version();
            assert_eq!(grid.update(&blocked, &[]), 0);
            assert_eq!((grid.last_updated_cells(), grid.version()), (0, version));
        }
    }
}

#[test]
fn limits_bound_the_work() {
    let maze: Vec<_> =
        (0..9).map(|k| rectangle((k * 2 - 8) as f32, if k % 2 == 0 { 1.0 } else { -1.0 }, 0.4, 18.0)).collect();
    let mut grid = square(20.0, &maze, &[]);
    let (from, to) = ([-9.5, -9.0], [9.5, 9.0]);
    let full = find(&mut grid, from, to, 0.2).unwrap();
    assert!(full.reached);
    assert_clear(&full.points, 0.2, &maze, &[]);
    let capped = grid.path(from, to, 0.2, 50, 50_000).unwrap();
    assert!(!capped.reached);
    assert_eq!(grid.last_expanded(), 50);
    assert_clear(&capped.points, 0.2, &maze, &[]);
    assert!(NavGrid::new([0.0; 2], [300.0; 2], 1.0, 65_536, None).is_none());
    assert!(NavGrid::new([0.0; 2], [256.0; 2], 1.0, 65_536, None).is_some());
    assert!(NavGrid::new([0.0; 2], [10.0; 2], 0.0, 1 << 20, None).is_none());
    let mut budgeted = NavGrid::new([0.0; 2], [10.0; 2], 1.0, 1 << 20, Some(170)).unwrap();
    let shapes = [rectangle(5.0, 5.0, 1.0, 1.0), rectangle(5.0, 5.0, 10.0, 10.0), rectangle(2.0, 2.0, 1.0, 1.0)];
    budgeted.update(&shapes, &[]);
    assert_eq!((budgeted.blocked().len(), budgeted.ignored_shapes()), (2, 1));
    assert_eq!(grid.max_radius(), 2.0);
    let (from, to) = ([-9.0, 9.0], [9.0, -9.0]);
    assert_eq!(find(&mut grid, from, to, 99.0), find(&mut grid, from, to, 2.0));
}

#[test]
fn results_are_deterministic() {
    let mut random = Random(3);
    let mut shapes: Vec<_> = (0..40)
        .map(|_| {
            let [x, z] = random.point(9.0);
            circle(x, z, random.range(0.2, 1.2))
        })
        .collect();
    let mut a = square(20.0, &shapes, &[]);
    shapes.reverse();
    let mut b = square(20.0, &shapes, &[]);
    for _ in 0..40 {
        let (from, to) = (random.point(10.0), random.point(10.0));
        let path = find(&mut a, from, to, 0.25);
        assert_eq!(path, find(&mut a, from, to, 0.25));
        assert_eq!(path, find(&mut b, from, to, 0.25));
        if let Some(path) = &path {
            assert_clear(&path.points[1..], 0.25, &shapes, &[]);
        }
        let is_reachable = a.reachable(from, to, 0.25);
        assert_eq!(is_reachable, b.reachable(from, to, 0.25));
        assert!(!is_reachable || path.is_some_and(|path| path.reached));
    }
}

#[test]
fn agent_sizes_alternate_across_door_changes() {
    let mut grid = square(20.0, &[rectangle(0.0, -5.5, 2.0, 9.0), rectangle(0.0, 5.5, 2.0, 9.0)], &[]);
    let crosses = |grid: &mut NavGrid, radius| grid.reachable([-5.0, 0.0], [5.0, 0.0], radius);
    assert!(crosses(&mut grid, 0.25) && !crosses(&mut grid, 1.25));
    let work = grid.work();
    assert!(crosses(&mut grid, 0.25) && !crosses(&mut grid, 1.25));
    assert!(grid.work() - work < grid.cell_count() as i64);
    grid.update(&[], &[]);
    assert!([1.25, 0.25, 0.75].iter().all(|radius| crosses(&mut grid, *radius)));
    grid.update(&[rectangle(0.0, 0.0, 2.0, 20.0)], &[]);
    assert!([0.25, 0.75, 1.25].iter().all(|radius| !crosses(&mut grid, *radius)));
}

fn shifted(shapes: &[NavShape], x: f32, z: f32) -> Vec<NavShape> {
    let shift = |shape: &NavShape| rectangle(shape.center()[0] + x, shape.center()[1] + z, 1.0, 1.0);
    shapes.iter().map(shift).collect()
}

fn tiles(first: f32, step: f32) -> Vec<NavShape> {
    (0..16).map(|i| rectangle(first + (i % 4) as f32 * step, first + (i / 4) as f32 * step, 1.0, 1.0)).collect()
}

fn updated(size: f32, blocked: &[NavShape], open: &[NavShape]) -> NavGrid {
    let mut grid = empty([0.0; 2], [size; 2], 1.0);
    grid.update(blocked, open);
    grid
}

#[test]
fn overlapping_dirty_regions_are_rebuilt_together() {
    let shapes = tiles(16.5, 2.0);
    let moved = shifted(&shapes, 1.0, 0.0);
    let mut grid = updated(128.0, &shapes, &[]);
    let original = grid.clearance().to_vec();
    assert_eq!(grid.update(&moved, &[]), 306);
    assert_eq!(grid.clearance(), updated(128.0, &moved, &[]).clearance());
    assert_eq!(grid.update(&shapes, &[]), 306);
    assert_eq!(grid.clearance(), original);
    assert_eq!(updated(64.0, &shapes, &[]).update(&moved, &[]), 4096);
    let separated = [rectangle(10.5, 10.5, 1.0, 1.0), rectangle(100.5, 100.5, 1.0, 1.0)];
    let moved = shifted(&separated, 1.0, 0.0);
    grid.update(&separated, &[]);
    assert_eq!(grid.update(&moved, &[]), 264);
    assert_eq!(grid.clearance(), updated(128.0, &moved, &[]).clearance());
}

#[test]
fn merging_dirty_regions_does_not_add_unchanged_cells() {
    let stationary = vec![rectangle(0.5, 14.5, 1.0, 1.0); 32];
    let mut open = stationary.clone();
    open.extend([rectangle(5.5, 5.5, 10.0, 10.0), rectangle(9.5, 9.5, 10.0, 10.0)]);
    let mut grid = updated(128.0, &[], &open);
    let work = grid.work();
    assert_eq!(grid.update(&[], &stationary), 242);
    assert_eq!(grid.work(), work);
    assert_eq!(grid.clearance(), updated(128.0, &[], &stationary).clearance());
    let shapes = tiles(8.5, 30.0);
    let displaced = shifted(&shapes, 14.0, 14.0);
    grid.update(&shapes, &[]);
    assert_eq!(grid.update(&displaced, &[]), 3872);
    assert_eq!(grid.clearance(), updated(128.0, &displaced, &[]).clearance());
}

#[test]
fn merged_dirty_regions_match_mixed_clipped_updates() {
    let (from, to) = ([0.5, 4.5], [10.5, 4.5]);
    let old = [rectangle(1.5, 4.5, 1.0, 1.0), rectangle(4.5, 4.5, 3.0, 1.0)];
    let new = [rectangle(2.5, 4.5, 1.0, 1.0), rectangle(5.5, 4.5, 3.0, 1.0)];
    let mut grid = updated(32.0, &old, &[rectangle(2.5, 4.5, 5.0, 1.0)]);
    grid.reachable(from, to, 0.25);
    let open = [rectangle(3.5, 4.5, 5.0, 1.0)];
    grid.update(&new, &open);
    let mut fresh = updated(32.0, &new, &open);
    assert_eq!(grid.clearance(), fresh.clearance());
    for radius in [0.0, 0.25, 0.5] {
        assert_eq!(grid.reachable(from, to, radius), fresh.reachable(from, to, radius));
        assert_eq!(find(&mut grid, from, to, radius), find(&mut fresh, from, to, radius));
    }
}

#[test]
fn paths_across_a_farm_agree_with_reachability() {
    let mut random = Random(11);
    let mut shapes: Vec<_> = (0..60).map(|_| random_shape(&mut random, 27.0, 0.3, [0.2, 0.8], [0.5, 2.5])).collect();
    shapes.extend([rectangle(-12.0, 10.0, 10.0, 6.0), rectangle(8.0, -10.0, 6.0, 8.0)]);
    let pairs: Vec<_> = (0..200).map(|_| (random.point(29.0), random.point(29.0))).collect();
    for cell in [1.0, 0.5] {
        let mut grid = empty([-30.0; 2], [60.0; 2], cell);
        grid.update(&shapes, &[]);
        let mut moved = shapes.clone();
        for k in 0..20 {
            let [x, z] = moved[k].center();
            moved[k] = rectangle(x + 1.0, z, 1.0, 1.0);
            grid.update(&moved, &[]);
        }
        let mut reached = |(a, b): &(Point, Point)| find(&mut grid, *a, *b, 0.3).is_some_and(|path| path.reached);
        let paths: Vec<_> = pairs.iter().map(&mut reached).collect();
        let joined: Vec<_> = pairs.iter().map(|(a, b)| grid.reachable(*a, *b, 0.3)).collect();
        assert_eq!(paths, joined);
    }
}

#[test]
fn steps_far_from_the_origin_keep_their_distance() {
    let mut random = Random(41);
    for origin in [0.0f32, 5_000.0, 900_000.0] {
        let mut paths = 0;
        for _ in 0..12 {
            let blocked: Vec<_> = (0..14)
                .map(|_| {
                    let (x, z) = (origin + random.range(0.0, 20.0), origin + random.range(0.0, 20.0));
                    turned(x, z, random.range(0.5, 5.0), random.range(0.5, 2.0), random.range(0.0, 90.0))
                })
                .collect();
            let mut grid = empty([origin; 2], [20.0; 2], 0.5);
            grid.update(&blocked, &[]);
            let Some(path) = find(&mut grid, [origin + 0.5; 2], [origin + 19.5; 2], 0.4) else {
                continue;
            };
            paths += 1;
            for pair in path.points[1..].windows(2) {
                for step in 0..=40 {
                    let point = between(pair[0], pair[1], step as f32 / 40.0);
                    let error = 0.001 + 2.0 * (origin.next_up() - origin);
                    assert!(true_clearance(point, &blocked, &[]) > 0.4 - error);
                }
            }
        }
        assert!(paths > 6);
    }
}

#[test]
fn an_opening_lets_a_step_through_a_wall_only_where_it_is() {
    let wall = [rectangle(0.0, 0.0, 1.0, 20.0)];
    let mut grid = square(20.0, &wall, &[rectangle(0.0, 4.0, 3.0, 2.0)]);
    let (a, b) = ([-3.0, 4.0], [3.0, 4.0]);
    assert_eq!(find(&mut grid, a, b, 0.3).unwrap().points, [a, b]);
    assert!(grid.reachable([-3.0, -8.0], [3.0, -8.0], 0.3));
    assert!(!grid.reachable([-3.0, -8.0], [3.0, -8.0], 1.2));
    grid.update(&wall, &[]);
    assert!(!grid.reachable(a, b, 0.3));
}

#[test]
fn a_wall_across_a_partial_last_column_or_row_separates_the_grid() {
    for axis in [0, 1] {
        let turn = |point: Point| if axis == 0 { point } else { [point[1], point[0]] };
        let (center, size) = (turn([5.1, 5.0]), turn([10.24, 1.0]));
        let mut grid = empty([0.0; 2], turn([10.2, 10.0]), 0.5);
        grid.update(&[rectangle(center[0], center[1], size[0], size[1])], &[]);
        let (from, to) = (turn([5.0, 1.0]), turn([5.0, 9.0]));
        assert!(!grid.reachable(from, to, 0.0));
        let path = find(&mut grid, from, to, 0.0).unwrap();
        assert!(!path.reached && path.points.iter().all(|point| point[axis] <= 10.2));
    }
}

#[test]
fn a_wall_of_single_tiles_separates_a_small_grid() {
    let level = ["..........", "#######.##", "..........", "##.#######", "..........", "##########", ".........."];
    let mut walls = Vec::new();
    for (row, tiles) in level.iter().enumerate() {
        for (column, _) in tiles.bytes().enumerate().filter(|(_, tile)| *tile == b'#') {
            walls.push(rectangle(column as f32 + 0.5, row as f32 + 0.5, 1.0, 1.0));
        }
    }
    let (from, to) = ([5.0, 0.5], [5.0, 6.5]);
    let mut grid = empty([0.0; 2], [10.0, 7.0], 1.0);
    grid.update(&walls[..walls.len() - 1], &[]);
    assert!(grid.reachable(from, to, 0.3));
    grid.update(&walls, &[]);
    assert_eq!(grid.ignored_shapes(), 0);
    assert!(!grid.reachable(from, to, 0.3));
    let path = find(&mut grid, from, to, 0.3).unwrap();
    assert!(!path.reached && path.points.iter().all(|point| point[1] < 5.0));
}

#[test]
fn the_shape_budget_follows_the_cell_limit_and_not_the_grid_size() {
    for (cells, count) in [(65_536, 512), (262_144, 4096)] {
        let posts: Vec<_> =
            (0..count).map(|i| circle((i % 64) as f32 * 0.25 + 2.0, (i / 64) as f32 * 0.25 + 2.0, 0.1)).collect();
        let mut small = NavGrid::new([0.0; 2], [20.0; 2], 0.5, cells, None).unwrap();
        small.update(&posts, &[]);
        assert_eq!(small.blocked().len(), count);
    }
    let mut largest = NavGrid::new([0.0; 2], [256.0; 2], 1.0, 65_536, None).unwrap();
    largest.update(&[rectangle(128.0, 128.0, 256.0, 256.0); 17], &[]);
    assert_eq!(largest.blocked().len(), 16);
}

#[test]
fn the_nearest_free_place_stays_inside_a_partial_last_column() {
    let mut grid = empty([0.0; 2], [10.2, 10.0], 0.5);
    grid.update(&[rectangle(9.6, 5.0, 1.0, 10.0)], &[]);
    assert_eq!(grid.nearest_free([9.6, 5.25], 0.0), Some([8.75, 5.25]));
    assert!(grid.reachable([1.0, 5.0], [8.75, 5.25], 0.0));
}

#[test]
fn cells_with_their_center_inside_the_grid_stay() {
    for (size, cells) in [(10.0, 20), (10.2, 20), (10.3, 21), (10.5, 21), (0.2, 1)] {
        assert_eq!(empty([0.0; 2], [size; 2], 0.5).cell_count(), cells * cells, "{size}");
    }
}

#[test]
fn fallbacks_stay_inside_grids_narrower_than_half_a_cell() {
    let point = [0.05, 0.05];
    for (size, center) in [([0.2, 0.2], [0.1, 0.1]), ([0.2, 1.5], [0.1, 0.25]), ([1.5, 0.2], [0.25, 0.1])] {
        let mut grid = empty([0.0; 2], size, 0.5);
        grid.update(&[circle(point[0], point[1], 0.02)], &[]);
        assert_eq!(grid.nearest_free(point, 0.0), Some(center));
        let path = find(&mut grid, point, point, 0.0);
        assert_eq!(path, Some(NavPath { points: vec![point, center], reached: false }));
    }
}

#[test]
fn an_opening_updates_cells_on_an_axis_narrower_than_half_a_cell() {
    let (start, block) = ([-1.0, 2.0], [rectangle(-0.5, 2.5, 3.0, 3.0)]);
    for (size, center) in [([0.125, 1.5], [-0.9375, 2.75]), ([1.5, 0.125], [-0.25, 2.0625])] {
        let mut grid = empty(start, size, 0.5);
        grid.update(&block, &[]);
        assert_eq!(grid.nearest_free(start, 0.01), None);
        assert_eq!(grid.update(&block, &[circle(center[0], center[1], 0.02)]), 1);
        assert_eq!(grid.nearest_free(start, 0.01), Some(center));
        assert!(grid.reachable(start, center, 0.01));
        assert_eq!(grid.update(&block, &[]), 1);
        assert_eq!(grid.nearest_free(start, 0.01), None);
    }
}

#[test]
fn a_clear_line_through_a_doorway_between_cell_centers_is_taken() {
    let (from, to) = ([0.0, -3.0], [0.0, 3.0]);
    let width = 5.0 - 0.75 / 2.0;
    let walls = [rectangle(-5.0 + width / 2.0, 0.0, width, 0.4), rectangle(5.0 - width / 2.0, 0.0, width, 0.4)];
    let mut grid = square(10.0, &walls, &[]);
    assert_eq!(find(&mut grid, from, to, 0.3), Some(NavPath { points: vec![from, to], reached: true }));
    assert!(grid.reachable(from, to, 0.3));
    assert!(!find(&mut grid, from, to, 0.4).unwrap().reached);
    assert!(!grid.reachable(from, to, 0.4));
}

#[test]
fn a_clear_line_is_not_replaced_by_a_detour() {
    let walls = [rectangle(-1.875, 0.0, 3.0, 0.4), rectangle(1.875, 0.0, 3.0, 0.4)];
    let mut grid = square(10.0, &walls, &[]);
    let from = [0.0, -2.0];
    assert_eq!(find(&mut grid, from, [0.0, 2.0], 0.3).unwrap().points, [from, [0.0, 2.0]]);
    let outside = find(&mut grid, from, [0.0, 9.0], 0.3);
    assert_eq!(outside, Some(NavPath { points: vec![from, [0.0, 5.0]], reached: false }));
}

#[test]
fn destinations_outside_only_give_partial_paths() {
    let mut grid = empty([0.0; 2], [4.0; 2], 1.0);
    for target in [[5.0, 2.0], [-1.0, 2.0], [2.0, 5.0], [2.0, -1.0]] {
        let path = find(&mut grid, [2.0, 2.0], target, 0.0).unwrap();
        assert!(!path.reached && !grid.reachable([2.0, 2.0], target, 0.0));
        assert_eq!(path.points[path.points.len() - 1], grid.clamp(target));
    }
    assert!(grid.reachable([-1.0, 2.0], [4.0, 2.0], 0.0));
    let path = find(&mut grid, [-1.0, 2.0], [4.0, 2.0], 0.0).unwrap();
    assert!(path.reached && path.points[path.points.len() - 1] == [4.0, 2.0]);
}

#[test]
fn added_duplicates_and_many_open_shapes_match_a_fresh_grid() {
    let open: Vec<_> = (0..120).map(|i| circle((i % 12 * 5 + 2) as f32, (i / 12 * 5 + 2) as f32, 1.2)).collect();
    let mut grid = updated(64.0, &[], &open);
    let repeated = [rectangle(32.0, 32.0, 6.0, 6.0); 35];
    grid.update(&repeated, &open);
    let mut fresh = updated(64.0, &repeated, &open);
    assert_eq!(grid.clearance(), fresh.clearance());
    let (from, to) = ([2.0, 2.0], [62.0, 62.0]);
    assert_eq!(find(&mut grid, from, to, 0.25), find(&mut fresh, from, to, 0.25));
}

#[test]
fn cached_regions_answer_paths_and_reachability() {
    let mut grid = empty([-16.0; 2], [32.0; 2], 1.0);
    grid.update(&[rectangle(0.0, -9.0, 1.0, 16.0), rectangle(0.0, 9.0, 1.0, 16.0)], &[]);
    let (from, to) = ([-8.0, 0.0], [8.0, 0.0]);
    assert!(find(&mut grid, from, to, 0.2).unwrap().reached);
    assert!(find(&mut grid, [-8.0, 2.0], [8.0, -2.0], 0.2).unwrap().reached);
    assert!(grid.reachable(from, to, 0.2) && grid.reachable(from, to, 0.1));
    assert!(!grid.reachable(from, to, 1.2));
    let ring = [
        rectangle(8.0, 0.0, 6.0, 0.6),
        rectangle(8.0, 4.0, 6.0, 0.6),
        rectangle(5.3, 2.0, 0.6, 4.6),
        rectangle(10.7, 2.0, 0.6, 4.6),
    ];
    grid.update(&ring, &[]);
    let first = find(&mut grid, [-10.0, 2.0], [8.0, 2.0], 0.25).unwrap();
    assert!(!first.reached);
    assert_eq!(find(&mut grid, [-10.0, 2.0], [8.0, 2.0], 0.25), Some(first));
}

#[test]
fn equal_priorities_give_the_same_path_again() {
    let baffles =
        [rectangle(48.0, 40.0, 1.0, 70.0), rectangle(24.0, 56.0, 1.0, 70.0), rectangle(72.0, 56.0, 1.0, 70.0)];
    let mut grid = updated(96.0, &baffles, &[]);
    let (from, to) = ([4.0, 4.0], [92.0, 92.0]);
    let first = find(&mut grid, from, to, 0.25).unwrap();
    assert!(first.reached);
    assert_eq!(find(&mut grid, from, to, 0.25), Some(first));
    assert!(find(&mut grid, to, from, 0.25).unwrap().reached);
}

#[test]
fn small_grids_and_values_that_are_not_finite() {
    for [width, height] in [[1, 1], [9, 7], [8, 8], [13, 5], [17, 4], [13, 37]] {
        let size = [width as f32, height as f32];
        let mut grid = empty([-2.0, -3.0], size, 1.0);
        grid.update(&[], &[]);
        assert_eq!(grid.cell_count(), width * height);
        assert!(grid.reachable([-1.5, -2.5], [size[0] - 2.5, size[1] - 3.5], 0.1));
        assert_eq!(find(&mut grid, [f32::NAN, 0.0], [0.0, 0.0], 0.1), None);
        assert_eq!(grid.nearest_free([f32::INFINITY, 0.0], 0.1), None);
        assert!(!grid.reachable([f32::NEG_INFINITY, 0.0], [0.0, 0.0], 0.1));
    }
    let mut grid = updated(16.0, &[rectangle(8.0, 8.0, 2.0, 2.0)], &[]);
    assert_eq!(grid.nearest_free([1.0, 1.0], 0.2), Some([1.0, 1.0]));
    assert!(grid.nearest_free([8.0, 8.0], 0.2).is_some());
    let mut holed = updated(16.0, &[rectangle(8.0, 8.0, 16.0, 16.0)], &[circle(8.5, 8.5, 0.7)]);
    assert_eq!(holed.nearest_free([8.5, 8.5], 0.25), Some([8.5, 8.5]));
}

#[test]
fn cached_regions_end_with_an_update() {
    let mut grid = updated(24.0, &[], &[]);
    let (from, to) = ([2.0, 12.0], [22.0, 12.0]);
    assert!(grid.reachable(from, to, 0.25));
    find(&mut grid, from, to, 0.25);
    find(&mut grid, from, to, 0.25);
    grid.update(&[rectangle(12.0, 12.0, 1.0, 24.0)], &[]);
    assert!(!grid.reachable(from, to, 0.25));
    assert!(!find(&mut grid, from, to, 0.25).unwrap().reached);
}

#[test]
fn a_path_replaces_the_points_of_the_last_one() {
    let mut grid = square(16.0, &[NavShape::rectangle(0.0, 2.0, 1.0, 12.0, 0.0).unwrap()], &[]);
    let mut points = Vec::new();
    let far = [[-6.0, 6.0], [6.0, 6.0]];
    let pairs = [
        far,
        [[-6.0, 6.0], [-5.0, 6.0]],
        far,
        [[-6.0, 6.0]; 2],
        [[-6.0, 6.0], [40.0, 6.0]],
        [[-6.0, -7.0], [6.0, -7.0]],
    ];
    let mut counts = Vec::new();
    for [from, to] in pairs {
        let reached = grid.path_into(from, to, 0.3, 20_000, 50_000, &mut points).unwrap();
        let path = grid.path(from, to, 0.3, 20_000, 50_000).unwrap();
        assert_eq!((&points, reached), (&path.points, path.reached));
        counts.push(points.len());
    }
    assert!(counts[0] > 2 && counts[4] > 2, "{counts:?}");
    assert_eq!([counts[1], counts[2], counts[3], counts[5]], [2, counts[0], 1, 2]);
    assert_eq!(grid.path_into([f32::NAN; 2], [0.0; 2], 0.3, 20_000, 50_000, &mut points), None);
    assert!(points.is_empty());
}

#[test]
fn short_and_long_routes_keep_all_their_points_when_the_grid_is_reused() {
    let mut grid = empty([0.; 2], [32.; 2], 0.5);
    let start = [2., 2.];
    let route = |grid: &mut NavGrid, end| find(grid, start, end, 0.4).unwrap();
    assert_eq!(route(&mut grid, start), NavPath { points: vec![start], reached: true });
    assert_eq!(route(&mut grid, [40., 2.]), NavPath { points: vec![start, [32., 2.]], reached: false });
    let walls: Vec<_> =
        (0..7).map(|i| rectangle(if i % 2 == 0 { 14. } else { 18. }, 4. * (i + 1) as f32, 28., 0.5)).collect();
    grid.update(&walls, &[]);
    for _ in 0..2 {
        let end = [2., 30.];
        let path = route(&mut grid, end);
        assert!(path.reached && path.points.len() > 14);
        assert_eq!(path.points.first(), Some(&start));
        assert_eq!(path.points.last(), Some(&end));
        for (i, point) in path.points.iter().enumerate() {
            assert!(!path.points[..i].contains(point));
        }
        assert_eq!(route(&mut grid, [5., 2.5]).points, [start, [5., 2.5]]);
    }
}

#[test]
fn concurrent_grids_keep_their_own_walls_and_routes() {
    let route = |grid: &mut NavGrid, i: usize| {
        grid.update(&[rectangle(16., i as f32 + 4., 1., 30.)], &[]);
        find(grid, [2., 4.], [30., 4.], 0.4).unwrap()
    };
    let grid = || empty([0.; 2], [32.; 2], 0.5);
    let expected: Vec<_> = (0..8).map(|i| route(&mut grid(), i)).collect();
    assert!(expected.windows(2).all(|pair| pair[0] != pair[1]));
    let mut grids: Vec<_> = (0..8).map(|_| grid()).collect();
    let start = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for (pair, grids) in grids.chunks_mut(2).enumerate() {
            let (start, expected) = (&start, &expected);
            scope.spawn(move || {
                start.wait();
                for _ in 0..20 {
                    for (offset, grid) in grids.iter_mut().enumerate() {
                        let i = pair * 2 + offset;
                        assert_eq!(route(grid, i), expected[i]);
                    }
                }
            });
        }
    });
}
