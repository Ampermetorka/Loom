use std::collections::{HashMap, HashSet};

use loom_physics::collide::{
    Collide, LocalManifold, LocalPoint, Scratch, TerrainManifold, compute_contact_manifold,
    local_manifold,
};
use loom_physics::heightfield::HeightSamples;
use loom_physics::heightfield_collision::{heightfield_manifold, heightfield_toi, heightfield_toi_sim};
use loom_physics::hull_lanes::{EdgeArcs, HullLanes, TriangleLanes, V3W};
use loom_physics::math::{
    Aabb, F4, LINEAR_SLOP, Quat, SPECULATIVE_DISTANCE, Transform, V3, rotate,
};
use loom_physics::shapes::{
    Edge, Face, GeometryRows, HullBuild, HullBuilder, MAX_POLY_VERTICES, PolyData, Proxy, ShapeKind,
};
use loom_physics::world_types::{BodySim, BodyType, Manifold, ManifoldPoint, SatCache, ShapeData};

struct Random {
    state: u64,
}

impl Random {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next(&mut self) -> f32 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.state >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    fn vector(&mut self, scale: f32) -> V3 {
        V3::new(
            self.range(-scale, scale),
            self.range(-scale, scale),
            self.range(-scale, scale),
        )
    }

    fn unit(&mut self) -> V3 {
        (self.vector(1.0) + V3::new(0.0, 0.001, 0.0)).norm_or_zero()
    }

    fn turn(&mut self) -> Quat {
        let angle = self.range(-3.0, 3.0);
        let axis = self.unit();
        Quat::from_axis_angle(angle, axis)
    }
}

struct GeometryArena {
    polys: Vec<PolyData>,
    verts: Vec<V3>,
    planes: Vec<F4>,
    faces: Vec<Face>,
    face_verts: Vec<i32>,
    edges: Vec<Edge>,
    triangle_face_start: i32,
    triangle_edge_start: i32,
}

impl GeometryArena {
    fn new() -> Self {
        let (t_faces, t_edges) = HullBuilder::triangle_template();
        let mut faces = Vec::new();
        let mut face_verts = Vec::new();
        for f in t_faces {
            faces.push(Face {
                first: face_verts.len() as i32,
                count: f.len() as i32,
            });
            face_verts.extend(f);
        }
        Self {
            polys: Vec::new(),
            verts: Vec::new(),
            planes: Vec::new(),
            faces,
            face_verts,
            edges: t_edges,
            triangle_face_start: 0,
            triangle_edge_start: 0,
        }
    }

    fn rows(&self) -> GeometryRows<'_> {
        GeometryRows {
            verts: &self.verts,
            planes: &self.planes,
            faces: &self.faces,
            face_verts: &self.face_verts,
            edges: &self.edges,
        }
    }

    fn add_poly(&mut self, b: &HullBuild, is_box: bool) -> usize {
        let v_start = self.verts.len() as i32;
        let plane_start = self.planes.len() as i32;
        let face_start = self.faces.len() as i32;
        let e_start = self.edges.len() as i32;
        let first = self.face_verts.len() as i32;
        self.face_verts.extend_from_slice(&b.face_verts);
        self.verts.extend_from_slice(&b.verts);
        self.planes.extend_from_slice(&b.planes);
        for f in &b.faces {
            self.faces.push(Face {
                first: first + f.first,
                count: f.count,
            });
        }
        self.edges.extend_from_slice(&b.edges);
        let mut sum = V3::ZERO;
        for &v in &b.verts {
            sum += v;
        }
        let centroid = sum / (b.verts.len() as f32);
        let mut interior_radius = f32::INFINITY;
        for &plane in &b.planes {
            let d = plane.0[3] - centroid.dot(plane.xyz());
            interior_radius = interior_radius.min(d);
        }
        let idx = self.polys.len();
        self.polys.push(PolyData {
            v_start,
            v_count: b.verts.len() as i32,
            plane_start,
            f_count: b.faces.len() as i32,
            face_start,
            e_start,
            e_count: b.edges.len() as i32,
            flat: false,
            is_box,
            center_and_radius: F4::from_v3(centroid, interior_radius),
        });
        idx
    }

    fn add_triangle(&mut self, a: V3, b: V3, c: V3) -> usize {
        let n = (b - a).cross(c - a).normalize();
        let front = F4::from_v3(n, n.dot(a));
        let v_start = self.verts.len() as i32;
        self.verts.push(a);
        self.verts.push(b);
        self.verts.push(c);
        let plane_start = self.planes.len() as i32;
        self.planes.push(front);
        self.planes.push(-front);
        let centroid = (a + b + c) / 3.0;
        let idx = self.polys.len();
        self.polys.push(PolyData {
            v_start,
            v_count: 3,
            plane_start,
            f_count: 2,
            face_start: self.triangle_face_start,
            e_start: self.triangle_edge_start,
            e_count: 3,
            flat: true,
            is_box: false,
            center_and_radius: F4::from_v3(centroid, 0.0),
        });
        idx
    }
}

fn make_shape(kind: ShapeKind, poly: i32, radius: f32, half_height: f32) -> ShapeData {
    ShapeData {
        body: 0,
        next: -1,
        kind,
        flags: 1,
        tree: 1,
        poly,
        radius,
        half_height,
        local: Transform::IDENTITY,
        density: 1.0,
        friction: 0.6,
        restitution: 0.0,
        category: 1,
        mask: u32::MAX,
        proxy: -1,
        fat: Aabb::ZERO,
        world_transform: Transform::IDENTITY,
        tight: Aabb::ZERO,
        user_data: 0,
    }
}

fn span(axis: V3, points: &[V3]) -> (f32, f32) {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for &p in points {
        let h = axis.dot(p);
        lo = lo.min(h);
        hi = hi.max(h);
    }
    (lo, hi)
}

fn gap_points(axis: V3, a: &[V3], b: &[V3]) -> f32 {
    let (_, a_hi) = span(axis, a);
    let (b_lo, _) = span(axis, b);
    b_lo - a_hi
}

fn rocks(random: &mut Random, counts: &[usize], offset: V3) -> Vec<HullBuild> {
    let mut out = vec![HullBuilder::from_box(V3::new(0.4, 0.3, 0.5))];
    for &count in counts {
        let pts: Vec<V3> = (0..count).map(|_| offset + random.unit() * 0.6).collect();
        out.push(HullBuilder::hull(&pts).expect("valid hull"));
    }
    out
}

fn crossings(a: &HullBuild, b: &HullBuild, xf: Transform) -> Vec<V3> {
    let na: Vec<V3> = a.planes.iter().map(|p| p.xyz()).collect();
    let nb: Vec<V3> = b.planes.iter().map(|p| -rotate(xf.q, p.xyz())).collect();
    let mut out = Vec::new();
    for e in &a.edges {
        for f in &b.edges {
            let n = na[e.f1 as usize];
            let o = na[e.f2 as usize];
            let c = nb[f.f1 as usize];
            let d = nb[f.f2 as usize];
            let along = o.cross(n);
            let across = d.cross(c);
            let start = c.dot(along);
            let end = d.dot(along);
            let left = n.dot(across);
            let right = o.dot(across);
            if start * end < 0.0 && left * right < 0.0 && start * right > 0.0 {
                let da = a.verts[e.v2 as usize] - a.verts[e.v1 as usize];
                let db = rotate(xf.q, b.verts[f.v2 as usize] - b.verts[f.v1 as usize]);
                let axis = da.cross(db).norm_or_zero();
                out.push(if axis.dot(n + o) < 0.0 { -axis } else { axis });
            }
        }
    }
    out
}

