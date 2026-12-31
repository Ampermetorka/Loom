use std::mem::take;

use crate::admission::valid_vector;
use crate::collision::{Poly, Vertices};
use crate::distance::distance;
use crate::geometry::Geometry;
use crate::math::{Aabb, Transform, V2, dot, length_squared, max, min, normalize, rotate, vmax, vmin};
use crate::shape_cast::ShapeCast;
use crate::types::{RayHit, shape_flags};
use crate::world::World;

#[derive(Clone, Copy)]
struct D2 {
    x: f64,
    y: f64,
}

impl D2 {
    fn from_v2(v: V2) -> Self {
        Self { x: f64::from(v.x), y: f64::from(v.y) }
    }

    fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    fn add(self, other: Self) -> Self {
        Self { x: self.x + other.x, y: self.y + other.y }
    }

    fn sub(self, other: Self) -> Self {
        Self { x: self.x - other.x, y: self.y - other.y }
    }

    fn scale(self, s: f64) -> Self {
        Self { x: self.x * s, y: self.y * s }
    }
}

fn inv_apply_d2(xf: Transform, v: V2) -> D2 {
    let dx = f64::from(v.x) - f64::from(xf.p.x);
    let dy = f64::from(v.y) - f64::from(xf.p.y);
    let qx = f64::from(xf.q.x);
    let qy = f64::from(xf.q.y);
    D2 { x: qx * dx + qy * dy, y: -qy * dx + qx * dy }
}

struct Ray {
    from: V2,
    along: V2,
    from_d: D2,
    along_d: D2,
    best: f32,
    normal: Option<V2>,
}

impl Ray {
    fn meet(&mut self, t: f32, normal: V2) {
        self.best = t;
        self.normal = Some(normal);
    }

    fn circle(&mut self, center: V2, radius: f32) {
        let m = self.from - center;
        let b = dot(m, self.along);
        let c = dot(m, m) - radius * radius;
        let dd = dot(self.along, self.along);
        let b2 = b * b;
        let dc = dd * c;
        let inside = b2 - dc;
        let bound = 8.0 * f32::EPSILON * b2.max(dc.abs());
        if dd > 0.0 && inside > bound {
            let t = (-b - inside.sqrt()) / dd;
            if t >= 0.0 && t < self.best {
                self.meet(t, normalize(self.from + t * self.along - center));
            }
            return;
        }
        if dd <= 0.0 || inside < -bound {
            return;
        }
        let m_d = self.from_d.sub(D2::from_v2(center));
        let dd_d = self.along_d.dot(self.along_d);
        if !(dd_d > 0.0) {
            return;
        }
        let cross = m_d.cross(self.along_d);
        let r = f64::from(radius);
        let disc = r * r * dd_d - cross * cross;
        if disc >= 0.0 {
            let t = (-m_d.dot(self.along_d) - disc.sqrt()) / dd_d;
            let t32 = t as f32;
            if t >= 0.0 && t32 < self.best {
                let at = m_d.add(self.along_d.scale(t));
                let len = at.dot(at).sqrt();
                let normal = if len < 1e-12 {
                    V2::ZERO
                } else {
                    V2::new((at.x / len) as f32, (at.y / len) as f32)
                };
                self.meet(t32, normal);
            }
        }
    }

    fn starts_in_rounded(&self, p: &Poly) -> bool {
        let mut inside = p.count > 2;
        for i in 0..p.count {
            let v = p.v.get(i);
            let edge = p.v.get((i + 1) % p.count) - v;
            let start = self.from - v;
            if dot(p.n.get(i), start) > 0.0 {
                inside = false;
            }
            let along = max(0.0, min(1.0, dot(start, edge) / dot(edge, edge)));
            let offset = start - along * edge;
            if dot(offset, offset) < p.radius * p.radius {
                return true;
            }
        }
        inside
    }

