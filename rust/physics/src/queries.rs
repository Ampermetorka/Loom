use crate::admission::{valid_f32, valid_quat, valid_v3};
use crate::distance::p3_distance_default;
use crate::heightfield::TriangleRay;
use crate::heightfield_collision::{shape_proxy as hf_shape_proxy, visit_heightfield_proxies};
use crate::math::{AABB_MARGIN, Aabb, D3, LINEAR_SLOP, Transform, V3, inv_rotate, rotate};
use crate::shapes::{Proxy, ShapeKind};
use crate::tree::TreePath;
use crate::world::World;
use crate::world_types::{ParticleColliderInfo, QueryShape, RayHit, ShapeCastHit, ShapeFlags};

#[inline(always)]
fn query_shape_is_valid(shape: QueryShape) -> bool {
    match shape {
        QueryShape::Sphere { radius } => radius >= 0.0 && valid_f32(radius),
        QueryShape::Box { half_extents } => {
            half_extents.x >= 0.0
                && half_extents.y >= 0.0
                && half_extents.z >= 0.0
                && valid_v3(half_extents)
        }
        QueryShape::Capsule {
            half_height,
            radius,
        } => {
            half_height >= 0.0 && radius >= 0.0 && valid_f32(half_height) && valid_f32(radius)
        }
    }
}

#[inline(always)]
fn query_proxy(shape: QueryShape) -> Proxy<'static> {
    match shape {
        QueryShape::Sphere { radius } => Proxy::point(V3::ZERO, radius.max(0.0)),
        QueryShape::Capsule {
            half_height,
            radius,
        } => Proxy::segment(
            V3::new(0.0, half_height, 0.0),
            V3::new(0.0, -half_height, 0.0),
            radius.max(0.0),
        ),
        QueryShape::Box { half_extents } => Proxy::from_box(half_extents),
    }
}

impl World {
    pub fn ray_cast_closest(&self, from: V3, to: V3, mask: u32) -> Option<RayHit> {
        if !valid_v3(from) || !valid_v3(to) {
            return None;
        }
        let path = TreePath::ray(from, to);
        let mut best: Option<RayHit> = None;
        let mut limit: f32 = 1.0;
        for pass in 0..2 {
            let tree = if pass == 0 {
                &self.static_tree
            } else {
                &self.dynamic_tree
            };
            let mut i = tree.root;
            while let Some(s) = tree.next_crossing(&mut i, &path, limit) {
                let sh = &self.shapes[s as usize];
                if (sh.flags & ShapeFlags::SENSOR) != 0 || (sh.category & mask) == 0 {
                    continue;
                }
                if let Some(hit) = self.ray_cast_shape(s, from, to, limit) {
                    limit = hit.fraction;
                    best = Some(hit);
                }
            }
        }
        best
    }