fn edge_axes(a: &HullBuild, b: &[V3], edges: &[Edge]) -> Vec<V3> {
    let mut out = Vec::new();
    for e in &a.edges {
        for f in edges {
            let da = a.verts[e.v2 as usize] - a.verts[e.v1 as usize];
            let db = b[f.v2 as usize] - b[f.v1 as usize];
            let axis = da.cross(db);
            if axis.len() >= 1e-3 * da.len() * db.len() {
                let n = axis.norm_or_zero();
                out.push(n);
                out.push(-n);
            }
        }
    }
    out
}

fn cube_corners() -> Vec<V3> {
    let mut out = Vec::new();
    for x in [-1.0f32, 1.0] {
        for y in [-1.0f32, 1.0] {
            for z in [-1.0f32, 1.0] {
                out.push(V3::new(x, y, z));
            }
        }
    }
    out
}

#[test]
fn points_inside_a_face_do_not_notch_the_hull() {
    let inner = [
        vec![V3::new(0.0, 1.0, 0.0)],
        vec![V3::new(0.3, -1.0, 0.2)],
        vec![V3::new(1.0, 0.5, 0.5)],
        vec![
            V3::new(0.0, 1.0, 0.0),
            V3::new(0.5, 1.0, 0.5),
            V3::new(-0.4, 1.0, 0.1),
            V3::new(0.3, -1.0, 0.2),
            V3::new(-1.0, 0.0, 0.0),
            V3::new(0.2, -0.6, 1.0),
        ],
    ];
    let corners = cube_corners();
    for points in &inner {
        let mut first = points.clone();
        first.extend_from_slice(&corners);
        let mut second = corners.clone();
        second.extend_from_slice(points);
        for input in [first, second] {
            let hull = HullBuilder::hull(&input).expect("hull");
            assert_eq!(hull.verts.len(), 8);
            let counts: Vec<i32> = hull.faces.iter().map(|f| f.count).collect();
            assert_eq!(counts, vec![4, 4, 4, 4, 4, 4]);
            assert_eq!(hull.edges.len(), 12);
            let mass = HullBuilder::mass_build(&hull, 1.0);
            assert!((mass.mass - 8.0).abs() < 1e-3);
            assert!(mass.center.len() < 1e-3);
        }
    }
}

#[test]
fn a_point_inside_a_triangular_face_is_dropped() {
    let hull = HullBuilder::hull(&[
        V3::new(0.25, 0.0, 0.25),
        V3::new(0.0, 0.0, 0.0),
        V3::new(1.0, 0.0, 0.0),
        V3::new(0.0, 1.0, 0.0),
        V3::new(0.0, 0.0, 1.0),
    ])
    .expect("hull");
    assert_eq!(hull.verts.len(), 4);
    assert_eq!(hull.edges.len(), 6);
    assert!((HullBuilder::mass_build(&hull, 6.0).mass - 1.0).abs() < 1e-3);
}

#[test]
fn a_hull_over_the_rim_of_a_box_touches_it() {
    let past_the_rim = [
        V3::new(0.2, 0.0, -0.3),
        V3::new(0.2, 0.2, -0.3),
        V3::new(-0.1, 0.0, -0.1),
        V3::new(-0.1, -0.1, 0.3),
    ];
    let on_the_top = [
        V3::new(0.1, 0.2, 0.2),
        V3::new(-0.1, 0.2, 0.3),
        V3::new(-0.3, -0.1, -0.2),
        V3::new(-0.1, 0.0, 0.1),
    ];
    let mut scratch = Scratch::new();
    for (points, place) in [
        (past_the_rim, V3::new(0.5, 0.5, -0.5)),
        (on_the_top, V3::new(0.4, 0.5, -0.2)),
    ] {
        let mut arena = GeometryArena::new();
        let floor = arena.add_poly(&HullBuilder::from_box(V3::splat(0.5)), true);
        let hull = arena.add_poly(&HullBuilder::hull(&points).expect("hull"), false);
        let mut cache = SatCache::default();
        let manifold = Collide::polys(
            &arena.polys[floor],
            &arena.polys[hull],
            arena.rows(),
            Transform::new(place, Quat::IDENTITY),
            &mut scratch,
            &mut cache,
            false,
        );
        assert!(manifold.count > 0);
        assert!(manifold.lowest() < 0.0);
    }
}

#[test]
fn a_contact_with_a_floor_holds_the_lowest_corner() {
    let mut random = Random::new(7);
    let mut scratch = Scratch::new();
    for start in 0..400 {
        let mut arena = GeometryArena::new();
        let floor = arena.add_poly(&HullBuilder::from_box(V3::new(20.0, 0.5, 20.0)), true);
        let points: Vec<V3> = (0..6).map(|_| random.vector(1.0) * 0.4).collect();
        let turn = Quat::from_axis_angle(random.range(-3.0, 3.0), random.vector(1.0).norm_or_zero());
        let Some(build) = HullBuilder::hull(&points) else {
            continue;
        };
        let hull = arena.add_poly(&build, false);
        let low = points
            .iter()
            .map(|&p| turn.act(p).y)
            .fold(f32::INFINITY, f32::min);
        let mut cache = SatCache::default();
        for _ in 0..2 {
            let contact = Collide::polys(
                &arena.polys[floor],
                &arena.polys[hull],
                arena.rows(),
                Transform::new(V3::new(0.0, 0.4 - low, 0.0), turn),
                &mut scratch,
                &mut cache,
                false,
            );
            assert!(
                (contact.lowest() - (-0.1)).abs() <= LINEAR_SLOP + 1e-4,
                "start {start}: lowest={}",
                contact.lowest()
            );
        }
    }
}

