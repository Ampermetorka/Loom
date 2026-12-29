use loom_game::{MAX_POLYGONS, NavMesh, Point3};

type Polygon = Vec<Point3>;

const CLIMB: f32 = 0.35;
const WELD: f32 = 0.01;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, limit: usize) -> usize {
        self.next() as usize % limit
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.next() % 65536) as f32 / 65535.0
    }

    fn point(&mut self, [x, y, z]: Point3) -> Point3 {
        [self.range(-x, x), self.range(-y, y), self.range(-z, z)]
    }
}

fn mesh(polygons: &[Polygon]) -> NavMesh {
    NavMesh::new(polygons, CLIMB, WELD)
}

fn plate(x0: f32, z0: f32, x1: f32, z1: f32, y: f32) -> Polygon {
    vec![[x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]]
}

fn square(x: f32, z: f32) -> Polygon {
    vec![[x, 0.0, z], [x + 1.0, 0.0, z], [x + 1.0, 0.0, z + 1.0], [x, 0.0, z + 1.0]]
}

fn strip_along(x: f32, [low, high]: [f32; 2], [from, to]: [f32; 2]) -> Polygon {
    vec![[x, low, from], [x, high, to], [x + 1.0, high, to], [x + 1.0, low, from]]
}

fn strip(x: f32, low: f32, high: f32) -> Polygon {
    strip_along(x, [low, high], [0.0, 4.0])
}

fn reversed(polygon: &Polygon) -> Polygon {
    polygon.iter().rev().copied().collect()
}

fn terrain(side: usize, random: &mut Random) -> Vec<Polygon> {
    let heights: Vec<f32> = (0..(side + 1) * (side + 1)).map(|_| random.range(0.0, 1.0)).collect();
    let corner = |x: usize, z: usize| [x as f32 * 1.5, heights[z * (side + 1) + x], z as f32 * 1.5];
    let mut polygons = Vec::new();
    for (x, z) in (0..side * side).map(|place| (place % side, place / side)) {
        let (a, c) = (corner(x, z), corner(x + 1, z + 1));
        for triangle in [[a, corner(x, z + 1), c], [a, c, corner(x + 1, z)]] {
            if random.below(6) != 0 {
                polygons.push(triangle.to_vec());
            }
        }
    }
    polygons
}

