use super::{NavMesh, polygon::distance_squared};
use crate::Point3;
use std::collections::HashMap;

struct Random(u64);

impl Random {
    fn range(&mut self, low: f32, high: f32) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        low + (high - low) * ((self.0 >> 33) % 65536) as f32 / 65535.0
    }
}

fn terrain(side: usize, random: &mut Random) -> NavMesh {
    terrain_at(0.0, side, random)
}

fn terrain_at(origin: f32, side: usize, random: &mut Random) -> NavMesh {
    let heights: Vec<f32> = (0..(side + 1) * (side + 1)).map(|_| random.range(0.0, 1.0)).collect();
    let corner =
        |x: usize, z: usize| [origin + x as f32 * 1.5, heights[z * (side + 1) + x], z as f32 * 1.5 - origin / 4096.0];
    let mut polygons = Vec::new();
    for (x, z) in (0..side * side).map(|place| (place % side, place / side)) {
        let (a, c) = (corner(x, z), corner(x + 1, z + 1));
        polygons.extend([[a, corner(x, z + 1), c], [a, c, corner(x + 1, z)]]);
    }
    polygons.retain(|_| random.range(0.0, 6.0) >= 1.0);
    NavMesh::new(&polygons, 0.35, 0.01)
}

#[test]
fn the_nearest_point_is_the_closest_of_all_polygons() {
    let mut random = Random(5);
    for side in [1, 4, 9] {
        let mut mesh = terrain(side, &mut random);
        let edge = side as f32 * 1.5 + 4.0;
        for _ in 0..300 {
            let point = [random.range(-4.0, edge), random.range(-3.0, 4.0), random.range(-4.0, edge)];
            let (polygon, nearest) = mesh.nearest(point, f32::INFINITY).unwrap();
            let distance_to = |polygon: usize| distance_squared(mesh.polygons.closest_point(polygon, point), point);
            let least = (0..mesh.polygon_count()).map(distance_to).fold(f32::INFINITY, f32::min);
            assert_eq!(distance_squared(nearest, point), least);
            assert_eq!(nearest, mesh.polygons.closest_point(polygon, point));
            assert!(least == 0.0 || mesh.nearest(point, least.sqrt() * 0.99).is_none());
        }
    }
}

#[test]
fn padding_adds_no_corner_far_from_the_origin() {
    let mut random = Random(41);
    let origin = 4_000_000.0;
    let mesh = terrain_at(origin, 8, &mut random);
    for _ in 0..20_000 {
        let polygon = random.range(0.0, mesh.polygon_count() as f32 - 1.0) as usize;
        let [x, y, z] = [(); 3].map(|_| random.range(-3.0, 15.0));
        let point = [origin + x, y, z - origin / 4096.0];
        let shape = &mesh.polygons.shapes[polygon];
        let corners: Vec<Point3> =
            (0..shape.count).map(|index| mesh.polygons.corner((shape.first + index) as usize)).collect();
        let closest = mesh.polygons.closest_point(polygon, point);
        if mesh.polygons.contains(polygon, closest[0], closest[2]) && !corners.contains(&closest) {
            continue;
        }
        let ends = corners.iter().zip(corners.iter().cycle().skip(1));
        let on_edges = ends.map(|(a, b)| {
            let edge: Point3 = std::array::from_fn(|axis| b[axis] - a[axis]);
            let along: f32 = (0..3).map(|axis| (point[axis] - a[axis]) * edge[axis]).sum();
            let part = (along / edge.iter().map(|side| side * side).sum::<f32>()).clamp(0.0, 1.0);
            std::array::from_fn(|axis| a[axis] + edge[axis] * part)
        });
        let least = on_edges.map(|end| distance_squared(end, point)).fold(f32::INFINITY, f32::min);
        assert_eq!(distance_squared(closest, point), least, "polygon {polygon} at {point:?}");
    }
}

#[test]
fn links_lead_both_ways_through_the_same_portal() {
    let mesh = terrain(10, &mut Random(23));
    let mut portals: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
    for polygon in 0..mesh.polygon_count() {
        for [left, right] in mesh.neighbours(polygon).filter_map(|link| mesh.portal(link)) {
            assert!([left, right].iter().all(|end| mesh.polygons.contains(polygon, end[0], end[2])));
            let bits = |end: Point3| end.map(f32::to_bits);
            *portals.entry([bits(left), bits(right)]).or_default() += 1;
            *portals.entry([bits(right), bits(left)]).or_default() -= 1;
        }
    }
    assert!(mesh.portal_count() > 100);
    assert_eq!(portals.len(), mesh.portal_count() * 2);
    assert!(portals.values().all(|count| *count == 0));
}

#[test]
fn repeated_paths_need_no_new_memory() {
    let tiles = (0..400).map(|place| (place % 20, place / 20)).filter(|(x, z)| *x != 10 || *z >= 15);
    let polygons: Vec<[Point3; 4]> = tiles
        .map(|(x, z)| (x as f32, z as f32))
        .map(|(x, z)| [[x, 0.0, z], [x + 1.0, 0.0, z], [x + 1.0, 0.0, z + 1.0], [x, 0.0, z + 1.0]])
        .collect();
    let mut mesh = NavMesh::new(&polygons, 0.35, 0.01);
    let (start, goal) = ([0.5, 0.0, 0.5], [19.5, 0.0, 0.5]);
    let mut path = Vec::new();
    assert!(mesh.find_path(start, goal, &mut path));
    let capacities = (mesh.searcher.capacities(), path.capacity());
    for _ in 0..100 {
        assert!(mesh.find_path(start, goal, &mut path));
        assert_eq!((mesh.searcher.capacities(), path.capacity()), capacities);
    }
    for corner in [[10.0, 0.0, 15.0], [11.0, 0.0, 15.0]] {
        assert!(path.iter().any(|point| distance_squared(*point, corner) < 1e-8), "{path:?}");
    }
    assert!(path.iter().all(|point| mesh.polygon_at(*point, 1e-3).is_some()));
}