#[test]
fn lanes_measure_every_vertex() {
    let mut random = Random::new(0x5EED);
    for count in 3..=MAX_POLY_VERTICES {
        let points: Vec<V3> = (0..count).map(|_| random.vector(2.0)).collect();
        let xf = Transform::new(random.vector(3.0), random.turn());
        let mut fixed = HullLanes::new();
        let mut moved = HullLanes::new();
        let mut out = vec![V3::ZERO; MAX_POLY_VERTICES];
        fixed.load(&points);
        moved.load_transformed(&points, xf, &mut out);
        let there: Vec<V3> = points.iter().map(|&p| xf.apply(p)).collect();
        for (a, b) in there.iter().zip(out.iter()) {
            assert!((*a - *b).len() < 1e-5);
        }
        let mut axes: Vec<V3> = points.iter().map(|&p| p.norm_or_zero()).collect();
        axes.extend(points.iter().map(|&p| -p.norm_or_zero()));
        for axis in axes {
            let here = span(axis, &points);
            let away = span(axis, &there);
            let measured = fixed.interval(axis);
            assert!((measured.0 - here.0).abs() <= 1e-5);
            assert!((measured.1 - here.1).abs() <= 1e-5);
            assert!((fixed.lowest(axis) - here.0).abs() <= 1e-5);
            assert!((moved.lowest(axis) - away.0).abs() <= 1e-5);
            assert!((HullLanes::lowest_verts(&points, axis) - here.0).abs() <= 1e-5);
            assert!((HullLanes::lowest_verts_transformed(&points, xf, axis) - away.0).abs() <= 1e-5);
            assert!((axis.dot(fixed.corner(axis, measured.1)) - here.1).abs() <= 1e-5);
            let middle = (here.0 + here.1) * 0.5;
            assert_eq!(fixed.sides(axis, middle, 1e-3), (true, true));
            assert_eq!(fixed.sides(axis, here.1, 1e-3), (false, true));
            assert_eq!(fixed.sides(axis, here.0, 1e-3), (true, false));
        }
        let axis = random.unit();
        let bounds = fixed.bounds(xf, axis);
        let away = span(axis, &there);
        assert!((bounds.2 - away.0).abs() <= 1e-5);
        assert!((bounds.3 - away.1).abs() <= 1e-5);
        let lo = there.iter().copied().fold(there[0], V3::min);
        let hi = there.iter().copied().fold(there[0], V3::max);
        assert!((bounds.0 - lo).len() < 1e-5);
        assert!((bounds.1 - hi).len() < 1e-5);
    }
}

#[test]
fn hull_pairs_touch_along_their_widest_gap() {
    let mut random = Random::new(0x5EED);
    let counts: Vec<usize> = (4..=20).collect();
    let hulls = rocks(&mut random, &counts, V3::ZERO);
    let mut arena = GeometryArena::new();
    let polys: Vec<usize> = hulls
        .iter()
        .enumerate()
        .map(|(i, h)| arena.add_poly(h, i == 0))
        .collect();
    let mut scratch = Scratch::new();
    let mut kinds: HashMap<u8, usize> = HashMap::new();
    for _ in 0..1500 {
        let i = (random.range(0.0, hulls.len() as f32) as usize) % hulls.len();
        let j = (random.range(0.0, hulls.len() as f32) as usize) % hulls.len();
        let a = &hulls[i];
        let b = &hulls[j];
        let xf = Transform::new(random.unit() * random.range(0.5, 1.2), random.turn());
        let there: Vec<V3> = b.verts.iter().map(|&v| xf.apply(v)).collect();
        let mut axes: Vec<V3> = a.planes.iter().map(|p| p.xyz()).collect();
        axes.extend(b.planes.iter().map(|p| -rotate(xf.q, p.xyz())));
        axes.extend(crossings(a, b, xf));
        let widest = axes
            .iter()
            .map(|&ax| gap_points(ax, &a.verts, &there))
            .fold(f32::NEG_INFINITY, f32::max);
        let mut cache = SatCache::default();
        let manifold = Collide::polys(
            &arena.polys[polys[i]],
            &arena.polys[polys[j]],
            arena.rows(),
            xf,
            &mut scratch,
            &mut cache,
            false,
        );
        if widest > SPECULATIVE_DISTANCE + 1e-4 {
            assert_eq!(manifold.count, 0);
        }
        if widest > SPECULATIVE_DISTANCE - 1e-4 || manifold.count == 0 {
            continue;
        }
        *kinds.entry(cache.feature).or_insert(0) += 1;
        let g = gap_points(manifold.normal, &a.verts, &there);
        assert!(
            (g - widest).abs() <= 0.001 + 0.05 * widest.abs(),
            "g={g}, widest={widest}"
        );
    }
    for kind in 1..=3u8 {
        assert!(*kinds.get(&kind).unwrap_or(&0) > 50, "kind {kind}");
    }
}

fn ring(corners: usize, radius: f32, tip: f32) -> Vec<V3> {
    (0..corners * 2)
        .map(|i| {
            let angle = (i / 2) as f32 / corners as f32 * 2.0 * core::f32::consts::PI;
            let (radius, y) = [(radius, -0.4), (tip, 0.4)][i % 2];
            V3::new(angle.cos() * radius, y, angle.sin() * radius)
        })
        .collect()
}

fn widest_face(planes: &[F4], verts: &[V3]) -> (f32, usize) {
    let mut lanes = HullLanes::new();
    lanes.load(verts);
    let mut widest = (f32::NEG_INFINITY, 0);
    for (f, plane) in planes.iter().enumerate() {
        let gap = lanes.lowest(plane.xyz()) - plane.0[3];
        if gap > widest.0 {
            widest = (gap, f);
        }
    }
    widest
}

fn widest_edges(a: &PolyData, b: &PolyData, rows: GeometryRows<'_>, xf: Transform) -> [i16; 3] {
    let (a, b) = (rows.view(a), rows.view(b));
    let mut moved = vec![V3::ZERO; MAX_POLY_VERTICES];
    let mut lanes = [HullLanes::new(), HullLanes::new()];
    lanes[0].load(a.verts);
    lanes[1].load_transformed(b.verts, xf, &mut moved);
    let bv = &moved[..b.v_count];
    let bp: Vec<F4> = b
        .planes
        .iter()
        .map(|&p| Collide::transform_plane(p, xf))
        .collect();
    let face_a = widest_face(a.planes, bv);
    if face_a.0 > SPECULATIVE_DISTANCE {
        return [1, face_a.1 as i16, 0];
    }
    let face_b = widest_face(&bp, a.verts);
    if face_b.0 > SPECULATIVE_DISTANCE {
        return [2, face_b.1 as i16, 0];
    }
    let arc = |start: V3, end: V3| EdgeArcs {
        start: V3W::splat_v3(start),
        end: V3W::splat_v3(end),
        cross: V3W::splat_v3(end.cross(start)),
    };
    let face_sep = face_a.0.max(face_b.0);
    let mut best = face_sep;
    let mut found = [3, -1, -1];
    'pairs: for (i, ea) in a.edges.iter().enumerate() {
        let one = arc(
            a.planes[ea.f1 as usize].xyz(),
            a.planes[ea.f2 as usize].xyz(),
        );
        let pa = a.verts[ea.v1 as usize];
        let da = a.verts[ea.v2 as usize] - pa;
        for (j, eb) in b.edges.iter().enumerate() {
            let two = arc(-bp[eb.f1 as usize].xyz(), -bp[eb.f2 as usize].xyz());
            let pb = bv[eb.v1 as usize];
            let db = bv[eb.v2 as usize] - pb;
            let mut axis = da.cross(db);
            let l = axis.len();
            if !(one.apart(two).0[0] < 0.0) || l < 1e-5 * da.len() * db.len() + 1e-9 {
                continue;
            }
            axis /= l;
            if axis.dot(pa - a.centroid) < 0.0 {
                axis = -axis;
            }
            if axis.dot(pb - pa) > best && lanes[0].gap(&lanes[1], axis) > best {
                best = lanes[0].gap(&lanes[1], axis);
                found = [3, i as i16, j as i16];
                if best > SPECULATIVE_DISTANCE {
                    break 'pairs;
                }
            }
        }
    }
    let tol = 0.1 * LINEAR_SLOP;
    let is_edge = best > face_sep + tol && best > 1.05 * face_sep + tol;
    if found[1] >= 0 && (best > SPECULATIVE_DISTANCE || is_edge) {
        found
    } else if face_b.0 > face_a.0 + tol && face_b.0 > 1.02 * face_a.0 + tol {
        [2, face_b.1 as i16, 0]
    } else {
        [1, face_a.1 as i16, 0]
    }
}