    fn ray_cast_shape(&self, s: i32, p1: V3, p2: V3, max_f: f32) -> Option<RayHit> {
        let sh = self.shapes[s as usize];
        let xf = self.sims[sh.body as usize].transform().mul(sh.local);
        let a = xf.inv_apply(p1);
        let b = xf.inv_apply(p2);
        let hit_at = |t: f64, normal: V3| -> RayHit {
            let start = p1.to_d3();
            let point = (start + (p2.to_d3() - start) * t).to_v3();
            RayHit {
                shape: s,
                body: sh.body,
                point,
                normal: rotate(xf.q, normal),
                fraction: t as f32,
            }
        };
        match sh.kind {
            ShapeKind::Sphere | ShapeKind::Capsule => {
                let origin = a.to_d3();
                let direction = b.to_d3() - origin;
                let radius = sh.radius as f64;
                let mut limit = max_f as f64;
                let mut best_n = V3::ZERO;
                let mut hit = false;
                let mut intersect = |offset: D3, motion: D3, side: bool| {
                    let length_squared = motion.len_sq();
                    if !(length_squared > 0.0) {
                        return;
                    }
                    let discriminant =
                        radius * radius * length_squared - offset.cross(motion).len_sq();
                    if !(discriminant >= 0.0) {
                        return;
                    }
                    let t = (-offset.dot(motion) - discriminant.sqrt()) / length_squared;
                    if !(t >= 0.0 && t < limit) {
                        return;
                    }
                    if side && (origin.y + t * direction.y).abs() > sh.half_height as f64 {
                        return;
                    }
                    limit = t;
                    best_n = (offset + motion * t).to_v3().norm_or_zero();
                    hit = true;
                };
                if sh.kind == ShapeKind::Sphere {
                    intersect(origin, direction, false);
                } else {
                    let height = sh.half_height as f64;
                    let axis_point = D3::new(0.0, origin.y.max(-height).min(height), 0.0);
                    if (origin - axis_point).len_sq() < radius * radius {
                        return None;
                    }
                    intersect(origin - D3::new(0.0, height, 0.0), direction, false);
                    intersect(origin + D3::new(0.0, height, 0.0), direction, false);
                    intersect(
                        D3::new(origin.x, 0.0, origin.z),
                        D3::new(direction.x, 0.0, direction.z),
                        true,
                    );
                }
                if !hit {
                    return None;
                }
                return Some(hit_at(limit, best_n));
            }
            ShapeKind::Poly => {
                let poly = self.polys[sh.poly as usize];
                let p_start = poly.plane_start as usize;
                let origin = a.to_d3();
                let direction = b.to_d3() - origin;
                let mut lower = f64::NEG_INFINITY;
                let mut upper = max_f as f64;
                let mut normal = V3::ZERO;
                for f in 0..(poly.f_count as usize) {
                    let pl = self.poly_planes[p_start + f];
                    let n = pl.xyz();
                    let num = pl.0[3] as f64 - n.to_d3().dot(origin);
                    let den = n.to_d3().dot(direction);
                    if den == 0.0 {
                        if num < 0.0 {
                            return None;
                        }
                    } else if den < 0.0 && num < lower * den {
                        lower = num / den;
                        normal = n;
                    } else if den > 0.0 && num < upper * den {
                        upper = num / den;
                    }
                    if upper < lower {
                        return None;
                    }
                }
                (lower >= 0.0 && upper > 0.0 && lower < max_f as f64)
                    .then(|| hit_at(lower, normal))
            }
            ShapeKind::Triangle => {
                let ray = TriangleRay::new(a, b)?;
                let v_start = self.polys[sh.poly as usize].v_start as usize;
                let v0 = self.poly_verts[v_start];
                let v1 = self.poly_verts[v_start + 1];
                let v2 = self.poly_verts[v_start + 2];
                if !ray.crosses(ray.project(v0), ray.project(v1), ray.project(v2)) {
                    return None;
                }
                let (fraction, normal) = ray.meet(v0, v1, v2, max_f as f64)?;
                return Some(hit_at(fraction, normal));
            }
            ShapeKind::Heightfield => {
                let ray = TriangleRay::new(a, b)?;
                let idx = sh.poly as usize;
                if idx >= self.heightfields.len() {
                    return None;
                }
                let (patch, samples_arc) = self.heightfields[idx].as_ref()?;
                let guard = samples_arc.read().unwrap();
                let (fraction, normal) = patch.meet(&guard, &ray, max_f as f64)?;
                return Some(hit_at(fraction, normal));
            }
        }
    }

