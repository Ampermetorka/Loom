use std::collections::{HashMap, HashSet};

use crate::math::{F4, Quat, SWIFT_FLOAT_PI, V3};

use super::soft_step::SoftStep;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParticleKind {
    Soft,
    Rope,
    Chain,
    Cloth,
    Fluid,
    Particles,
}

impl ParticleKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Soft => "soft",
            Self::Rope => "rope",
            Self::Chain => "chain",
            Self::Cloth => "cloth",
            Self::Fluid => "fluid",
            Self::Particles => "particles",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> {
        match raw {
            "soft" => Some(Self::Soft),
            "rope" => Some(Self::Rope),
            "chain" => Some(Self::Chain),
            "cloth" => Some(Self::Cloth),
            "fluid" => Some(Self::Fluid),
            "particles" => Some(Self::Particles),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleEdge {
    pub a: usize,
    pub b: usize,
    pub length: f32,
    pub intact: bool,
}

impl ParticleEdge {
    pub const fn new(a: usize, b: usize, length: f32) -> Self {
        Self {
            a,
            b,
            length,
            intact: true,
        }
    }

    #[inline(always)]
    pub(crate) fn tear(&mut self) {
        self.intact = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleBodySpec {
    pub kind: ParticleKind,
    pub center: V3,
    pub size: V3,
    pub count: usize,
    pub is_3d: bool,
    pub pressure: f32,
    pub compressibility: f32,
    pub minimum_measure: f32,
    pub stiffness: f32,
    pub tear_ratio: f32,
    pub damping: f32,
    pub pinned: bool,
    pub velocity: V3,
    pub seed: u64,
}

impl ParticleBodySpec {
    pub const fn new(kind: ParticleKind, center: V3, size: V3, count: usize) -> Self {
        Self {
            kind,
            center,
            size,
            count,
            is_3d: false,
            pressure: 1.0,
            compressibility: 0.001,
            minimum_measure: 0.55,
            stiffness: 0.6,
            tear_ratio: 0.0,
            damping: 3.0,
            pinned: false,
            velocity: V3::ZERO,
            seed: 1,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ParticleBody {
    pub kind: ParticleKind,
    pub radius: f32,
    pub triangles: Vec<[usize; 3]>,
    pub rest_measure: f32,
    pub is_3d: bool,
    pub positions: Vec<V3>,
    pub previous: Vec<V3>,
    pub edges: Vec<ParticleEdge>,
    pub sleeping: bool,
    pub torn: usize,
    pub gravity_scale: f32,
    pub category: u32,
    pub mask: u32,

    rest: Vec<V3>,
    rest_norm: f32,
    weights: Vec<f32>,
    has_pins: bool,
    inv_rest_measure: f32,
    pressure: f32,
    compressibility: f32,
    minimum_measure: f32,
    stiffness: f32,
    tear_ratio: f32,
    damping: f32,
    velocities: Vec<V3>,
    gradients: Vec<V3>,
    density: Vec<f32>,
    neighbors: Vec<(usize, usize)>,
    lane_x: Vec<F4>,
    lane_y: Vec<F4>,
    lane_z: Vec<F4>,
    quiet_steps: usize,
    grab: Option<(usize, V3)>,
}

impl ParticleBody {
    pub const INTERVAL: f32 = SoftStep::INTERVAL;
    pub const MAX_PARTICLES: usize = 96;
    pub const MAX_EDGES: usize = 512;

    pub fn new(kind: ParticleKind, center: V3, size: V3, count: usize) -> Self {
        Self::from_spec(ParticleBodySpec::new(kind, center, size, count))
    }

    pub fn from_spec(spec: ParticleBodySpec) -> Self {
        let kind = spec.kind;
        let is_3d = spec.is_3d;
        let count = spec.count.clamp(4, Self::MAX_PARTICLES);
        let half = (spec.size * 0.5).max(V3::splat(0.001));
        let mut vertices: Vec<V3> = Vec::new();
        let mut faces: Vec<[usize; 3]> = Vec::new();
        let mut pins: HashSet<usize> = HashSet::new();
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let mut unique_pairs: HashSet<(usize, usize)> = HashSet::new();
        let mut connect = |first: usize, second: usize| {
            let pair = (first.min(second), first.max(second));
            if unique_pairs.insert(pair) {
                pairs.push(pair);
            }
        };

        let radius: f32;
        match kind {
            ParticleKind::Soft if is_3d => {
                vertices = vec![
                    V3::new(1.0, 0.0, 0.0),
                    V3::new(0.0, 0.0, -1.0),
                    V3::new(-1.0, 0.0, 0.0),
                    V3::new(0.0, 0.0, 1.0),
                    V3::new(0.0, 1.0, 0.0),
                    V3::new(0.0, -1.0, 0.0),
                ];
                for i in 0..4 {
                    faces.push([i, (i + 1) % 4, 4]);
                    faces.push([(i + 1) % 4, i, 5]);
                }
                while vertices.len() + faces.len() * 3 / 2 <= count {
                    let mut midpoints: HashMap<(usize, usize), usize> = HashMap::new();
                    let mut refined: Vec<[usize; 3]> = Vec::with_capacity(faces.len() * 4);
                    for f in &faces {
                        let a = Self::subdivision_midpoint(f[0], f[1], &mut vertices, &mut midpoints);
                        let b = Self::subdivision_midpoint(f[1], f[2], &mut vertices, &mut midpoints);
                        let c = Self::subdivision_midpoint(f[2], f[0], &mut vertices, &mut midpoints);
                        refined.push([f[0], a, c]);
                        refined.push([a, f[1], b]);
                        refined.push([c, b, f[2]]);
                        refined.push([a, b, c]);
                    }
                    faces = refined;
                }
                for v in &mut vertices {
                    *v = *v * half;
                }
                for f in &faces {
                    connect(f[0], f[1]);
                    connect(f[1], f[2]);
                    connect(f[2], f[0]);
                }
                radius = half.x.min(half.y).min(half.z) * 0.07;
            }
            ParticleKind::Soft => {
                let ring_count = count.max(8);
                for i in 0..ring_count {
                    let angle = 2.0 * SWIFT_FLOAT_PI * (i as f32) / (ring_count as f32);
                    vertices.push(V3::new(angle.cos() * half.x, angle.sin() * half.y, 0.0));
                    connect(i, (i + 1) % ring_count);
                }
                radius = half.x.min(half.y) * 0.04;
            }
            ParticleKind::Rope | ParticleKind::Chain => {
                for i in 0..count {
                    vertices.push(V3::new(
                        (2.0 * (i as f32) / ((count - 1) as f32) - 1.0) * half.x,
                        0.0,
                        0.0,
                    ));
                    if i > 0 {
                        connect(i - 1, i);
                    }
                    if kind == ParticleKind::Chain && i > 1 {
                        connect(i - 2, i);
                    }
                }
                if spec.pinned {
                    pins.insert(0);
                }
                radius = half.y.min(half.x / (count as f32));
            }
            ParticleKind::Cloth => {
                let columns = (count as f32).sqrt() as usize;
                let rows = count / columns;
                for row in 0..rows {
                    for col in 0..columns {
                        let i = row * columns + col;
                        let x = (2.0 * (col as f32) / ((columns - 1) as f32) - 1.0) * half.x;
                        let y = (2.0 * (row as f32) / ((rows - 1) as f32) - 1.0) * half.y;
                        vertices.push(V3::new(x, if is_3d { -y } else { y }, 0.0));
                        if col > 0 {
                            connect(i - 1, i);
                        }
                        if row > 0 {
                            connect(i - columns, i);
                        }
                        if row > 0 && col > 0 {
                            connect(i - columns - 1, i);
                            connect(i - 1, i - columns);
                            faces.push([i - columns - 1, i - columns, i]);
                            faces.push([i - columns - 1, i, i - 1]);
                        }
                    }
                }
                if spec.pinned {
                    pins.insert(0);
                    pins.insert(columns - 1);
                }
                radius = half.x.min(half.y) / (columns.max(rows) as f32) * 0.25;
            }
            ParticleKind::Fluid | ParticleKind::Particles => {
                let columns = (count as f32).sqrt() as usize;
                let rows = (count + columns - 1) / columns;
                let spacing =
                    (2.0 * half.x / (columns as f32)).min(2.0 * half.y / (rows as f32));
                let mut random = spec.seed;
                for i in 0..count {
                    random = random
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let jitter = ((random >> 48) as f32) / 65535.0 - 0.5;
                    let x = ((i % columns) as f32) - ((columns - 1) as f32) * 0.5;
                    let y = ((i / columns) as f32) - ((rows - 1) as f32) * 0.5;
                    vertices.push(V3::new(x + jitter * 0.18, y - jitter * 0.18, 0.0) * spacing);
                }
                radius = spacing * 0.36;
            }
        }

        let mut rest_norm: f32 = 0.0;
        for &p in &vertices {
            rest_norm += p.len_sq();
        }
        let positions: Vec<V3> = vertices.iter().map(|&p| p + spec.center).collect();
        let previous = positions.clone();
        let weights: Vec<f32> = (0..vertices.len())
            .map(|i| if pins.contains(&i) { 0.0 } else { 1.0 })
            .collect();
        let has_pins = !pins.is_empty();
        let velocities: Vec<V3> = weights.iter().map(|&w| spec.velocity * w).collect();
        let gradients = vec![V3::ZERO; vertices.len()];
        let edges: Vec<ParticleEdge> = pairs
            .iter()
            .map(|&(a, b)| ParticleEdge::new(a, b, vertices[a].dist(vertices[b])))
            .collect();
        let rest_measure = Self::measure_points(&vertices, &faces, is_3d);
        let inv_rest_measure = if rest_measure > 0.0 {
            1.0 / rest_measure
        } else {
            0.0
        };

        let mut lane_x = Vec::new();
        let mut lane_y = Vec::new();
        let mut lane_z = Vec::new();
        let mut density = Vec::new();
        let mut neighbors = Vec::new();
        if kind == ParticleKind::Fluid || kind == ParticleKind::Particles {
            let blocks = (vertices.len() + 3) >> 2;
            let nan4 = F4::splat(f32::NAN);
            lane_x = vec![nan4; blocks];
            lane_y = vec![nan4; blocks];
            lane_z = vec![nan4; blocks];
            if kind == ParticleKind::Fluid {
                density = vec![1.0; vertices.len()];
                neighbors = Vec::with_capacity(Self::MAX_EDGES);
            }
        }

        Self {
            kind,
            radius,
            triangles: faces,
            rest_measure,
            is_3d,
            positions,
            previous,
            edges,
            sleeping: false,
            torn: 0,
            gravity_scale: 1.0,
            category: 1,
            mask: u32::MAX,
            rest: vertices,
            rest_norm,
            weights,
            has_pins,
            inv_rest_measure,
            pressure: spec.pressure,
            compressibility: spec.compressibility,
            minimum_measure: spec.minimum_measure,
            stiffness: spec.stiffness,
            tear_ratio: spec.tear_ratio,
            damping: spec.damping,
            velocities,
            gradients,
            density,
            neighbors,
            lane_x,
            lane_y,
            lane_z,
            quiet_steps: 0,
            grab: None,
        }
    }

    fn subdivision_midpoint(
        a: usize,
        b: usize,
        vertices: &mut Vec<V3>,
        midpoints: &mut HashMap<(usize, usize), usize>,
    ) -> usize {
        let key = (a.min(b), a.max(b));
        if let Some(&index) = midpoints.get(&key) {
            return index;
        }
        let index = vertices.len();
        vertices.push((vertices[a] + vertices[b]).normalize());
        midpoints.insert(key, index);
        index
    }

    pub fn center(&self) -> V3 {
        let mut sum = V3::ZERO;
        for &p in &self.positions {
            sum += p;
        }
        sum / (self.positions.len() as f32)
    }

    pub fn bounds(&self) -> (V3, V3) {
        let mut lower = self.positions[0];
        let mut upper = lower;
        for &p in &self.positions[1..] {
            lower = lower.min(p);
            upper = upper.max(p);
        }
        (lower, upper)
    }

    pub fn measure(&self) -> f32 {
        Self::measure_points(&self.positions, &self.triangles, self.is_3d)
    }

    pub(crate) fn measure_points(points: &[V3], triangles: &[[usize; 3]], is_3d: bool) -> f32 {
        let origin = points[0];
        if is_3d {
            let mut sum: f32 = 0.0;
            for face in triangles {
                sum += (points[face[0]] - origin)
                    .dot((points[face[1]] - origin).cross(points[face[2]] - origin))
                    / 6.0;
            }
            return sum;
        }
        let n = points.len();
        let mut sum: f32 = 0.0;
        let mut prev = points[0] - origin;
        for i in 1..n {
            let cur = points[i] - origin;
            sum += prev.x * cur.y - prev.y * cur.x;
            prev = cur;
        }
        sum * 0.5
    }

    pub fn sample(&self, index: usize, alpha: f32) -> V3 {
        self.previous[index] + (self.positions[index] - self.previous[index]) * alpha
    }

    pub fn wake(&mut self) {
        self.sleeping = false;
        self.quiet_steps = 0;
    }

    pub fn move_by(&mut self, delta: V3) {
        for i in 0..self.positions.len() {
            self.positions[i] += delta;
            self.previous[i] += delta;
        }
        self.wake();
    }

    pub fn kick(&mut self, velocity: V3, replacing: bool) {
        for i in 0..self.velocities.len() {
            if self.weights[i] > 0.0 {
                self.velocities[i] =
                    (if replacing { V3::ZERO } else { self.velocities[i] }) + velocity;
            }
        }
        self.wake();
    }

    pub fn begin_grab(&mut self, point: V3, reach: f32) -> Option<V3> {
        let mut distance = reach * reach;
        let mut nearest: Option<usize> = None;
        for i in 0..self.positions.len() {
            if self.weights[i] > 0.0 {
                let d = point.dist_sq(self.positions[i]);
                if d < distance {
                    nearest = Some(i);
                    distance = d;
                }
            }
        }
        let nearest = nearest?;
        self.grab = Some((nearest, self.positions[nearest]));
        self.wake();
        Some(self.positions[nearest] - point)
    }

    pub fn update_grab(&mut self, point: Option<V3>) {
        if let Some(target) = point {
            if let Some(ref mut grab) = self.grab {
                grab.1 = target;
            }
        } else {
            self.grab = None;
        }
        self.wake();
    }

    pub fn velocities(&self) -> &[V3] {
        &self.velocities
    }

    pub fn step(&mut self, gravity: V3) {
        self.step_with(gravity, |_, _| V3::ZERO, |point, _, _| point);
    }

    pub fn step_with<A, P>(&mut self, gravity: V3, mut acceleration: A, mut project: P)
    where
        A: FnMut(V3, V3) -> V3,
        P: FnMut(V3, V3, f32) -> V3,
    {
        if self.sleeping {
            return;
        }
        let h = Self::INTERVAL;
        self.torn = 0;
        let attenuation = 1.0 / (1.0 + self.damping * h);
        let scaled_gravity = gravity * self.gravity_scale;
        let n = self.positions.len();
        if !self.has_pins {
            for i in 0..n {
                let p = self.positions[i];
                self.previous[i] = p;
                let total = scaled_gravity + acceleration(p, self.velocities[i]);
                let v = self.velocities[i] * attenuation + total * h;
                self.velocities[i] = v;
                self.positions[i] = p + v * h;
            }
        } else {
            for i in 0..n {
                let p = self.positions[i];
                self.previous[i] = p;
                if self.weights[i] > 0.0 {
                    let total = scaled_gravity + acceleration(p, self.velocities[i]);
                    let v = self.velocities[i] * attenuation + total * h;
                    self.velocities[i] = v;
                    self.positions[i] = p + v * h;
                }
            }
        }
        let mut pressure_lambda: f32 = 0.0;
        for iteration in 0..3 {
            if let Some((index, target)) = self.grab {
                let current = self.positions[index];
                self.positions[index] = current + (target - current) * 0.22;
            }
            if self.kind == ParticleKind::Fluid || self.kind == ParticleKind::Particles {
                if iteration == 0 {
                    self.solve_particles();
                }
            } else {
                self.solve_edges();
            }
            if self.kind == ParticleKind::Soft {
                if !self.is_3d {
                    self.match_ring();
                }
                self.solve_pressure(&mut pressure_lambda);
            }
            if !self.has_pins {
                for i in 0..n {
                    self.positions[i] = project(self.positions[i], self.previous[i], self.radius);
                }
            } else {
                for i in 0..n {
                    if self.weights[i] > 0.0 {
                        self.positions[i] =
                            project(self.positions[i], self.previous[i], self.radius);
                    }
                }
            }
        }
        if self.kind == ParticleKind::Soft && self.collapsed_or_tangled() {
            let mut shift = V3::ZERO;
            if self.grab.is_some() {
                for i in 0..n {
                    shift += (self.positions[i] - self.previous[i]) / n as f32;
                }
                for _ in 0..2 {
                    for &p in &self.previous {
                        shift = project(p + shift, p, self.radius) - p;
                    }
                }
            }
            for i in 0..n {
                self.positions[i] = self.previous[i] + shift;
            }
        }
        let mut speed_squared: f32 = 0.0;
        if !self.has_pins {
            for i in 0..n {
                let delta = self.positions[i] - self.previous[i];
                self.velocities[i] = delta / h;
                speed_squared = speed_squared.max(delta.len_sq());
            }
        } else {
            for i in 0..n {
                if self.weights[i] > 0.0 {
                    let delta = self.positions[i] - self.previous[i];
                    self.velocities[i] = delta / h;
                    speed_squared = speed_squared.max(delta.len_sq());
                }
            }
        }
        let tolerance = (self.radius * 0.0005).max(0.000015);
        self.quiet_steps = if speed_squared < tolerance * tolerance && self.grab.is_none() {
            self.quiet_steps + 1
        } else {
            0
        };
        if self.quiet_steps >= 96 {
            self.sleeping = true;
            for i in 0..n {
                self.previous[i] = self.positions[i];
            }
        }
    }

    fn collapsed_or_tangled(&self) -> bool {
        let center = self.center();
        let min_measure = self.rest_measure * 0.08;
        if self.is_3d {
            let mut vol: f32 = 0.0;
            for face in &self.triangles {
                let u = self.positions[face[0]] - center;
                let v = self.positions[face[1]] - center;
                let w = self.positions[face[2]] - center;
                let d = u.dot(v.cross(w));
                if d < 0.0 {
                    return true;
                }
                vol += d;
            }
            vol / 6.0 < min_measure
        } else {
            let n = self.positions.len();
            let mut area: f32 = 0.0;
            let first = self.positions[0] - center;
            let mut u = first;
            for i in 1..n {
                let v = self.positions[i] - center;
                let c = u.x * v.y - u.y * v.x;
                if c < 0.0 {
                    return true;
                }
                area += c;
                u = v;
            }
            let last = u.x * first.y - u.y * first.x;
            if last < 0.0 {
                return true;
            }
            (area + last) * 0.5 < min_measure
        }
    }

    fn solve_edges(&mut self) {
        let can_tear = self.kind != ParticleKind::Soft && self.tear_ratio > 1.0;
        if !can_tear {
            if !self.has_pins {
                let half_stiff = self.stiffness * 0.5;
                if self.kind == ParticleKind::Cloth {
                    Self::solve_free_edges::<false>(&self.edges, &mut self.positions, half_stiff);
                } else {
                    Self::solve_free_edges::<true>(&self.edges, &mut self.positions, half_stiff);
                }
            } else {
                for i in 0..self.edges.len() {
                    let edge = self.edges[i];
                    if !edge.intact {
                        continue;
                    }
                    let ia = edge.a;
                    let ib = edge.b;
                    let weight_a = self.weights[ia];
                    let weight_b = self.weights[ib];
                    let weight = weight_a + weight_b;
                    if weight <= 0.0 {
                        continue;
                    }
                    let a = self.positions[ia];
                    let b = self.positions[ib];
                    let delta = b - a;
                    let dist_sq = delta.len_sq();
                    let distance = dist_sq.sqrt();
                    if distance <= 0.000001 {
                        continue;
                    }
                    let correction =
                        delta * ((distance - edge.length) * self.stiffness / (distance * weight));
                    self.positions[ia] = a + correction * weight_a;
                    self.positions[ib] = b - correction * weight_b;
                }
            }
            return;
        }
        self.torn += Self::solve_tearing_edges(
            &mut self.edges,
            &self.weights,
            self.stiffness,
            self.tear_ratio,
            &mut self.positions,
        );
    }

    fn solve_free_edges<const CHAINED: bool>(
        edges: &[ParticleEdge],
        positions: &mut [V3],
        half_stiff: f32,
    ) {
        let (mut carried, mut held) = (usize::MAX, V3::ZERO);
        for edge in edges {
            if !edge.intact {
                continue;
            }
            let ia = edge.a;
            let ib = edge.b;
            let a = if CHAINED && ia == carried {
                held
            } else {
                positions[ia]
            };
            let b = positions[ib];
            let delta = b - a;
            let dist_sq = delta.len_sq();
            let distance = dist_sq.sqrt();
            if distance <= 0.000001 {
                continue;
            }
            let correction = delta * ((distance - edge.length) * half_stiff / distance);
            positions[ia] = a + correction;
            (carried, held) = (ib, b - correction);
            positions[ib] = held;
        }
    }

    fn solve_tearing_edges(
        edges: &mut [ParticleEdge],
        weights: &[f32],
        stiffness: f32,
        tearing: f32,
        points: &mut [V3],
    ) -> usize {
        let mut torn = 0;
        for edge in edges.iter_mut() {
            if !edge.intact {
                continue;
            }
            let ia = edge.a;
            let ib = edge.b;
            let weight_a = weights[ia];
            let weight_b = weights[ib];
            let weight = weight_a + weight_b;
            if weight <= 0.0 {
                continue;
            }
            let a = points[ia];
            let b = points[ib];
            let delta = b - a;
            let dist_sq = delta.len_sq();
            let distance = dist_sq.sqrt();
            if distance <= 0.000001 {
                continue;
            }
            if distance > edge.length * tearing {
                edge.tear();
                torn += 1;
                continue;
            }
            let correction = delta * ((distance - edge.length) * stiffness / (distance * weight));
            points[ia] = a + correction * weight_a;
            points[ib] = b - correction * weight_b;
        }
        torn
    }

    fn match_ring(&mut self) {
        let center = self.center();
        let mut cosine: f32 = 0.0;
        let mut sine: f32 = 0.0;
        let n = self.positions.len();
        for i in 0..n {
            let local = self.positions[i] - center;
            let r = self.rest[i];
            cosine += local.x * r.x + local.y * r.y;
            sine += r.x * local.y - r.y * local.x;
        }
        let alignment = (cosine * cosine + sine * sine).sqrt();
        if alignment <= 0.000001 {
            return;
        }
        let scale = (alignment / self.rest_norm).clamp(0.5, 1.5) / alignment;
        cosine *= scale;
        sine *= scale;
        let blend = self.stiffness * 0.18;
        for i in 0..n {
            let point = self.rest[i];
            let target = center
                + V3::new(
                    cosine * point.x - sine * point.y,
                    sine * point.x + cosine * point.y,
                    0.0,
                );
            let current = self.positions[i];
            self.positions[i] = current + (target - current) * blend;
        }
    }

    fn solve_pressure(&mut self, lambda: &mut f32) {
        if self.rest_measure <= 0.0 {
            return;
        }
        let target = self.rest_measure * self.pressure;
        let floor = self.rest_measure * self.minimum_measure;
        let normalizer = self.inv_rest_measure;
        let n = self.positions.len();
        let current: f32;
        let mut denominator: f32 = 0.0;
        let scale: f32;
        if self.is_3d {
            let origin = self.center();
            let factor = normalizer / 6.0;
            scale = factor;
            for i in 0..n {
                self.gradients[i] = V3::ZERO;
            }
            let mut vol: f32 = 0.0;
            for f in &self.triangles {
                let a = self.positions[f[0]] - origin;
                let b = self.positions[f[1]] - origin;
                let c = self.positions[f[2]] - origin;
                let bc = b.cross(c);
                vol += a.dot(bc);
                self.gradients[f[0]] += bc;
                self.gradients[f[1]] += c.cross(a);
                self.gradients[f[2]] += a.cross(b);
            }
            current = vol / 6.0;
            let mut raw_denom: f32 = 0.0;
            for i in 0..n {
                raw_denom += self.gradients[i].len_sq();
            }
            denominator = raw_denom * (factor * factor);
        } else {
            current = self.measure();
            scale = 1.0;
            let half_norm = 0.5 * normalizer;
            for i in 0..n {
                let next_idx = if i + 1 == n { 0 } else { i + 1 };
                let prev_idx = if i == 0 { n - 1 } else { i - 1 };
                let delta = self.positions[next_idx] - self.positions[prev_idx];
                let g = V3::new(delta.y, -delta.x, 0.0) * half_norm;
                self.gradients[i] = g;
                denominator += g.x * g.x + g.y * g.y;
            }
        }
        if denominator <= 0.000000001 {
            return;
        }
        let constraint = current - target.max(floor);
        let compliance =
            SoftStep::gas_compliance(current, self.rest_measure, floor, self.compressibility);
        let alpha = compliance * denominator;
        let correction = (-constraint * normalizer - alpha * *lambda) / (denominator + alpha);
        *lambda += correction;
        let step = correction * scale;
        for i in 0..n {
            self.positions[i] += self.gradients[i] * step;
        }
    }

    fn pack_lanes(&mut self) {
        let n = self.positions.len();
        let blocks = (n + 3) >> 2;
        if self.lane_x.len() != blocks {
            let nan4 = F4::splat(f32::NAN);
            self.lane_x = vec![nan4; blocks];
            self.lane_y = vec![nan4; blocks];
            self.lane_z = vec![nan4; blocks];
        }
        let mut b = 0;
        let mut i = 0;
        while i + 3 < n {
            let p0 = self.positions[i];
            let p1 = self.positions[i + 1];
            let p2 = self.positions[i + 2];
            let p3 = self.positions[i + 3];
            self.lane_x[b] = F4::new(p0.x, p1.x, p2.x, p3.x);
            self.lane_y[b] = F4::new(p0.y, p1.y, p2.y, p3.y);
            self.lane_z[b] = F4::new(p0.z, p1.z, p2.z, p3.z);
            i += 4;
            b += 1;
        }
        if i < n {
            let mut vx = F4::splat(f32::NAN);
            let mut vy = F4::splat(f32::NAN);
            let mut vz = F4::splat(f32::NAN);
            let mut lane = 0;
            while i < n {
                let p = self.positions[i];
                vx.0[lane] = p.x;
                vy.0[lane] = p.y;
                vz.0[lane] = p.z;
                i += 1;
                lane += 1;
            }
            self.lane_x[b] = vx;
            self.lane_y[b] = vy;
            self.lane_z[b] = vz;
        }
    }

    fn solve_particles(&mut self) {
        if self.kind == ParticleKind::Fluid {
            self.solve_fluid();
            return;
        }
        let count = self.positions.len();
        if count <= 1 {
            return;
        }
        self.pack_lanes();
        let blocks = self.lane_x.len();
        let diameter = self.radius * 2.0;
        let reach_squared = diameter * diameter;
        for i in 0..(count - 1) {
            let mut pi = self.positions[i];
            let mut px = F4::splat(pi.x);
            let mut py = F4::splat(pi.y);
            let mut pz = F4::splat(pi.z);
            let mut j = i + 1;
            let aligned_end = ((j + 3) & !3).min(count);
            while j < aligned_end {
                let pj = self.positions[j];
                let delta = pj - pi;
                let sq = delta.len_sq();
                if sq < reach_squared {
                    let distance = sq.sqrt();
                    let direction = if distance > 0.000001 {
                        delta / distance
                    } else {
                        V3::new(1.0, 0.0, 0.0)
                    };
                    let correction = direction * ((diameter - distance) * 0.42);
                    pi -= correction;
                    let nj = pj + correction;
                    self.positions[i] = pi;
                    self.positions[j] = nj;
                    self.lane_x[i >> 2].0[i & 3] = pi.x;
                    self.lane_y[i >> 2].0[i & 3] = pi.y;
                    self.lane_z[i >> 2].0[i & 3] = pi.z;
                    self.lane_x[j >> 2].0[j & 3] = nj.x;
                    self.lane_y[j >> 2].0[j & 3] = nj.y;
                    self.lane_z[j >> 2].0[j & 3] = nj.z;
                    px = F4::splat(pi.x);
                    py = F4::splat(pi.y);
                    pz = F4::splat(pi.z);
                }
                j += 1;
            }
            let mut block = j >> 2;
            while block < blocks {
                let dx = self.lane_x[block] - px;
                let dy = self.lane_y[block] - py;
                let dz = self.lane_z[block] - pz;
                let d2 = dx * dx + dy * dy + dz * dz;
                if d2.0[0] < reach_squared
                    || d2.0[1] < reach_squared
                    || d2.0[2] < reach_squared
                    || d2.0[3] < reach_squared
                {
                    let base = block << 2;
                    let end = (base + 4).min(count);
                    for jj in base..end {
                        let pj = self.positions[jj];
                        let delta = pj - pi;
                        let sq = delta.len_sq();
                        if sq < reach_squared {
                            let distance = sq.sqrt();
                            let direction = if distance > 0.000001 {
                                delta / distance
                            } else {
                                V3::new(1.0, 0.0, 0.0)
                            };
                            let correction = direction * ((diameter - distance) * 0.42);
                            pi -= correction;
                            let nj = pj + correction;
                            self.positions[i] = pi;
                            self.positions[jj] = nj;
                            self.lane_x[i >> 2].0[i & 3] = pi.x;
                            self.lane_y[i >> 2].0[i & 3] = pi.y;
                            self.lane_z[i >> 2].0[i & 3] = pi.z;
                            self.lane_x[block].0[jj & 3] = nj.x;
                            self.lane_y[block].0[jj & 3] = nj.y;
                            self.lane_z[block].0[jj & 3] = nj.z;
                            px = F4::splat(pi.x);
                            py = F4::splat(pi.y);
                            pz = F4::splat(pi.z);
                        }
                    }
                }
                block += 1;
            }
        }
    }

    fn solve_fluid(&mut self) {
        let count = self.positions.len();
        let diameter = self.radius * 2.0;
        let reach = diameter * 1.7;
        let reach_squared = reach * reach;
        if self.density.len() != count {
            self.density = vec![1.0; count];
        } else {
            for d in &mut self.density {
                *d = 1.0;
            }
        }
        self.neighbors.clear();
        self.pack_lanes();
        let blocks = self.lane_x.len();
        for i in 0..count {
            if self.neighbors.len() >= Self::MAX_EDGES {
                break;
            }
            let pi = self.positions[i];
            let px = F4::splat(pi.x);
            let py = F4::splat(pi.y);
            let pz = F4::splat(pi.z);
            let mut j = i + 1;
            let aligned_end = ((j + 3) & !3).min(count);
            while j < aligned_end {
                let squared = self.positions[j].dist_sq(pi);
                if squared < reach_squared {
                    let weight = 1.0 - squared / reach_squared;
                    let kernel = weight * weight * weight;
                    self.density[i] += kernel;
                    self.density[j] += kernel;
                    self.neighbors.push((i, j));
                    if self.neighbors.len() >= Self::MAX_EDGES {
                        break;
                    }
                }
                j += 1;
            }
            if self.neighbors.len() >= Self::MAX_EDGES {
                break;
            }
            let mut block = j >> 2;
            while block < blocks {
                let dx = self.lane_x[block] - px;
                let dy = self.lane_y[block] - py;
                let dz = self.lane_z[block] - pz;
                let d2 = dx * dx + dy * dy + dz * dz;
                let mask = [
                    d2.0[0] < reach_squared,
                    d2.0[1] < reach_squared,
                    d2.0[2] < reach_squared,
                    d2.0[3] < reach_squared,
                ];
                if mask[0] || mask[1] || mask[2] || mask[3] {
                    let base = block << 2;
                    for lane in 0..4 {
                        if mask[lane] {
                            let jj = base + lane;
                            let weight = 1.0 - d2.0[lane] / reach_squared;
                            let kernel = weight * weight * weight;
                            self.density[i] += kernel;
                            self.density[jj] += kernel;
                            self.neighbors.push((i, jj));
                            if self.neighbors.len() >= Self::MAX_EDGES {
                                break;
                            }
                        }
                    }
                    if self.neighbors.len() >= Self::MAX_EDGES {
                        break;
                    }
                }
                block += 1;
            }
        }
        for &(a, b) in &self.neighbors {
            let delta = self.positions[b] - self.positions[a];
            let distance = delta.len();
            if distance >= reach {
                continue;
            }
            let direction = if distance > 0.000001 {
                delta / distance
            } else {
                V3::new(1.0, 0.0, 0.0)
            };
            let weight = 1.0 - distance / reach;
            let pressure = (self.density[a] + self.density[b] - 3.2).clamp(0.0, 2.0);
            let repel = (diameter * 0.7 - distance).max(0.0) * 0.38
                + pressure * weight * diameter * 0.095;
            let cohesion = weight * (distance / diameter).min(1.0) * diameter * 0.028;
            let correction = direction * (repel - cohesion);
            self.positions[a] -= correction;
            self.positions[b] += correction;
        }
    }

    pub fn rotate(&mut self, rotation: Quat, center: V3) {
        for i in 0..self.positions.len() {
            self.positions[i] = center + rotation.act(self.positions[i] - center);
            self.previous[i] = self.positions[i];
        }
    }

    pub fn active_triangles(&self) -> Vec<[usize; 3]> {
        if self.kind != ParticleKind::Cloth {
            return self.triangles.clone();
        }
        let broken: HashSet<(usize, usize)> = self
            .edges
            .iter()
            .filter(|e| !e.intact)
            .map(|e| (e.a, e.b))
            .collect();
        if broken.is_empty() {
            return self.triangles.clone();
        }
        let present = |a: usize, b: usize| !broken.contains(&(a.min(b), a.max(b)));
        self.triangles
            .iter()
            .copied()
            .filter(|f| present(f[0], f[1]) && present(f[1], f[2]) && present(f[2], f[0]))
            .collect()
    }

    pub fn raycast(&self, origin: V3, end: V3) -> Option<(f32, V3)> {
        let delta = end - origin;
        let magnitude = delta.len_sq();
        if magnitude <= 0.00000001 {
            return None;
        }
        let mut fraction: f32 = 1.0;
        let mut normal = V3::ZERO;
        if self.is_3d && !self.triangles.is_empty() {
            for face in self.active_triangles() {
                let a = self.positions[face[0]];
                let u = self.positions[face[1]] - a;
                let v = self.positions[face[2]] - a;
                let p = delta.cross(v);
                let determinant = u.dot(p);
                if determinant.abs() <= 0.0000001 {
                    continue;
                }
                let offset = origin - a;
                let s = offset.dot(p) / determinant;
                let q = offset.cross(u);
                let t = delta.dot(q) / determinant;
                let hit = v.dot(q) / determinant;
                if s >= 0.0 && t >= 0.0 && s + t <= 1.0 && hit >= 0.0 && hit < fraction {
                    fraction = hit;
                    normal = u.cross(v).normalize();
                }
            }
        } else if self.kind == ParticleKind::Soft {
            let n = self.positions.len();
            for i in 0..n {
                let a = self.positions[i];
                let edge = self.positions[(i + 1) % n] - a;
                let det = delta.cross(edge).z;
                if det.abs() <= 0.0000001 {
                    continue;
                }
                let hit = (a - origin).cross(edge).z / det;
                let along = (a - origin).cross(delta).z / det;
                if along >= 0.0 && along <= 1.0 && hit >= 0.0 && hit < fraction {
                    fraction = hit;
                    normal = V3::new(edge.y, -edge.x, 0.0).normalize();
                }
            }
        } else {
            let ray = end.to_d3() - origin.to_d3();
            let reach = self.radius as f64;
            let speed_squared = ray.len_sq();
            for &p in &self.positions {
                let offset = origin.to_d3() - p.to_d3();
                let discriminant = reach * reach * speed_squared - offset.cross(ray).len_sq();
                if discriminant < 0.0 {
                    continue;
                }
                let hit = (-offset.dot(ray) - discriminant.sqrt()) / speed_squared;
                if hit >= 0.0 && (hit as f32) < fraction {
                    fraction = hit as f32;
                    normal = ((offset + ray * hit) / reach).to_v3();
                }
            }
            for edge in &self.edges {
                if !edge.intact || (self.is_3d && edge.b != edge.a + 1) {
                    continue;
                }
                let a = self.positions[edge.a].to_d3();
                let axis = self.positions[edge.b].to_d3() - a;
                let axis_squared = axis.len_sq();
                if axis_squared <= 0.0 {
                    continue;
                }
                let offset = origin.to_d3() - a;
                let start = offset - axis * (offset.dot(axis) / axis_squared);
                let across = ray - axis * (ray.dot(axis) / axis_squared);
                let speed_squared = across.len_sq();
                if speed_squared <= 0.0 {
                    continue;
                }
                let closest = -start.dot(across) / speed_squared;
                let nearest = start + across * closest;
                let depth_squared = reach * reach - nearest.len_sq();
                if depth_squared < 0.0 {
                    continue;
                }
                let back = (depth_squared / speed_squared).sqrt();
                let hit = closest - back;
                let along = (offset + ray * hit).dot(axis) / axis_squared;
                if hit >= 0.0 && (hit as f32) <= fraction && along >= 0.0 && along <= 1.0 {
                    fraction = hit as f32;
                    normal = ((nearest - across * back) / reach).to_v3();
                }
            }
        }
        if fraction < 1.0 {
            Some((
                fraction,
                if normal.dot(delta) > 0.0 {
                    -normal
                } else {
                    normal
                },
            ))
        } else {
            None
        }
    }
}