#[test]
fn hull_pairs_take_the_features_of_a_plain_search() {
    let mut random = Random::new(0x4d61);
    let ball: Vec<V3> = (0..64).map(|_| random.unit() * 0.5).collect();
    let builds: Vec<HullBuild> = [
        ring(16, 0.4, 0.4),
        ring(3, 0.5, 0.2),
        ring(30, 0.45, 0.45),
        ball,
        (0..12).map(|_| random.vector(0.5)).collect(),
        (0..24).map(|_| random.vector(0.5)).collect(),
    ]
    .iter()
    .map(|points| HullBuilder::hull(points).unwrap())
    .chain([
        HullBuilder::from_box(V3::new(0.4, 0.3, 0.5)),
        HullBuilder::from_box(V3::new(3.0, 0.05, 2.0)),
    ])
    .collect();
    let mut arena = GeometryArena::new();
    for build in &builds {
        arena.add_poly(build, false);
    }
    assert!(builds.iter().any(|build| build.edges.len() > 64));
    let mut scratch = Scratch::new();
    let mut seen = [0; 4];
    for round in 0..3000 {
        let a = arena.polys[round % builds.len()];
        let b = arena.polys[(round / builds.len()) % builds.len()];
        let mut xf = Transform::new(random.vector(0.7), random.turn());
        match round % 4 {
            0 => xf.q = Quat::IDENTITY,
            1 => xf.q = Quat::from_axis_angle(random.range(-1e-4, 1e-4), random.unit()),
            _ => {}
        }
        if round % 3 == 0 {
            xf.p = V3::new(0.0, xf.p.y, 0.0);
        }
        let mut cache = SatCache::default();
        Collide::polys(&a, &b, arena.rows(), xf, &mut scratch, &mut cache, false);
        let taken = [cache.feature as i16, cache.index_a, cache.index_b];
        let expected = widest_edges(&a, &b, arena.rows(), xf);
        assert_eq!(taken, expected, "pair {round}");
        seen[expected[0] as usize] += 1;
    }
    assert!(seen[1..].iter().all(|&count| count > 100), "{seen:?}");
}

#[test]
fn triangle_edges_find_the_widest_gap_of_every_pair() {
    let mut random = Random::new(0x5EED);
    let sides = [
        Edge {
            v1: 0,
            v2: 1,
            f1: 0,
            f2: 1,
        },
        Edge {
            v1: 1,
            v2: 2,
            f1: 0,
            f2: 1,
        },
        Edge {
            v1: 2,
            v2: 0,
            f1: 0,
            f2: 1,
        },
    ];
    let hulls = rocks(&mut random, &[4, 5, 9, 20], V3::ZERO);
    let mut arena = GeometryArena::new();
    let polys: Vec<usize> = hulls
        .iter()
        .enumerate()
        .map(|(i, h)| arena.add_poly(h, i == 0))
        .collect();
    let mut scratch = Scratch::new();
    let mut found = 0usize;
    for (hull, &poly_idx) in hulls.iter().zip(polys.iter()) {
        let data = arena.polys[poly_idx];
        scratch.load(&data, arena.rows());
        for _ in 0..400 {
            let at = random.unit() * random.range(0.3, 0.8);
            let triangle = [
                at + random.vector(0.7),
                at + random.vector(0.7),
                at + random.vector(0.7),
            ];
            let widest = edge_axes(hull, &triangle, &sides)
                .iter()
                .map(|&ax| gap_points(ax, &hull.verts, &triangle))
                .fold(f32::NEG_INFINITY, f32::max);
            let faces = widest - random.range(0.01, 0.1);
            let center = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            let tri_lanes = TriangleLanes::new(triangle[0], triangle[1], triangle[2]);
            let (sep, axis, edge_i, side_j) = Collide::triangle_edges(
                triangle[0],
                triangle[1],
                triangle[2],
                center,
                &data,
                faces,
                &tri_lanes,
                &scratch.sweep,
            );
            if widest > SPECULATIVE_DISTANCE {
                assert!(sep > SPECULATIVE_DISTANCE);
            } else {
                found += 1;
                assert!((sep - widest).abs() <= 1e-4);
            }
            assert!((gap_points(axis, &hull.verts, &triangle) - sep).abs() <= 1e-4);
            if edge_i < 0 {
                continue;
            }
            let sj = side_j as usize;
            let ei = edge_i as usize;
            assert!(
                axis.dot((triangle[(sj + 1) % 3] - triangle[sj]).norm_or_zero())
                    .abs()
                    < 1e-3
            );
            let he = hull.edges[ei];
            assert!(
                axis.dot((hull.verts[he.v2 as usize] - hull.verts[he.v1 as usize]).norm_or_zero())
                    .abs()
                    < 1e-3
            );
        }
    }
    assert!(found > 200);
}

#[test]
fn the_axis_of_the_last_step_only_ends_pairs_that_stay_apart() {
    let mut random = Random::new(0x5EED);
    let shift = V3::new(3.0, -2.0, 1.0);
    let hulls = rocks(&mut random, &[4, 7, 10, 17], shift);
    let mut arena = GeometryArena::new();
    let triangle = arena.add_triangle(
        V3::new(-0.7, 0.0, -0.4),
        V3::new(0.1, 0.2, 0.8),
        V3::new(0.8, -0.1, -0.3),
    );
    let polys: Vec<usize> = hulls
        .iter()
        .enumerate()
        .map(|(i, h)| arena.add_poly(h, i == 0))
        .collect();
    let mut targets = polys.clone();
    targets.push(triangle);
    let mut scratch = Scratch::new();
    let mut apart: HashMap<u8, usize> = HashMap::new();
    let mut met: HashMap<u8, usize> = HashMap::new();
    for step in 0..6000 {
        let a = arena.polys[polys[step % polys.len()]];
        let b = arena.polys[targets[(random.range(0.0, targets.len() as f32) as usize) % targets.len()]];
        let q = random.turn();
        let xf = Transform::new(
            a.centroid() - rotate(q, b.centroid()) + random.unit() * random.range(0.5, 1.2),
            q,
        );
        let mut cache = SatCache::default();
        if Collide::polys(&a, &b, arena.rows(), xf, &mut scratch, &mut cache, false).count != 0 {
            continue;
        }
        let kind = cache.feature;
        let turned = xf.q * Quat::from_axis_angle(0.1, random.unit());
        let next = Transform::new(
            a.centroid() - rotate(turned, b.centroid())
                + (xf.apply(b.centroid()) - a.centroid()) * random.range(0.6, 1.1),
            turned,
        );
        let mut fresh = SatCache::default();
        let again = Collide::polys(&a, &b, arena.rows(), next, &mut scratch, &mut cache, false);
        let first = Collide::polys(&a, &b, arena.rows(), next, &mut scratch, &mut fresh, false);
        assert_eq!(again.count, first.count);
        assert_eq!(again.normal, first.normal);
        for k in 0..again.count.min(first.count) {
            assert_eq!(again.point(k).p, first.point(k).p);
        }
        if first.count == 0 {
            *apart.entry(kind).or_insert(0) += 1;
        } else {
            *met.entry(kind).or_insert(0) += 1;
        }
    }
    for kind in 1..=3u8 {
        assert!(*apart.get(&kind).unwrap_or(&0) > 50, "apart kind {kind}");
        assert!(*met.get(&kind).unwrap_or(&0) > 20, "met kind {kind}");
    }
}