    fn visit_shape_proxies(
        &self,
        id: i32,
        bounds: impl FnOnce() -> Aabb,
        translation: V3,
        mut visit: impl FnMut(Proxy<'_>),
    ) {
        let sh = &self.shapes[id as usize];
        if sh.kind != ShapeKind::Heightfield {
            let rows = self.geometry_rows();
            visit(hf_shape_proxy(sh, &self.polys, rows, 1.0));
            return;
        }
        let idx = sh.poly as usize;
        if idx >= self.heightfields.len() {
            return;
        }
        let Some((patch, samples_arc)) = &self.heightfields[idx] else {
            return;
        };
        let guard = samples_arc.read().unwrap();
        visit_heightfield_proxies(patch, &guard, bounds(), translation, |tri| visit(tri));
    }

    pub fn overlap(&self, shape: QueryShape, at: Transform, mask: u32, results: &mut Vec<i32>) {
        results.clear();
        if !query_shape_is_valid(shape) || !valid_v3(at.p) || !valid_quat(at.q) {
            return;
        }
        let proxy = query_proxy(shape);
        let box_aabb = proxy.bounds(at);
        let mut visit = |s: i32| {
            let sh = &self.shapes[s as usize];
            if (sh.category & mask) == 0 {
                return;
            }
            let other = self.sims[sh.body as usize].transform().mul(sh.local);
            let mut overlaps = false;
            self.visit_shape_proxies(
                s,
                || proxy.bounds(other.inv_mul(at)),
                V3::ZERO,
                |target| {
                    if overlaps {
                        return;
                    }
                    let out = p3_distance_default(&proxy, &target, at.inv_mul(other));
                    overlaps = out.overlap || out.distance <= 0.0;
                },
            );
            if overlaps {
                results.push(s);
            }
        };
        self.static_tree.visit(box_aabb, &mut visit);
        self.dynamic_tree.visit(box_aabb, &mut visit);
        results.sort_unstable();
    }

    pub fn shape_cast(
        &self,
        shape: QueryShape,
        from: Transform,
        translation: V3,
        mask: u32,
    ) -> Option<ShapeCastHit> {
        self.shape_cast_filtered(shape, from, translation, mask, false, -1)
    }

    pub fn shape_cast_filtered(
        &self,
        shape: QueryShape,
        from: Transform,
        translation: V3,
        mask: u32,
        ignoring_separating_initial_hits: bool,
        ignoring: i32,
    ) -> Option<ShapeCastHit> {
        if !valid_v3(translation)
            || !valid_v3(from.p)
            || !valid_quat(from.q)
            || !query_shape_is_valid(shape)
        {
            return None;
        }
        let proxy = query_proxy(shape);
        let start = proxy.bounds(from);
        let box_aabb = start.union(Aabb::new(
            start.lower + translation,
            start.upper + translation,
        ));
        let len = translation.len();
        if !(len > 1e-9) {
            return None;
        }
        let mut best: Option<ShapeCastHit> = None;
        let middle = start.center();
        let reach = box_aabb.lower.abs().max(box_aabb.upper.abs());
        let margin = AABB_MARGIN + 8.0 * f32::EPSILON * reach.max_component();
        let path = TreePath::new(
            middle,
            middle + translation,
            start.inflated(margin).extents(),
        );
        for pass in 0..2 {
            let tree = if pass == 0 {
                &self.static_tree
            } else {
                &self.dynamic_tree
            };
            let mut i = tree.root;
            while let Some(s) = tree.next_crossing(
                &mut i,
                &path,
                best.map_or(1.0, |h| h.fraction),
            ) {
                let sh = &self.shapes[s as usize];
                if !sh.fat.overlaps(box_aabb)
                    || sh.body == ignoring
                    || (sh.category & mask) == 0
                    || (sh.flags & ShapeFlags::SENSOR) != 0
                {
                    continue;
                }
                let other = self.sims[sh.body as usize].transform().mul(sh.local);
                self.visit_shape_proxies(
                    s,
                    || proxy.bounds(other.inv_mul(from)).inflated(LINEAR_SLOP),
                    inv_rotate(other.q, translation),
                    |other_proxy| {
                        let mut t: f32 = 0.0;
                        let limit = best.map_or(1.0, |h| h.fraction);
                        for _ in 0..30 {
                            let cur = Transform::new(from.p + translation * t, from.q);
                            let out = p3_distance_default(&proxy, &other_proxy, cur.inv_mul(other));
                            if out.overlap || out.distance <= LINEAR_SLOP {
                                if t <= limit {
                                    let n = rotate(cur.q, out.normal);
                                    if t == 0.0
                                        && ignoring_separating_initial_hits
                                        && translation.dot(n) <= 1e-5 * len
                                    {
                                        return;
                                    }
                                    best = Some(ShapeCastHit {
                                        shape: s,
                                        body: sh.body,
                                        point: cur.apply(out.point_b),
                                        normal: -n,
                                        fraction: t,
                                    });
                                }
                                return;
                            }
                            let n = rotate(cur.q, out.normal);
                            let approach = translation.dot(n);
                            if approach <= 1e-9 {
                                return;
                            }
                            t += (out.distance - 0.5 * LINEAR_SLOP) / approach;
                            if t > limit {
                                return;
                            }
                        }
                    },
                );
            }
        }
        best
    }

    #[inline(always)]
    pub fn body_owning_shape(&self, shape: i32) -> i32 {
        self.shape_body(shape)
    }

    pub fn particle_colliders(
        &self,
        limit: usize,
        include_sensors: bool,
    ) -> Vec<ParticleColliderInfo> {
        if limit == 0 {
            return Vec::new();
        }
        let mut output = Vec::new();
        for (i, shape) in self.shapes.iter().enumerate() {
            if (shape.flags & ShapeFlags::ALIVE) == 0 || shape.mask == 0 {
                continue;
            }
            let sensor = (shape.flags & ShapeFlags::SENSOR) != 0;
            if sensor && !include_sensors {
                continue;
            }
            let mut pose = self.shape_transform(i as i32, self.sims[shape.body as usize].transform());
            let mut radius: f32 = 0.0;
            let half = match shape.kind {
                ShapeKind::Sphere | ShapeKind::Capsule => {
                    radius = shape.radius;
                    V3::new(0.0, shape.half_height, 0.0)
                }
                ShapeKind::Poly | ShapeKind::Triangle | ShapeKind::Heightfield => {
                    let box_aabb = self.local_bounds(shape.kind, shape.poly);
                    pose.p = pose.apply(box_aabb.center());
                    box_aabb.extents()
                }
            };
            output.push(ParticleColliderInfo {
                pose,
                half,
                radius,
                category: shape.category,
                mask: shape.mask,
                sensor,
                body: shape.body,
            });
            if output.len() >= limit {
                break;
            }
        }
        output
    }
}