    fn polygon(&mut self, p: &Poly) {
        let (mut lower, mut upper) = (f32::NEG_INFINITY, self.best);
        let mut normal = V2::ZERO;
        let mut near_edge = false;
        for i in 0..p.count {
            let n = p.n.get(i);
            let num = dot(n, p.v.get(i) - self.from);
            let den = dot(n, self.along);
            if den == 0.0 {
                if num < 0.0 {
                    let scale = p.v.get(i).x.abs().max(p.v.get(i).y.abs()).max(self.from.x.abs()).max(self.from.y.abs());
                    if num >= -1e-5 * scale {
                        near_edge = true;
                        break;
                    }
                    return;
                }
            } else if den < 0.0 && num < lower * den {
                lower = num / den;
                normal = n;
            } else if den > 0.0 && num < upper * den {
                upper = num / den;
            }
            if upper < lower {
                if lower - upper <= 1e-5 * lower.abs().max(upper.abs()).max(1.0) {
                    near_edge = true;
                    break;
                }
                return;
            }
        }
        if !near_edge && (upper - lower) <= 1e-5 * lower.abs().max(upper.abs()).max(1.0) {
            near_edge = true;
        }
        if near_edge {
            self.polygon_d2(p);
            return;
        }
        if lower >= 0.0 && upper > 0.0 && lower < self.best {
            self.meet(lower, normal);
        }
    }

    fn polygon_d2(&mut self, p: &Poly) {
        let (mut lower, mut upper) = (f64::NEG_INFINITY, f64::from(self.best));
        let mut normal = V2::ZERO;
        for i in 0..p.count {
            let n_v = p.n.get(i);
            let n = D2::from_v2(n_v);
            let num = n.dot(D2::from_v2(p.v.get(i)).sub(self.from_d));
            let den = n.dot(self.along_d);
            if den == 0.0 {
                if num < 0.0 {
                    return;
                }
            } else if den < 0.0 && num < lower * den {
                lower = num / den;
                normal = n_v;
            } else if den > 0.0 && num < upper * den {
                upper = num / den;
            }
            if upper < lower {
                return;
            }
        }
        if lower >= 0.0 && upper > 0.0 && lower < f64::from(self.best) {
            self.meet(lower as f32, normal);
        }
    }

    fn rounded(&mut self, p: &Poly) {
        for i in 0..p.count {
            self.circle(p.v.get(i), p.radius);
        }
        for i in 0..p.count {
            let n = p.n.get(i);
            let start = p.v.get(i) + p.radius * n;
            let end = p.v.get((i + 1) % p.count) + p.radius * n;
            let den = dot(n, self.along);
            if den.is_nan() || den >= 0.0 {
                continue;
            }
            let t = dot(n, start - self.from) / den;
            if t >= 0.0 && t < self.best {
                let edge = end - start;
                let u = dot(self.from + t * self.along - start, edge);
                if u >= 0.0 && u <= dot(edge, edge) {
                    self.meet(t, n);
                }
            }
        }
    }

    fn cast(mut self, p: &Poly) -> Option<(f32, V2)> {
        if p.count > 1 && p.radius > 0.0 && self.starts_in_rounded(p) {
            return None;
        }
        if p.count == 1 {
            self.circle(p.v.get(0), p.radius);
        } else if p.radius == 0.0 && p.count >= 3 {
            self.polygon(p);
        } else {
            self.rounded(p);
        }
        self.normal.map(|normal| (self.best, normal))
    }
}

impl World {
    pub fn ray_cast_closest(&self, p1: V2, p2: V2, mask: u32) -> Option<RayHit> {
        if !valid_vector(p1) || !valid_vector(p2) {
            return None;
        }
        let mut best: Option<RayHit> = None;
        for tree in [&self.static_tree, &self.dynamic_tree] {
            let max_fraction = best.map_or(1.0, |hit| hit.fraction);
            tree.ray_cast(p1, p2, max_fraction, |id, limit| match self.ray_cast_shape(id, p1, p2, mask, limit) {
                Some(hit) => {
                    best = Some(hit);
                    hit.fraction
                }
                None => -1.0,
            });
        }
        best
    }

    fn ray_cast_shape(&self, id: i32, p1: V2, p2: V2, mask: u32, limit: f32) -> Option<RayHit> {
        let shape = &self.shapes[id as usize];
        if shape.has(shape_flags::SENSOR) || shape.category & mask == 0 {
            return None;
        }
        let xf = self.sims[shape.body as usize].transform();
        let from = xf.inv_apply(p1);
        let from_d = inv_apply_d2(xf, p1);
        let to_d = inv_apply_d2(xf, p2);
        let ray = Ray {
            from,
            along: xf.inv_apply(p2) - from,
            from_d,
            along_d: to_d.sub(from_d),
            best: limit,
            normal: None,
        };
        let (fraction, normal) = ray.cast(&self.bodies().polygon(id))?;
        Some(RayHit {
            shape: id,
            body: shape.body,
            point: p1 + fraction * (p2 - p1),
            normal: rotate(xf.q, normal),
            fraction,
        })
    }