fn check_crates(
    random: &mut Random,
    ground: V3,
    crate_half: V3,
    steps: usize,
    starts: usize,
    mut start: impl FnMut(&mut Random) -> (Quat, V3),
) -> usize {
    let floor = HullBuilder::from_box(ground);
    let box_hull = HullBuilder::from_box(crate_half);
    let mut arena = GeometryArena::new();
    let p_floor = arena.add_poly(&floor, true);
    let p_box = arena.add_poly(&box_hull, true);
    let mut scratch = Scratch::new();
    let mut met = 0usize;
    for k in 0..starts {
        let (turn, spin) = start(random);
        let lowest = box_hull
            .verts
            .iter()
            .map(|&v| rotate(turn, v).y)
            .fold(f32::INFINITY, f32::min);
        let velocity = random.vector(3.0);
        let pace: f32 = if k % 2 == 0 { 60.0 } else { 600.0 };
        let mut q = turn;
        let mut cache = SatCache::default();
        let mut p = V3::new(
            ground.x - random.range(-0.1, 0.3),
            ground.y - lowest + random.range(-0.01, 0.05),
            random.range(-1.0, 1.0) * ground.z,
        );
        for step in 0..steps {
            let xf = Transform::new(p, q);
            let there: Vec<V3> = box_hull.verts.iter().map(|&v| xf.apply(v)).collect();
            let mut axes: Vec<V3> = floor.planes.iter().map(|pl| pl.xyz()).collect();
            axes.extend(box_hull.planes.iter().map(|pl| -rotate(q, pl.xyz())));
            axes.extend(crossings(&floor, &box_hull, xf));
            let widest = axes
                .iter()
                .map(|&ax| gap_points(ax, &floor.verts, &there))
                .fold(f32::NEG_INFINITY, f32::max);
            let manifold = Collide::polys(
                &arena.polys[p_floor],
                &arena.polys[p_box],
                arena.rows(),
                xf,
                &mut scratch,
                &mut cache,
                false,
            );
            if manifold.count == 0 {
                assert!(widest > -1e-3, "start {k}, step {step}, widest={widest}");
            } else if cache.feature == 3 {
                met += 1;
                let edge_a = floor.edges[cache.index_a as usize];
                let edge_b = box_hull.edges[cache.index_b as usize];
                let lhs = manifold
                    .normal
                    .dot(there[edge_b.v1 as usize] - floor.verts[edge_a.v1 as usize]);
                let rhs = gap_points(manifold.normal, &floor.verts, &there);
                assert!(
                    (lhs - rhs).abs() <= 1e-4,
                    "start {k}, step {step}, lhs={lhs}, rhs={rhs}"
                );
            }
            q = (Quat::from_axis_angle(spin.len() / pace, spin.norm_or_zero()) * q).normalize();
            p += velocity / pace;
        }
    }
    met
}

#[test]
fn edges_only_separate_hulls_that_are_apart() {
    let mut random = Random::new(0x5EED);
    let _ = check_crates(
        &mut random,
        V3::new(50.0, 0.5, 50.0),
        V3::splat(0.2),
        1,
        4000,
        |r| {
            let q = Quat::from_axis_angle(r.range(-1e-4, 1e-4), V3::new(0.0, 1.0, 0.0))
                * Quat::from_axis_angle(r.range(-3.0, 3.0), V3::new(1.0, 0.0, 0.0));
            (q, r.unit())
        },
    );
}

#[test]
fn the_edges_of_the_last_step_only_separate_hulls_that_stay_apart() {
    let mut random = Random::new(0x5EED);
    let met = check_crates(
        &mut random,
        V3::splat(0.5),
        V3::splat(0.2),
        12,
        1000,
        |r| (r.turn(), r.vector(6.0)),
    );
    assert!(met > 1000);
}

#[test]
fn the_edges_of_the_last_step_dont_measure_rounding() {
    let poses: [(f32, V3, Quat, V3, Quat); 9] = [
        (
            50.0,
            V3::new(50.131588, 0.77554387, -2.090828),
            Quat::new(5.4002967e-06, -4.856371e-07, 0.17738299, 0.98414195),
            V3::new(50.120117, 0.727734, -2.1218956),
            Quat::new(5.40065e-06, -4.81689e-07, 0.17810239, 0.98401195),
        ),
        (
            50.0,
            V3::new(50.11943, 0.7778694, -24.888695),
            Quat::new(-5.9688105e-06, -9.321007e-07, 0.1980671, 0.9801885),
            V3::new(50.097775, 0.7558537, -24.873072),
            Quat::new(-5.9624067e-06, -9.72225e-07, 0.20465524, 0.97883415),
        ),
        (
            50.0,
            V3::new(50.108334, 0.7851061, 26.159727),
            Quat::new(-3.0960352e-06, -4.141185e-06, -0.5398919, 0.84173435),
            V3::new(50.07675, 0.71518767, 26.150087),
            Quat::new(-3.2254375e-06, -4.0412137e-06, -0.56623876, 0.82424134),
        ),
        (
            200.0,
            V3::new(200.14725, 0.74630463, 142.95222),
            Quat::new(-3.7017767e-06, -5.5665103e-05, -0.9917122, 0.12847953),
            V3::new(200.13504, 0.73081505, 142.9543),
            Quat::new(-3.6723268e-06, -5.5667053e-05, -0.9916441, 0.12900415),
        ),
        (
            200.0,
            V3::new(200.15213, 0.74290216, -183.35219),
            Quat::new(6.188788e-05, -2.5471643e-06, 0.11567535, 0.9932871),
            V3::new(200.14159, 0.7306537, -183.34949),
            Quat::new(6.188486e-05, -2.61956e-06, 0.11451331, 0.9934217),
        ),
        (
            500.0,
            V3::new(500.23755, 0.6576684, 67.27914),
            Quat::new(-5.7588113e-05, 4.899585e-06, -0.9946934, -0.102884196),
            V3::new(500.2247, 0.6499408, 67.279625),
            Quat::new(-5.7608486e-05, 4.6539412e-06, -0.99512315, -0.098641135),
        ),
        (
            200.0,
            V3::new(200.26736, 0.61026585, -59.124844),
            Quat::new(2.5584266e-05, -3.4356017e-06, -0.97865784, -0.20549667),
            V3::new(200.25742, 0.60077107, -59.12129),
            Quat::new(2.5583438e-05, -3.441766e-06, -0.9786083, -0.20573246),
        ),
        (
            500.0,
            V3::new(500.0634, 0.77788913, 245.90926),
            Quat::new(-7.220854e-05, -0.00010857934, -0.47660792, 0.87911594),
            V3::new(500.04843, 0.7718888, 245.90866),
            Quat::new(-7.230661e-05, -0.00010851407, -0.47740203, 0.87868506),
        ),
        (
            500.0,
            V3::new(500.0654, 0.7829946, 66.97558),
            Quat::new(2.2973332e-05, -0.0001137964, -0.95908266, 0.2831262),
            V3::new(500.05438, 0.77292114, 66.97693),
            Quat::new(2.3131774e-05, -0.0001137643, -0.9586875, 0.28446147),
        ),
    ];
    for (k, &(side, p, q, next_p, next_q)) in poses.iter().enumerate() {
        let floor = HullBuilder::from_box(V3::new(side, 0.5, side));
        let box_hull = HullBuilder::from_box(V3::splat(0.2));
        let mut arena = GeometryArena::new();
        let p_floor = arena.add_poly(&floor, true);
        let p_box = arena.add_poly(&box_hull, true);
        let mut scratch = Scratch::new();
        let mut cache = SatCache::default();
        let _ = Collide::polys(
            &arena.polys[p_floor],
            &arena.polys[p_box],
            arena.rows(),
            Transform::new(p, q),
            &mut scratch,
            &mut cache,
            false,
        );
        assert_eq!(cache.feature, 3, "pose {k}");
        let xf = Transform::new(next_p, next_q);
        let there: Vec<V3> = box_hull.verts.iter().map(|&v| xf.apply(v)).collect();
        let mut axes: Vec<V3> = floor.planes.iter().map(|pl| pl.xyz()).collect();
        axes.extend(box_hull.planes.iter().map(|pl| -rotate(xf.q, pl.xyz())));
        axes.extend(crossings(&floor, &box_hull, xf));
        let widest = axes
            .iter()
            .map(|&ax| gap_points(ax, &floor.verts, &there))
            .fold(f32::NEG_INFINITY, f32::max);
        let manifold = Collide::polys(
            &arena.polys[p_floor],
            &arena.polys[p_box],
            arena.rows(),
            xf,
            &mut scratch,
            &mut cache,
            false,
        );
        let deepest = manifold.lowest();
        assert!(
            (deepest - widest).abs() <= 0.01,
            "pose {k}: deepest={deepest}, widest={widest}"
        );
    }
}

