use loom_physics_2d::admission::{valid, valid_vector};
use loom_physics_2d::collision::segment_distance;
use loom_physics_2d::contact_softness::ContactSoftness;
use loom_physics_2d::geometry::{Geometry, convex_hull};
use loom_physics_2d::lanes::{F4, mad, nmad, step, transpose};
use loom_physics_2d::math::*;

use crate::replay::Output;
use crate::script::Input;
use crate::{pair, workers};

fn lanes(input: &mut Input) -> F4 {
    F4(std::array::from_fn(|_| input.f32()))
}

fn write_lanes(out: &mut Output, lanes: F4) {
    lanes.0.into_iter().for_each(|lane| out.f32(lane));
}

fn write_bounds(out: &mut Output, bounds: Aabb) {
    out.v2(bounds.lower);
    out.v2(bounds.upper);
}

fn math(input: &mut Input, out: &mut Output) {
    let (a, b, c, d) = (input.v2(), input.v2(), input.v2(), input.v2());
    let t = input.f32();
    out.f32(min(a.x, b.x));
    out.f32(max(a.x, b.x));
    out.v2(vmin(a, b));
    out.v2(vmax(a, b));
    out.f32(dot(a, b));
    out.f32(cross(a, b));
    out.v2(cross_sv(t, a));
    out.v2(cross_vs(a, t));
    out.f32(length_squared(a));
    out.f32(length(a));
    out.v2(left_perp(a));
    out.v2(right_perp(a));
    out.v2(normalize(a));
    out.v2(rotate(a, b));
    out.v2(inv_rotate(a, b));
    out.v2(mul_rot(a, b));
    out.v2(inv_mul_rot(a, b));
    out.v2(rotation(t));
    out.f32(angle(a));
    out.v2(integrate_rotation(a, t));
    out.f32(relative_angle(b, a));
    out.v2(nlerp_rotation(a, b, t));
    out.v2(even_rotation(a, b, t));
    let x = Transform { p: c, q: a };
    let y = Transform { p: d, q: b };
    out.f32(x.angle());
    out.v2(x.apply(d));
    out.v2(x.inv_apply(d));
    let z = inv_mul_transforms(x, y);
    out.v2(z.p);
    out.v2(z.q);
    let bounds = Aabb { lower: a, upper: b };
    let other = Aabb { lower: c, upper: d };
    out.bool(bounds.overlaps(other));
    out.bool(bounds.contains(other));
    write_bounds(out, bounds.union(other));
    out.f32(bounds.cost());
    write_bounds(out, bounds.inflated(t));
    let sd = segment_distance(a, b, c, d);
    out.v2(sd.c1);
    out.v2(sd.c2);
    out.f32(sd.f1);
    out.f32(sd.f2);
    out.f32(sd.distance_squared);
}

fn lane_steps(input: &mut Input, out: &mut Output) {
    let (a, b, c, d) = (lanes(input), lanes(input), lanes(input), lanes(input));
    write_lanes(out, a + b);
    write_lanes(out, a - b);
    write_lanes(out, a * b);
    write_lanes(out, a / b);
    write_lanes(out, -a);
    write_lanes(out, a.min(b));
    write_lanes(out, a.max(b));
    write_lanes(out, step(a, b));
    write_lanes(out, a.clamp(b, c));
    write_lanes(out, mad(a, b, c));
    write_lanes(out, nmad(a, b, c));
    for column in transpose([a, b, c, d]) {
        write_lanes(out, column);
    }
    let soft = ContactSoftness::new(a.0[0], b.0[0], c.0[0]);
    out.f32(soft.bias_rate);
    out.f32(soft.mass_scale);
    out.f32(soft.impulse_scale);
}

fn validation(input: &mut Input, out: &mut Output) {
    let def = input.settings();
    out.bool(valid(def.gravity.x));
    out.bool(valid_vector(def.gravity));
    let v = def.validated();
    out.v2(v.gravity);
    out.f32(v.contact_hertz);
    out.f32(v.contact_damping_ratio);
    out.f32(v.joint_hertz);
    out.f32(v.joint_damping_ratio);
    out.f32(v.contact_push_max_velocity);
    out.f32(v.restitution_threshold);
    out.f32(v.max_linear_speed);
    out.f32(v.sleep_threshold);
    out.f32(v.time_to_sleep);
    out.i32(v.max_bodies as i32);
    out.i32(v.workers as i32);
    out.bool(v.enable_sleep);
    out.bool(v.enable_continuous);
}

fn shapes(input: &mut Input, out: &mut Output) {
    let g = input.geometry();
    let density = input.f32();
    let local = input.v2();
    if let Geometry::Polygon { points, .. } = &g {
        let raw = convex_hull(points);
        out.count(raw.len());
        for p in raw {
            out.v2(p);
        }
    }
    let hull = g.hull();
    out.bool(hull.is_some());
    if let Some(h) = hull {
        out.count(h.points().len());
        out.f32(h.radius);
        out.v2(h.centroid);
        let mass = h.mass(density);
        out.f32(mass.mass);
        out.v2(mass.center);
        out.f32(mass.inertia);
        let (min, max) = h.extents(local);
        out.f32(min);
        out.f32(max);
        for (&p, &n) in h.points().iter().zip(h.normals()) {
            out.v2(p);
            out.v2(n);
        }
    }
}

pub fn answer(kind: u32, words: &[u32]) -> Vec<u32> {
    let mut input = Input { words, failed: false };
    let mut out = Output::default();
    match kind {
        1 => math(&mut input, &mut out),
        2 => lane_steps(&mut input, &mut out),
        3 => validation(&mut input, &mut out),
        4 => shapes(&mut input, &mut out),
        5 => pair::run(&mut input, &mut out),
        _ => workers::run(kind, &mut input, &mut out),
    }
    assert!(!input.failed && input.words.is_empty(), "kind {kind}");
    out.words
}