fn distance(a: Point3, b: Point3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[track_caller]
fn assert_close(a: Point3, b: Point3) {
    assert!(distance(a, b) <= 1e-4, "{a:?} against {b:?}");
}

#[track_caller]
fn path_between(mesh: &mut NavMesh, from: Point3, to: Point3) -> Vec<Point3> {
    let mut path = Vec::new();
    assert!(mesh.find_path(from, to, &mut path), "no path from {from:?} to {to:?}");
    for point in &path {
        assert!(mesh.polygon_at(*point, 1e-3).is_some(), "{point:?} is not on the mesh");
    }
    path
}

#[track_caller]
fn assert_no_path(mesh: &mut NavMesh, from: Point3, to: Point3) {
    let mut path = vec![[0.0; 3]];
    assert!(!mesh.find_path(from, to, &mut path));
    assert!(path.is_empty());
}

#[track_caller]
fn assert_path(mesh: &mut NavMesh, points: &[Point3]) {
    let path = path_between(mesh, points[0], points[points.len() - 1]);
    assert_eq!(path.len(), points.len(), "{path:?}");
    path.iter().zip(points).for_each(|(a, b)| assert_close(*a, *b));
}

fn first_portal(mesh: &NavMesh, polygon: usize) -> Option<[Point3; 2]> {
    mesh.neighbours(polygon).next().and_then(|link| mesh.portal(link))
}

#[test]
fn small_triangles_survive_translation_and_winding() {
    for offset in [0.0, 4_000_000.0] {
        let moved = |x: f32, z: f32| [x + offset, 0.0, z + offset];
        let triangle = vec![moved(0.0, 0.0), moved(0.0, 1.0), moved(1.0, 4.0)];
        let (start, end) = (moved(0.25, 1.25), moved(0.5, 2.25));
        for polygon in [reversed(&triangle), triangle] {
            let mut mesh = NavMesh::new(&[polygon], CLIMB, 0.0);
            assert_eq!(mesh.polygon_count(), 1);
            assert_eq!(mesh.polygon_at(start, f32::INFINITY), Some(0));
            assert_eq!(path_between(&mut mesh, start, end), [start, end]);
        }
    }
}

#[test]
fn a_grid_of_tiles_is_crossed_in_a_straight_line() {
    let polygons: Vec<Polygon> = (0..9).map(|place| square((place % 3) as f32, (place / 3) as f32)).collect();
    let mut mesh = mesh(&polygons);
    assert_eq!((mesh.polygon_count(), mesh.portal_count()), (9, 12));
    assert_path(&mut mesh, &[[0.5, 0.0, 0.5], [2.5, 0.0, 2.5]]);
    assert_path(&mut mesh, &[[0.2, 0.0, 0.3], [0.7, 0.0, 0.6]]);
    assert_close(mesh.centroid(4), [1.5, 0.0, 1.5]);
}

#[test]
fn a_ramp_joins_two_platforms() {
    let ramp = vec![[2.0, 0.0, 1.5], [4.0, 1.0, 1.5], [4.0, 1.0, 2.0], [2.0, 0.0, 2.0]];
    let mut mesh = mesh(&[plate(0.0, 0.0, 2.0, 2.0, 0.0), ramp, plate(4.0, 0.0, 6.0, 2.0, 1.0)]);
    assert_eq!((mesh.polygon_count(), mesh.portal_count()), (3, 2));
    assert_path(&mut mesh, &[[1.0, 0.0, 0.2], [2.0, 0.0, 1.5], [4.0, 1.0, 1.5], [5.0, 1.0, 0.2]]);
    let path = path_between(&mut mesh, [1.0, 0.0, 1.75], [5.0, 1.0, 1.75]);
    assert!((path[path.len() - 1][1] - 1.0).abs() <= 1e-4);
    let goal = [3.0, 0.6, 1.8];
    let path = path_between(&mut mesh, [0.5, 5.0, 1.8], goal);
    let last = path[path.len() - 1];
    assert_close(last, mesh.nearest(goal, f32::INFINITY).unwrap().1);
    assert_eq!(mesh.polygon_at(last, 1e-3), Some(1));
}

#[test]
fn a_long_side_joins_two_short_ones() {
    let short = [plate(2.0, 0.0, 3.0, 1.0, 0.0), plate(2.0, 1.0, 3.0, 2.0, 0.0)];
    let [top, bottom] = short;
    let mut mesh = mesh(&[plate(0.0, 0.0, 2.0, 2.0, 0.0), top, bottom]);
    assert_eq!(mesh.portal_count(), 3);
    let path = path_between(&mut mesh, [0.5, 0.0, 0.5], [2.5, 0.0, 1.5]);
    assert_close(path[0], [0.5, 0.0, 0.5]);
    assert_close(path[path.len() - 1], [2.5, 0.0, 1.5]);
}

#[test]
fn only_gaps_within_the_weld_are_closed() {
    let first = plate(0.0, 0.0, 1.0, 1.0, 0.0);
    let mut apart = mesh(&[first.clone(), plate(1.05, 0.0, 2.0, 1.0, 0.0)]);
    assert_eq!(apart.portal_count(), 0);
    assert_no_path(&mut apart, [0.5, 0.0, 0.5], [1.5, 0.0, 0.5]);
    assert_eq!(mesh(&[first, plate(1.005, 0.0, 2.0, 1.0, 0.0)]).portal_count(), 1);
}

#[test]
fn only_connected_polygons_have_a_path() {
    let mut polygons: Vec<Polygon> = (0..32).map(|x| square(x as f32, 0.0)).collect();
    polygons.push(plate(0.0, 0.0, 32.0, 1.0, 2.0));
    let mut mesh = mesh(&polygons);
    let (start, goal) = ([0.5, 0.0, 0.5], [31.5, 0.0, 0.5]);
    for (from, to) in [(start, goal), (goal, start)] {
        let path = path_between(&mut mesh, from, to);
        assert_eq!((path[0], path[path.len() - 1]), (from, to));
        assert_no_path(&mut mesh, start, [31.5, 2.0, 0.5]);
    }
}

#[test]
fn steps_are_climbed_up_to_the_limit() {
    let steps = |height: f32| mesh(&[plate(0.0, 0.0, 1.0, 1.0, 0.0), plate(1.0, 0.0, 2.0, 1.0, height)]);
    let (mut low, mut high) = (steps(0.3), steps(0.5));
    assert_eq!((low.portal_count(), high.portal_count()), (1, 0));
    path_between(&mut low, [0.5, 0.0, 0.5], [1.5, 0.3, 0.5]);
    assert_no_path(&mut high, [0.5, 0.0, 0.5], [1.5, 0.5, 0.5]);
}

#[test]
fn a_path_bends_at_the_inner_corners() {
    let (left, right) = (plate(0.0, 0.0, 1.0, 3.0, 0.0), plate(2.0, 0.0, 3.0, 3.0, 0.0));
    let bottom = plate(0.0, 3.0, 3.0, 4.0, 0.0);
    let turned = [reversed(&left), bottom.clone(), reversed(&right)];
    for polygons in [[left, bottom, right], turned] {
        let mut mesh = mesh(&polygons);
        assert_eq!(mesh.portal_count(), 2);
        let mut points = [[0.5, 0.0, 0.5], [1.0, 0.0, 3.0], [2.0, 0.0, 3.0], [2.5, 0.0, 0.5]];
        assert_path(&mut mesh, &points);
        points.reverse();
        assert_path(&mut mesh, &points);
    }
}

#[test]
fn points_find_their_polygon() {
    let polygons = [plate(0.0, 0.0, 1.0, 1.0, 0.0), plate(1.0, 0.0, 2.0, 1.0, 0.0), plate(0.0, 0.0, 1.0, 1.0, 3.0)];
    let mut mesh = mesh(&polygons);
    let everywhere = f32::INFINITY;
    for (point, limit, polygon) in [
        ([0.5, 0.1, 0.5], everywhere, Some(0)),
        ([0.5, 2.8, 0.5], everywhere, Some(2)),
        ([1.5, 0.0, 0.5], everywhere, Some(1)),
        ([0.5, 1.5, 0.5], 1.0, None),
        ([5.0, 0.0, 5.0], everywhere, None),
        ([-1.0, 0.0, 0.5], everywhere, None),
    ] {
        assert_eq!(mesh.polygon_at(point, limit), polygon, "{point:?}");
    }
    for (point, polygon, closest) in [
        ([1.5, 0.2, 0.5], 1, [1.5, 0.0, 0.5]),
        ([4.0, 0.0, 0.5], 1, [2.0, 0.0, 0.5]),
        ([100.0, 0.0, -50.0], 1, [2.0, 0.0, 0.0]),
        ([0.5, 2.6, 0.5], 2, [0.5, 3.0, 0.5]),
    ] {
        let found = mesh.nearest(point, everywhere).unwrap();
        assert_eq!(found.0, polygon, "{point:?}");
        assert_close(found.1, closest);
    }
    assert_eq!(mesh.nearest([4.0, 0.0, 0.5], 1.0), None);
    assert_eq!(mesh.nearest([f32::NAN, 0.0, 0.0], everywhere), None);
}

#[test]
fn broken_polygons_are_left_out() {
    let (nan, infinite) = (f32::NAN, f32::INFINITY);
    let round = (0..17).map(|index| index as f32 * 0.3).map(|angle| [angle.cos(), 0.0, angle.sin()]).collect();
    let bent = vec![[0.0, 0.0, 2.0], [2.0, 0.0, 2.0], [1.0, 0.0, 0.5], [2.0, 0.0, 0.0], [0.0; 3]];
    let broken: [Polygon; 11] = [
        vec![],
        vec![[0.0; 3]],
        vec![[0.0; 3], [1.0, 0.0, 0.0]],
        vec![[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        vec![[0.0; 3], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0]],
        vec![[nan, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]],
        vec![[infinite, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]],
        vec![[0.0; 3]; 3],
        round,
        bent,
        vec![[-1e30, 0.0, 0.0], [1e30, 0.0, 0.0], [0.0, 0.0, 1e30]],
    ];
    let mut path = Vec::new();
    for polygons in broken.iter().map(std::slice::from_ref).chain([&[] as &[Polygon], &broken]) {
        let mut mesh = NavMesh::new(polygons, nan, -infinite);
        assert_eq!((mesh.climb(), mesh.weld()), (CLIMB, WELD));
        assert_eq!((mesh.polygon_count(), mesh.portal_count()), (0, 0));
        assert!(!mesh.find_path([0.0; 3], [1.0, 0.0, 1.0], &mut path));
        assert_eq!(mesh.nearest([0.5, 0.0, 0.5], infinite), None);
        assert_eq!(mesh.polygon_at([0.5, 0.0, 0.5], infinite), None);
        assert_eq!((mesh.centroid(1000), mesh.neighbours(1000), mesh.portal(1000)), ([0.0; 3], 0..0, None));
    }
    let mut same = NavMesh::new(&vec![square(0.0, 0.0); 3], nan, -infinite);
    assert_eq!(same.polygon_count(), 3);
    assert!(same.find_path([0.0; 3], [1.0, 0.0, 1.0], &mut path));
    assert!(!same.find_path([nan, 0.0, 0.0], [1.0, 0.0, 1.0], &mut path));
    assert!(same.nearest([0.5, 0.0, 0.5], infinite).is_some());
    assert!(same.polygon_at([0.5, 0.0, 0.5], infinite).is_some());
    let many: Vec<Polygon> = (0..5000).map(|place| square((place % 100) as f32, (place / 100) as f32)).collect();
    assert_eq!(mesh(&many).polygon_count(), MAX_POLYGONS);
}

#[test]
fn a_path_goes_around_through_the_low_end() {
    let (flat, ramp) = (strip(0.0, 0.0, 0.0), strip(1.0, 0.0, 1.0));
    let (start, goal) = ([0.5, 0.0, 3.0], [1.5, 0.75, 3.0]);
    for polygons in [[flat.clone(), ramp.clone()], [reversed(&ramp), flat]] {
        let mut mesh = NavMesh::new(&polygons, 0.25, WELD);
        assert_eq!(mesh.portal_count(), 1);
        for (a, b) in [(start, goal), (goal, start)] {
            assert_eq!(path_between(&mut mesh, a, b), [a, [1.0, 0.25, 1.0], b]);
        }
        assert_eq!(path_between(&mut mesh, [0.5, 0.0, 0.5], [1.5, 0.125, 0.5]).len(), 2);
    }
}

#[test]
fn two_slopes_share_only_the_window_within_the_climb() {
    let (long, short) = (strip_along(0.0, [-2.0, 2.0], [-2.0, 6.0]), strip(1.0, 1.0, -1.0));
    for polygons in [[long.clone(), short.clone()], [short, long]] {
        let mesh = NavMesh::new(&polygons, 0.5, WELD);
        assert_eq!(mesh.portal_count(), 1);
        let ([left, right], back) = (first_portal(&mesh, 0).unwrap(), first_portal(&mesh, 1).unwrap());
        assert_eq!(back, [right, left]);
        let ends = if left[2] < right[2] { [left, right] } else { [right, left] };
        assert_eq!(ends, [[1.0, 0.25, 1.5], [1.0, 0.25, 2.5]]);
    }
}

#[test]
fn the_weld_does_not_lift_the_climb() {
    let flat = strip(0.0, 0.0, 0.0);
    let mut blocked = NavMesh::new(&[flat.clone(), strip(1.0, 0.03125, 0.03125)], 0.0, 0.05);
    assert_no_path(&mut blocked, [0.5, 0.0, 2.0], [1.5, 0.03125, 2.0]);
    let partial = NavMesh::new(&[flat, strip(1.0, 0.0, 0.03125)], 0.015625, 0.05);
    assert_eq!(partial.portal(0), Some([[1.0, 0.0, 0.0], [1.0, 0.015625, 2.0]]));
}

#[test]
fn windows_no_wider_than_the_weld_stay_closed() {
    let flat = strip(0.0, 0.0, 0.0);
    let portals = |low: f32, high: f32, climb: f32, weld: f32| {
        NavMesh::new(&[flat.clone(), strip(1.0, low, high)], climb, weld).portal_count()
    };
    for [low, high, climb, weld] in
        [[-1.0, 1.0, 0.0, 0.0], [0.25, 1.0, 0.25, 0.0], [0.0, 4.0, 0.125, 0.125], [0.0, 4.0, 0.0625, 0.125]]
    {
        assert_eq!(portals(low, high, climb, weld), 0);
    }
    assert_eq!(portals(0.0, 4.0, 0.125f32.next_up(), 0.125), 1);
}

#[test]
fn a_diagonal_seam_needs_no_weld() {
    let turn = |[x, y, z]: Point3| [3.0 * x - 4.0 * z, y, 4.0 * x + 3.0 * z];
    let polygons = [strip(0.0, 0.0, 0.0), strip(1.0, -1.0, 1.0)].map(|polygon| polygon.into_iter().map(turn).collect());
    let mesh = NavMesh::new(&polygons as &[Polygon], 0.25, 0.0);
    assert_eq!(first_portal(&mesh, 0), Some([turn([1.0, 0.0, 1.5]), turn([1.0, 0.25, 2.5])]));
}

#[test]
fn a_window_rounded_to_one_point_is_no_portal() {
    let along = [1_000_000.0, 1_000_004.0];
    let polygons = [strip_along(0.0, [0.0, 0.0], along), strip_along(1.0, [-2.0, 2.0], along)];
    assert_eq!(NavMesh::new(&polygons, 0.01, 0.0).portal_count(), 0);
}

#[test]
fn a_path_passes_opposite_windows_in_turn() {
    let mut mesh = NavMesh::new(&[strip(0.0, 0.0, 0.0), strip(1.0, 0.0, 1.0), strip(2.0, 1.0, 1.0)], 0.25, WELD);
    let (start, goal) = ([0.5, 0.0, 2.0], [2.5, 1.0, 2.0]);
    assert_eq!(path_between(&mut mesh, start, goal), [start, [1.0, 0.25, 1.0], [2.0, 1.0, 3.0], goal]);
}

#[test]
fn portals_match_sampled_step_heights() {
    for (a, b) in (0..81).map(|place| ((place % 9 - 4) as f32 / 4.0, (place / 9 - 4) as f32 / 4.0)) {
        let (flat, ramp) = (strip(0.0, 0.0, 0.0), strip(1.0, a, b));
        for polygons in [[flat.clone(), ramp.clone()], [ramp, flat]] {
            let portal = first_portal(&NavMesh::new(&polygons, 0.25, 0.0), 0);
            for part in (0..64).map(|sample| (sample as f32 + 0.5) / 64.0) {
                let is_allowed = (a + (b - a) * part).abs() <= 0.25;
                let is_inside = portal.is_some_and(|[left, right]| {
                    (left[2].min(right[2])..=left[2].max(right[2])).contains(&(4.0 * part))
                });
                assert_eq!(is_allowed, is_inside, "step {a} to {b} at {part}");
            }
        }
    }
}

#[test]
fn a_used_mesh_finds_the_paths_of_a_new_one() {
    let mut random = Random(11);
    let polygons = terrain(12, &mut random);
    let mut used = mesh(&polygons);
    let (mut path, mut expected, mut found) = (Vec::new(), Vec::new(), 0);
    for _ in 0..60 {
        let [from, to] = [(); 2].map(|_| [random.range(0.0, 18.0), 0.0, random.range(0.0, 18.0)]);
        let is_reached = used.find_path(from, to, &mut path);
        assert_eq!(is_reached, mesh(&polygons).find_path(from, to, &mut expected));
        assert_eq!(path, expected);
        found += usize::from(is_reached);
    }
    assert!(found > 30);
}

#[test]
fn random_meshes_answer_soundly() {
    let mut random = Random(99);
    let (mut path, mut found) = (Vec::new(), 0);
    for _ in 0..500 {
        let is_snapped = random.below(2) == 0;
        let mut polygons = Vec::new();
        for _ in 0..random.below(40) {
            let sides = random.below(19);
            let mut center = random.point([10.0, 2.0, 10.0]);
            if is_snapped {
                center = center.map(f32::floor);
            }
            let radius = random.range(0.0, 3.0);
            let tilt = [random.range(-0.6, 0.6), random.range(-0.6, 0.6)];
            let mut polygon: Polygon = Vec::new();
            for side in 0..sides {
                let angle = side as f32 / sides as f32 * std::f32::consts::TAU;
                let [x, z] = if is_snapped {
                    [f32::from(side % 4 >= 2), f32::from((side + 1) % 4 >= 2)]
                } else {
                    [angle.cos() * radius, angle.sin() * radius]
                };
                let x = if random.below(200) == 0 { f32::NAN } else { x };
                polygon.push([center[0] + x, center[1] + tilt[0] * x + tilt[1] * z, center[2] + z]);
            }
            if random.below(2) == 0 {
                polygon.reverse();
            }
            polygons.push(polygon);
        }
        let mut mesh = NavMesh::new(&polygons, random.range(0.0, 1.0), random.range(0.0, 0.1));
        for _ in 0..4 {
            let [from, to] = [(); 2].map(|_| random.point([14.0, 3.0, 14.0]));
            if mesh.find_path(from, to, &mut path) {
                let [start, goal] = [from, to].map(|point| mesh.nearest(point, f32::INFINITY).unwrap().1);
                assert!(path.len() >= 2);
                assert_close(path[0], start);
                assert_close(path[path.len() - 1], goal);
                assert!(path.iter().flatten().all(|axis| axis.is_finite()));
                found += 1;
            } else {
                assert!(path.is_empty());
            }
            assert!(mesh.polygon_at(from, f32::INFINITY).is_none_or(|polygon| polygon < mesh.polygon_count()));
            let limit = random.range(0.0, 5.0);
            if let Some((polygon, point)) = mesh.nearest(to, limit) {
                assert!(polygon < mesh.polygon_count() && distance(point, to) <= limit * 1.0001);
            }
        }
    }
    assert!(found > 200);
}

#[test]
fn wild_polygons_and_settings_are_answered() {
    let mut random = Random(555);
    let mut path = Vec::new();
    let odd = [0.0, -0.0, 1.0, -1.0, 0.5, 1e-30, 1e30, -1e30, f32::MAX, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for _ in 0..8_000 {
        let mut axis = |is_flat: bool| match random.below(10) {
            0 => odd[random.below(odd.len())],
            _ if is_flat => 0.0,
            _ => random.below(41) as f32 - 20.0,
        };
        let mut points =
            |count: usize| -> Polygon { (0..count).map(|_| [axis(false), axis(true), axis(false)]).collect() };
        let sizes = points(4);
        let polygons: Vec<Polygon> = sizes.iter().flatten().map(|size| points(size.abs().min(20.0) as usize)).collect();
        let [climb, weld, limit] = points(1)[0];
        let mut mesh = NavMesh::new(&polygons, climb, weld);
        for pair in points(12).chunks(2) {
            let count = mesh.polygon_count();
            for polygon in [0, count, count + 2] {
                mesh.height(polygon, pair[0][0], pair[0][2]);
                assert!(mesh.neighbours(polygon).all(|link| mesh.portal(link).is_some()));
            }
            assert!(mesh.polygon_at(pair[0], limit).is_none_or(|polygon| polygon < count));
            assert!(mesh.nearest(pair[1], limit).is_none_or(|(polygon, _)| polygon < count));
            assert_eq!(mesh.find_path(pair[0], pair[1], &mut path), !path.is_empty());
        }
    }
}