#[test]
fn capsules_touch_hulls_along_their_widest_gap() {
    let mut random = Random::new(0x5EED);
    let hulls = rocks(&mut random, &[4, 7, 10, 17], V3::ZERO);
    let mut arena = GeometryArena::new();
    let polys: Vec<usize> = hulls
        .iter()
        .enumerate()
        .map(|(i, h)| arena.add_poly(h, i == 0))
        .collect();
    let radius: f32 = 0.1;
    let mut scratch = Scratch::new();
    let mut deep = 0usize;
    let mut near = 0usize;
    for step in 0..4000 {
        let k = step % hulls.len();
        let xf = Transform::new(random.unit() * random.range(0.0, 1.0), random.turn());
        let there: Vec<V3> = hulls[k].verts.iter().map(|&v| xf.apply(v)).collect();
        let half = random.vector(0.4);
        let mut axes: Vec<V3> = hulls[k]
            .planes
            .iter()
            .map(|p| -rotate(xf.q, p.xyz()))
            .collect();
        for e in &hulls[k].edges {
            let mut axis = half
                .cross(there[e.v2 as usize] - there[e.v1 as usize])
                .norm_or_zero();
            if axis.dot(there[e.v1 as usize]) < 0.0 {
                axis = -axis;
            }
            axes.push(axis);
        }
        let seg = [half, -half];
        let widest = axes
            .iter()
            .map(|&ax| gap_points(ax, &seg, &there))
            .fold(f32::NEG_INFINITY, f32::max);
        let manifold = Collide::segment_poly(
            half,
            -half,
            radius,
            arena.rows().view(&arena.polys[polys[k]]),
            xf,
            &mut scratch,
            false,
        );
        if widest - radius > SPECULATIVE_DISTANCE + 1e-4 {
            assert_eq!(manifold.count, 0);
        }
        if manifold.count == 0 {
            continue;
        }
        let reach = gap_points(manifold.normal, &seg, &there);
        for i in 0..manifold.count {
            assert!(manifold.point(i).separation > reach - radius - 1e-4);
        }
        if widest > 0.0 {
            near += 1;
            continue;
        }
        deep += 1;
        assert!((reach - widest).abs() <= 1e-3);
    }
    assert!(near > 200);
    assert!(deep > 200);
}

#[test]
fn terrain_keeps_the_deepest_of_many_points() {
    let mut random = Random::new(0x5EED);
    for _ in 0..50 {
        let mut terrain = TerrainManifold::new();
        let mut points = Scratch::new().terrain_points;
        let mut deepest = f32::INFINITY;
        for key in 0..40u32 {
            let mut one = LocalManifold::default();
            one.normal = V3::new(0.0, -1.0, 0.0);
            for i in 0..3u32 {
                let separation = random.range(-1.0, 0.0);
                deepest = deepest.min(separation);
                one.add(random.vector(5.0), separation, i);
            }
            terrain.add(&one, key, false, &mut points);
        }
        assert_eq!(terrain.deepest, deepest);
        assert!((0..terrain.count).any(|i| points[i].sep == deepest));
        assert!(terrain.count <= 32);
    }
}

#[test]
fn hull_holds_all_its_points() {
    let mut random = Random::new(0x5EED);
    for count in [4, 5, 9, 23, MAX_POLY_VERTICES] {
        let points: Vec<V3> = (0..count)
            .map(|_| random.unit() * V3::new(1.0, 0.5, 2.0))
            .collect();
        let hull = HullBuilder::hull(&points).expect("hull");
        assert_eq!(hull.verts.len() + hull.faces.len(), hull.edges.len() + 2);
        for plane in &hull.planes {
            for &p in &points {
                assert!(plane.xyz().dot(p) - plane.0[3] < 1e-3);
            }
        }
    }
}

#[test]
fn box_sat_uses_the_first_edge_of_each_parallel_family() {
    let box_hull = HullBuilder::from_box(V3::new(2.0, 3.0, 4.0));
    let mut seen: HashSet<[u32; 3]> = HashSet::new();
    let mut representatives = Vec::new();
    for (i, e) in box_hull.edges.iter().enumerate() {
        let d = (box_hull.verts[e.v2 as usize] - box_hull.verts[e.v1 as usize]).abs();
        let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
        if seen.insert(key) {
            representatives.push(i);
        }
    }
    assert_eq!(representatives, HullBuilder::BOX_EDGE_DIRECTIONS.to_vec());
}

#[test]
fn rotated_convex_hull_uses_expected_edge_contact() {
    let mut arena = GeometryArena::new();
    let box_idx = arena.add_poly(&HullBuilder::from_box(V3::new(0.35, 0.45, 0.25)), true);
    let hull_build = HullBuilder::hull(&[
        V3::new(-0.4, -0.2, -0.2),
        V3::new(0.6, -0.2, -0.2),
        V3::new(0.0, 0.6, 0.0),
        V3::new(0.0, -0.2, 0.55),
    ])
    .expect("hull");
    let hull_idx = arena.add_poly(&hull_build, false);
    let rotation = Quat::from_axis_angle(0.81, V3::new(0.5, 1.0, 2.0).normalize());
    let transform = Transform::new(V3::new(0.2, 0.2, 0.4), rotation);
    let mut scratch = Scratch::new();
    let mut cache = SatCache::default();
    for _ in 0..2 {
        let manifold = Collide::polys(
            &arena.polys[box_idx],
            &arena.polys[hull_idx],
            arena.rows(),
            transform,
            &mut scratch,
            &mut cache,
            false,
        );
        assert_eq!(manifold.count, 1);
        assert_eq!(manifold.point(0).id, 0x8000_2000);
        assert!((manifold.point(0).separation - (-0.120826)).abs() <= 1e-5);
        assert!((manifold.normal.x - 0.342754).abs() <= 1e-5);
        assert!(manifold.normal.y.abs() <= 1e-5);
        assert!((manifold.normal.z - 0.939425).abs() <= 1e-5);
    }
}