    pub fn query_point(&mut self, p: V2, mask: u32) -> Option<i32> {
        if !valid_vector(p) {
            return None;
        }
        let mut found = take(&mut self.query_results);
        found.clear();
        let bounds = Aabb { lower: p, upper: p };
        self.dynamic_tree.query(bounds, &mut found);
        self.static_tree.query(bounds, &mut found);
        let point = Vertices::from_points(&[p]);
        let mut best = None;
        for &id in found.as_slice() {
            let shape = &self.shapes[id as usize];
            if shape.category & mask == 0 {
                continue;
            }
            let sim = &self.sims[shape.body as usize];
            let polygon = self.bodies().polygon(id);
            let placed = polygon.v.transformed(sim.transform());
            let holds = placed.encloses(p, polygon.count)
                || distance(&placed, polygon.count, &point, 1).2 <= shape.radius;
            if holds && (best.is_none() || sim.is_dynamic()) {
                best = Some(shape.body);
            }
        }
        self.query_results = found;
        best
    }

    pub fn region(&mut self, lower: V2, upper: V2, limit: i32) -> Vec<i32> {
        self.region_where(lower, upper, limit, |_| true)
    }

    pub fn region_where(&mut self, lower: V2, upper: V2, limit: i32, keeps: impl Fn(i32) -> bool) -> Vec<i32> {
        let mut result = Vec::new();
        if !valid_vector(lower) || !valid_vector(upper) || limit <= 0 {
            return result;
        }
        let mut found = take(&mut self.query_results);
        found.clear();
        let bounds = Aabb { lower: vmin(lower, upper), upper: vmax(lower, upper) };
        self.dynamic_tree.query(bounds, &mut found);
        self.static_tree.query(bounds, &mut found);
        let world = self.bodies();
        for &id in found.as_slice() {
            let body = self.shapes[id as usize].body;
            let overlaps = world.shape_aabb(id, world.sim_of(id).transform()).overlaps(bounds);
            if overlaps && keeps(body) && !result.contains(&body) {
                result.push(body);
                if result.len() == limit as usize {
                    break;
                }
            }
        }
        self.query_results = found;
        result.sort_unstable();
        result
    }

    pub fn shape_cast(&mut self, geometry: &Geometry, xf: Transform, translation: V2, mask: u32) -> Option<(i32, f32)> {
        if !valid_vector(xf.p) || !valid_vector(xf.q) || !valid_vector(translation) {
            return None;
        }
        let hull = geometry.hull()?;
        if length_squared(translation) <= 0.0 {
            return None;
        }
        let mut vertices = Vertices::default();
        let (mut lo, mut hi) = (V2::splat(f32::INFINITY), V2::splat(f32::NEG_INFINITY));
        for (i, &p) in hull.points().iter().enumerate() {
            let vertex = rotate(xf.q, p);
            vertices.set(i, vertex);
            lo = vmin(lo, vertex);
            hi = vmax(hi, vertex);
        }
        let cast = ShapeCast::new(&vertices, hull.points().len(), hull.radius, xf.p, translation);
        let bounds = Aabb {
            lower: xf.p + lo + vmin(V2::ZERO, translation),
            upper: xf.p + hi + vmax(V2::ZERO, translation),
        };
        let mut found = take(&mut self.query_results);
        found.clear();
        self.static_tree.query(bounds.inflated(hull.radius), &mut found);
        self.dynamic_tree.query(bounds.inflated(hull.radius), &mut found);
        let mut best: Option<(i32, f32)> = None;
        for &id in found.as_slice() {
            let shape = &self.shapes[id as usize];
            if shape.category & mask == 0 || shape.has(shape_flags::SENSOR) {
                continue;
            }
            let transform = self.sims[shape.body as usize].transform();
            let limit = best.map_or(1.0, |(_, fraction)| fraction);
            if let Some((fraction, _)) = cast.hit(&self.bodies().polygon(id), transform, limit) {
                best = Some((shape.body, fraction));
                if fraction == 0.0 {
                    break;
                }
            }
        }
        self.query_results = found;
        best
    }
}