#[test]
fn triangle_proxy_keeps_vertex_order_on_support_ties() {
    let a = V3::new(1.0, 0.0, 0.0);
    let b = V3::new(0.0, 1.0, 0.0);
    let c = V3::new(0.0, 0.0, 1.0);
    let proxy = Proxy::triangle(a, b, c);
    assert_eq!((0..proxy.count()).map(|i| proxy.vertex(i)).collect::<Vec<_>>(), vec![a, b, c]);
    assert_eq!(proxy.support(c), 2);
    assert_eq!(proxy.support(b + c), 1);
    assert_eq!(proxy.support(a + c), 0);
    assert_eq!(proxy.support(V3::ZERO), 0);
}

#[test]
fn heightfield_triangle_matches_general_sat() {
    let mut arena = GeometryArena::new();
    let mut random = Random::new(0xAB12CD);
    let box_idx = arena.add_poly(&HullBuilder::from_box(V3::new(0.3, 0.4, 0.2)), true);
    let pts: Vec<V3> = (0..15).map(|_| random.vector(0.5)).collect();
    let hull_idx = arena.add_poly(&HullBuilder::hull(&pts).expect("hull"), false);
    let hulls = [box_idx, hull_idx];
    let mut scratch = Scratch::new();
    let mut contacts = 0usize;
    for offset in [
        V3::ZERO,
        V3::new(32.0, -4.0, 16.0),
        V3::new(8192.0, 0.0, 4096.0),
    ] {
        for width in [0.01f32, 0.2, 1.25, 10.0, 100.0] {
            let a = offset + V3::new(-width, 0.0, -width);
            let b = offset + V3::new(-width, width * 0.7, width);
            let c = offset + V3::new(width, -width * 0.2, -width);
            let tri_idx = arena.add_triangle(a, b, c);
            let triangle = arena.polys[tri_idx];
            let front_plane = arena.planes[triangle.plane_start as usize];
            for &id in &hulls {
                let hull = arena.polys[id];
                for _ in 0..500 {
                    let rotation = Quat::from_axis_angle(
                        random.range(-3.0, 3.0),
                        random.vector(1.0).normalize(),
                    );
                    let xf = Transform::new(
                        random.vector(0.5) - rotate(rotation, offset),
                        rotation,
                    );
                    let mut first = SatCache::default();
                    let mut second = SatCache::default();
                    let reference = Collide::polys(
                        &hull,
                        &triangle,
                        arena.rows(),
                        xf,
                        &mut scratch,
                        &mut first,
                        false,
                    );
                    scratch.load(&hull, arena.rows());
                    scratch.transform_triangle(a, b, c, front_plane, xf);
                    let result = Collide::polys(
                        &hull,
                        &triangle,
                        arena.rows(),
                        xf,
                        &mut scratch,
                        &mut second,
                        true,
                    );
                    assert_eq!(reference.count, result.count, "width {width}");
                    if result.count == 0 {
                        continue;
                    }
                    contacts += 1;
                    assert_eq!(reference.normal, result.normal);
                    for i in 0..result.count {
                        assert_eq!(reference.point(i).id, result.point(i).id);
                        assert_eq!(reference.point(i).p, result.point(i).p);
                        assert_eq!(reference.point(i).separation, result.point(i).separation);
                    }
                }
            }
        }
    }
    assert!(contacts > 100);
}

#[test]
fn capsule_keeps_its_contact_at_the_middle_of_a_large_floor() {
    let mut arena = GeometryArena::new();
    let floor = arena.add_poly(&HullBuilder::from_box(V3::new(50.0, 0.05, 50.0)), true);
    let mut scratch = Scratch::new();
    let manifold = Collide::segment_poly(
        V3::new(0.0, 0.1, 0.18926),
        V3::new(0.0, 0.22932, -0.18926),
        0.05,
        arena.rows().view(&arena.polys[floor]),
        Transform::IDENTITY,
        &mut scratch,
        false,
    );
    assert!(manifold.count > 0);
    assert!((manifold.normal.y - (-1.0)).abs() <= 0.001);
    for i in 0..manifold.count {
        assert!(manifold.point(i).separation.abs() <= 0.001);
    }
}

#[test]
fn spheres_segments_and_sphere_poly_narrowphase() {
    let m = Collide::spheres(0.5, V3::new(0.8, 0.0, 0.0), 0.5);
    assert_eq!(m.count, 1);
    assert!((m.normal.x - 1.0).abs() < 1e-6);
    assert!((m.point(0).separation - (-0.2)).abs() < 1e-6);
    assert!((m.point(0).p.x - 0.4).abs() < 1e-6);

    let miss = Collide::spheres(0.5, V3::new(2.0, 0.0, 0.0), 0.5);
    assert_eq!(miss.count, 0);

    let seg = Collide::sphere_segment(
        0.5,
        V3::new(0.8, -1.0, 0.0),
        V3::new(0.8, 1.0, 0.0),
        0.5,
    );
    assert_eq!(seg.count, 1);
    assert!((seg.point(0).separation - (-0.2)).abs() < 1e-6);

    let parallel = Collide::segments(
        V3::new(0.0, -1.0, 0.0),
        V3::new(0.0, 1.0, 0.0),
        0.3,
        V3::new(0.5, -0.5, 0.0),
        V3::new(0.5, 1.5, 0.0),
        0.3,
    );
    assert_eq!(parallel.count, 2);
    assert!((parallel.normal.x - 1.0).abs() < 1e-5);
    for i in 0..2 {
        assert!((parallel.point(i).separation - (-0.1)).abs() < 1e-5);
    }

    let box_hull = HullBuilder::from_box(V3::splat(0.5));
    let proxy = Proxy::from_verts(&box_hull.verts, box_hull.verts.len(), 0.0, 1.0, V3::ZERO);
    let outside = Collide::sphere_poly(
        0.2,
        &proxy,
        Transform::new(V3::new(0.0, -0.65, 0.0), Quat::IDENTITY),
        box_hull.faces.len(),
        |f| box_hull.planes[f],
    );
    assert_eq!(outside.count, 1);
    assert!((outside.normal.y - (-1.0)).abs() < 1e-5);
    assert!((outside.point(0).separation - (-0.05)).abs() < 1e-5);

    let inside = Collide::sphere_poly(
        0.2,
        &proxy,
        Transform::new(V3::new(0.0, -0.4, 0.0), Quat::IDENTITY),
        box_hull.faces.len(),
        |f| box_hull.planes[f],
    );
    assert_eq!(inside.count, 1);
    assert!((inside.normal.y - (-1.0)).abs() < 1e-5);
    assert!((inside.point(0).separation - (-0.3)).abs() < 1e-5);
}

#[test]
fn local_manifold_and_warm_start_contact_matching() {
    let mut arena = GeometryArena::new();
    let box_idx = arena.add_poly(&HullBuilder::from_box(V3::splat(0.5)), true) as i32;
    let sphere_a = make_shape(ShapeKind::Sphere, -1, 0.5, 0.0);
    let box_b = make_shape(ShapeKind::Poly, box_idx, 0.0, 0.0);
    let mut scratch = Scratch::new();
    let mut cache = SatCache::default();
    let xf_a = Transform::new(V3::new(0.0, 0.9, 0.0), Quat::IDENTITY);
    let xf_b = Transform::IDENTITY;
    let lm = local_manifold(
        &sphere_a,
        xf_a,
        &box_b,
        xf_b,
        &arena.polys,
        arena.rows(),
        None,
        &mut scratch,
        &mut cache,
    );
    assert_eq!(lm.count, 1);
    assert!((lm.point(0).separation - (-0.1)).abs() < 1e-5);

    let mut old = Manifold::default();
    old.count = 2;
    old.normal = V3::new(0.0, -1.0, 0.0);
    old.friction_impulse = V3::new(1.5, 0.8, -0.4);
    old.twist_impulse = 0.25;
    old.set_point(
        0,
        ManifoldPoint {
            anchor_a: V3::new(0.0, -0.45, 0.0),
            anchor_b: V3::new(0.0, 0.45, 0.0),
            separation: -0.1,
            normal_impulse: 3.5,
            max_normal_impulse: 3.5,
            id: 42,
        },
    );
    old.set_point(
        1,
        ManifoldPoint {
            anchor_a: V3::new(0.3, -0.45, 0.0),
            anchor_b: V3::new(0.3, 0.45, 0.0),
            separation: -0.05,
            normal_impulse: 7.0,
            max_normal_impulse: 7.0,
            id: 99,
        },
    );

    let mut next_lm = LocalManifold::default();
    next_lm.normal = V3::new(0.0, -1.0, 0.0);
    next_lm.add(V3::new(0.5, -0.45, 0.0), -0.1, 42);
    next_lm.add(V3::new(0.32, -0.45, 0.0), -0.05, 100);
    next_lm.set_point(
        1,
        LocalPoint {
            p: V3::new(0.31, -0.45, 0.0),
            separation: -0.05,
            id: 100,
        },
    );
    next_lm.add(V3::new(-0.8, -0.45, 0.0), -0.02, 200);
    let tilt = Quat::from_axis_angle(0.02, V3::new(0.0, 0.0, 1.0));
    let xf_tilted = Transform::new(V3::new(0.0, 0.9, 0.0), tilt);
    let center_a = V3::new(0.0, 0.9, 0.0);
    let center_b = V3::ZERO;
    let matched = compute_contact_manifold(&next_lm, xf_tilted, center_a, center_b, &old);
    assert_eq!(matched.count, 3);
    assert!((matched.point(0).normal_impulse - 3.5).abs() < 1e-6);
    assert!((matched.point(1).normal_impulse - 7.0).abs() < 1e-6);
    assert_eq!(matched.point(2).normal_impulse, 0.0);
    assert!((matched.twist_impulse - 0.25).abs() < 1e-6);
    assert!(matched.friction_impulse.dot(matched.normal).abs() < 1e-5);
}

#[test]
fn heightfield_manifold_and_toi_for_sphere_capsule_and_box() {
    let heights = vec![0.0f32; 9 * 9];
    let samples = HeightSamples::new(heights, 9, 9, 0.0);
    let patches = samples.patches(V3::splat(1.0), None);
    assert_eq!(patches.len(), 1);
    let patch = &patches[0];
    let mut arena = GeometryArena::new();
    let box_idx = arena.add_poly(&HullBuilder::from_box(V3::splat(0.5)), true) as i32;
    let xf_b = Transform::IDENTITY;
    let mut scratch = Scratch::new();

    let sphere = make_shape(ShapeKind::Sphere, -1, 0.5, 0.0);
    let m_sphere = heightfield_manifold(
        &sphere,
        patch,
        &samples,
        &arena.polys,
        arena.rows(),
        Transform::new(V3::new(4.3, 0.4, 4.7), Quat::IDENTITY),
        xf_b,
        &mut scratch,
    );
    assert_eq!(m_sphere.count, 1);
    assert!((m_sphere.normal.y - (-1.0)).abs() < 1e-5);
    assert!((m_sphere.point(0).separation - (-0.1)).abs() < 1e-5);

    let capsule = make_shape(ShapeKind::Capsule, -1, 0.25, 0.5);
    let m_cap = heightfield_manifold(
        &capsule,
        patch,
        &samples,
        &arena.polys,
        arena.rows(),
        Transform::new(V3::new(3.5, 0.65, 3.5), Quat::IDENTITY),
        xf_b,
        &mut scratch,
    );
    assert!(m_cap.count >= 1);
    assert!((m_cap.normal.y - (-1.0)).abs() < 1e-5);
    assert!((m_cap.lowest() - (-0.1)).abs() < 1e-4);

    let box_shape = make_shape(ShapeKind::Poly, box_idx, 0.0, 0.0);
    let m_box = heightfield_manifold(
        &box_shape,
        patch,
        &samples,
        &arena.polys,
        arena.rows(),
        Transform::new(V3::new(4.5, 0.45, 4.5), Quat::IDENTITY),
        xf_b,
        &mut scratch,
    );
    assert_eq!(m_box.count, 4);
    assert!((m_box.normal.y - (-1.0)).abs() < 1e-5);
    assert!((m_box.lowest() - (-0.05)).abs() < 1e-4);

    let t_sphere = heightfield_toi(
        &sphere,
        patch,
        &samples,
        &arena.polys,
        arena.rows(),
        Transform::new(V3::new(4.5, 2.5, 4.5), Quat::IDENTITY),
        Transform::new(V3::new(4.5, -1.5, 4.5), Quat::IDENTITY),
        xf_b,
        1.0,
    );
    assert!((t_sphere - 0.5).abs() < 0.01, "t_sphere={t_sphere}");

    let t_miss = heightfield_toi(
        &sphere,
        patch,
        &samples,
        &arena.polys,
        arena.rows(),
        Transform::new(V3::new(4.5, 2.5, 4.5), Quat::IDENTITY),
        Transform::new(V3::new(4.5, 1.5, 4.5), Quat::IDENTITY),
        xf_b,
        1.0,
    );
    assert_eq!(t_miss, 1.0);

    let mut sim = BodySim {
        c0: V3::new(4.5, 2.5, 4.5),
        q0: Quat::IDENTITY,
        c: V3::new(4.5, -1.5, 4.5),
        q: Quat::from_axis_angle(0.2, V3::new(0.0, 1.0, 0.0)),
        body_type: BodyType::Dynamic,
        ..BodySim::default()
    };
    sim.local_center = V3::ZERO;
    let t_box = heightfield_toi_sim(
        &box_shape,
        &sim,
        patch,
        &samples,
        &arena.polys,
        arena.rows(),
        xf_b,
        1.0,
    );
    assert!((t_box - 0.5).abs() < 0.01, "t_box={t_box}");
}
