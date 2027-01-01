pub(crate) mod character;
pub(crate) mod constraints;
mod ground;
pub(crate) mod vehicle;
use super::*;
use loom_game::FixedClock;
use loom_physics::{
    deformables::{ParticleCollider, ParticleSensor},
    fields::{Field, acceleration},
    heightfield::HeightSamples,
    limits::Limits as BodyLimits,
    math::{M3, Quat, Transform, V3, inv_rotate, quat_axis_angle, rotate},
    shapes::Geometry,
    world::World,
    world_types::{BodyDef, BodyType, QueryShape, ShapeDef, WorldDef},
};
use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};
use vehicle::{Suspension, Vehicle, WheelSpec};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Form {
    Box,
    Sphere,
    Capsule,
    Cylinder,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Spec {
    pub character: Option<character::Settings>,
    pub drag: bool,
    pub breaks: f32,
    pub suspension: Option<Suspension>,
    pub mass: Option<f32>,
    pub inertia: Option<V3>,
    pub body: BodyDef,
    pub shape: ShapeDef,
    pub form: Form,
    pub explicit_form: Option<Form>,
    pub scale: V,
    pub size: V,
}

struct Live {
    id: Id,
    key: u64,
    handle: i32,
    spec: Spec,
    character: Option<character::Character>,
    driven: bool,
    awake: bool,
    base: Transform,
    place: Matrix,
    ground: Option<(Arc<RwLock<HeightSamples>>, Vec<i32>)>,
}

impl Live {
    fn follows(&self) -> bool {
        self.spec.body.body_type == BodyType::Kinematic && !self.driven
    }

    fn way_to(&self, world: &World, place: Matrix) -> (V3, V3) {
        let now = world.transform(self.handle);
        let turn = quat_axis_angle(rotation(place) * now.q.conjugate());
        let turn = if turn.len() > 1e-6 { turn } else { V3::ZERO };
        (V3::from_array(xyz(place[3])) - now.p, turn)
    }
}

pub(crate) const HANDLERS: [&str; 7] = [
    "physicsContactBegin3d",
    "physicsContactEnd3d",
    "physicsContactImpulse3d",
    "physicsSensorEnter3d",
    "physicsSensorExit3d",
    "physicsWake3d",
    "physicsSleep3d",
];

pub(crate) struct Note {
    pub handler: &'static str,
    pub bodies: Vec<Option<Id>>,
    pub impulse: Option<f32>,
}

#[derive(Default)]
pub(crate) struct Reports {
    #[cfg(test)]
    collections: usize,
    pub heard: Vec<&'static str>,
    pub notes: Vec<Note>,
    pub collisions: Vec<(Id, Id, f32)>,
    pub sensors: Vec<(Id, Id)>,
    pub arrivals: Vec<Id>,
    pub broken: Vec<(Id, &'static str, f32)>,
    pub settled: bool,
}

impl Reports {
    fn note(&mut self, handler: &'static str, bodies: &[Option<Id>], impulse: Option<f32>) {
        if self.notes.len() < 16 && self.heard.contains(&handler) {
            self.notes.push(Note { handler, bodies: bodies.to_vec(), impulse });
        }
    }

    fn note_break(&mut self, id: Id, kind: &'static str, impulse: f32) {
        if self.broken.len() < 16 { self.broken.push((id, kind, impulse)); }
    }

    fn collect(&mut self, world: &World, live: &[Live]) {
        #[cfg(test)]
        {
            self.collections += 1;
        }
        let owner = |h| live.iter().find(|b| b.handle == h).map(|b| b.id);
        if !self.heard.is_empty() {
            for event in world.end_contact_events() {
                self.note("physicsContactEnd3d", &[event.body_a, event.body_b].map(owner), None);
            }
            let sensors = [
                ("physicsSensorEnter3d", world.sensor_begin_events()),
                ("physicsSensorExit3d", world.sensor_end_events()),
            ];
            for (handler, events) in sensors {
                for event in events {
                    let (a, b) = (owner(event.body_a), owner(event.body_b));
                    self.note(handler, &if world.is_sensor(event.shape_a) { [a, b] } else { [b, a] }, None);
                }
            }
            for &event in world.begin_contact_events() {
                let bodies = [event.body_a, event.body_b].map(owner);
                self.note("physicsContactBegin3d", &bodies, Some(world.contact_impulse(event)));
            }
            world.visit_contact_impulses(|a, b, impulse| {
                self.note("physicsContactImpulse3d", &[a, b].map(owner), Some(impulse));
            });
        }
        for event in world.begin_contact_events().iter().take(16 - self.collisions.len()) {
            if let (Some(a), Some(b)) = (owner(event.body_a), owner(event.body_b)) {
                self.collisions.push((a, b, event.speed));
            }
        }
        for event in world.sensor_begin_events().iter().take(16 - self.sensors.len()) {
            if let (Some(a), Some(b)) = (owner(event.body_a), owner(event.body_b)) {
                self.sensors.push(if world.is_sensor(event.shape_a) { (a, b) } else { (b, a) });
            }
        }
    }
}

struct Grab {
    handle: i32,
    depth: f32,
    anchor: V3,
    target: V3,
}

impl Grab {
    fn apply(&self, world: &mut World) {
        let pose = world.transform(self.handle);
        let point = pose.p + rotate(pose.q, self.anchor);
        let a = (self.target - point) * 320. - world.linear_velocity(self.handle) * 28.;
        let magnitude = a.len();
        if magnitude > 0.001 {
            let factor = (700. / magnitude).min(1.) * world.mass(self.handle);
            world.apply_force(self.handle, a * factor, Some(point));
        }
    }
}

#[derive(Default)]
pub(crate) struct Bodies {
    grab: Option<Grab>,
    pub reports: Reports,
    pub contacts: bool,
    pub specs: HashMap<u64, Spec>,
    pub forms: HashMap<u64, Form>,
    pub constraints: constraints::Constraints,
    pub wheels: HashMap<u64, WheelSpec>,
    vehicles: std::collections::BTreeMap<i32, Vehicle>,
    old_wheels: Vec<Id>,
    pub gravity: V,
    pub fields: Vec<Field>,
    world: Option<Box<World>>,
    live: Vec<Live>,
    followers: usize,
    handles: HashMap<u64, i32>,
    clock: Option<FixedClock>,
    tick_every: i64,
    tick_time: Option<f64>,
    stepped: bool,
    time: f32,
}

pub(crate) fn rotation(world: Matrix) -> Quat {
    let [x, y, z, w] = loom_terrain_particles::rig_math::rotation(world);
    Quat::new(x, y, z, w)
}

fn interpolated_pose(world: &World, handle: i32, alpha: f32) -> Transform {
    #[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
    if let Some(body) = world.sims.get(handle as usize) {
        let q = frame_rotation(body.q0, body.q, alpha);
        let center = body.c0 + (body.c - body.c0) * alpha;
        return Transform::new(center - loom_physics::math::rotate(q, body.local_center), q);
    }
    world.interpolated_transform(handle, alpha)
}

fn matrix(pose: Transform, size: V) -> Matrix {
    let mut m = IDENTITY;
    #[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
    let axes = crate::apple_math::rotation_axes([pose.q.x, pose.q.y, pose.q.z, pose.q.w]);
    #[cfg(not(all(target_vendor = "apple", target_arch = "aarch64")))]
    let axes = loom_physics::math::M3::from_quat(pose.q)
        .cols
        .map(V3::to_array);
    for ((col, axis), s) in m.iter_mut().zip(axes).zip(size) {
        col[..3].copy_from_slice(&scale(axis, s));
    }
    m[3][..3].copy_from_slice(&pose.p.to_array());
    m
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BodyPiece {
    pub world: Matrix,
    pub size: V,
    pub lo: V,
    pub hi: V,
    pub kind: u8,
}

pub fn frame_rotation(start: Quat, end: Quat, alpha: f32) -> Quat {
    #[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
    {
        let components = |q: Quat| [q.x, q.y, q.z, q.w];
        let [x, y, z, w] = crate::apple_math::interpolate_rotation(components(start), components(end), alpha);
        Quat::new(x, y, z, w)
    }
    #[cfg(not(all(target_vendor = "apple", target_arch = "aarch64")))]
    Quat::slerp(start, end, alpha)
}

pub(crate) type Part = (V3, V, Quat, Form);

impl BodyPiece {
    pub(crate) fn part(&self, inverse: Matrix) -> Option<Part> {
        let mut instance = self.world;
        for (column, scale) in instance.iter_mut().zip(self.size) {
            *column = column.map(|v| v * scale);
        }
        let rel = multiply(inverse, instance);
        let lens = [0, 1, 2].map(|i| length(xyz(rel[i])));
        if !lens.iter().all(|&v| v.is_finite() && v > 1e-6) {
            return None;
        }
        let mid = scale(add(self.lo, self.hi), 0.5);
        let center = V3::from_array(xyz(transform(rel, point(mid))));
        let half = mul(scale(sub(self.hi, self.lo), 0.5), lens);
        #[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
        let rot = {
            let [x, y, z, w] = crate::apple_math::local_rotation(rel, lens);
            Quat::new(x, y, z, w)
        };
        #[cfg(not(all(target_vendor = "apple", target_arch = "aarch64")))]
        let rot = rotation(rel);
        let form = match self.kind {
            1 => Form::Sphere,
            2 => Form::Cylinder,
            _ => Form::Box,
        };
        Some(thick_part(center, half, rot, form))
    }

    pub(crate) fn hull(&self, vertices: &[loom_terrain_particles::Vertex], half: V, limit: usize) -> Geometry {
        let middle = scale(add(self.lo, self.hi), 0.5);
        let extent = sub(self.hi, self.lo);
        let size = [0, 1, 2].map(|i| if extent[i] > 1e-6 { half[i] * 2. / extent[i] } else { 1. });
        let mut best = [f32::MIN; 26];
        let mut support = [V3::ZERO; 26];
        let directions: [V3; 26] = std::array::from_fn(|i| {
            let i = (i + usize::from(i >= 13)) as i32;
            V3::new((i / 9 - 1) as f32, (i / 3 % 3 - 1) as f32, (i % 3 - 1) as f32).normalize()
        });
        for v in vertices {
            let point = V3::from_array(mul(sub(v.position, middle), size));
            for (i, axis) in directions.iter().enumerate() {
                let distance = point.dot(*axis);
                if distance > best[i] {
                    best[i] = distance;
                    support[i] = point;
                }
            }
        }
        let mut points = Vec::<V3>::with_capacity(limit.min(support.len()));
        if !vertices.is_empty() {
            for point in support {
                if points.iter().all(|&p| (p - point).len_sq() >= 1e-8) {
                    points.push(point);
                    if points.len() >= limit { break }
                }
            }
        }
        Geometry::Hull { points }
    }
}

fn thick_part(mut center: V3, mut half: V, rot: Quat, form: Form) -> Part {
    for a in 0..3 {
        if !matches!(form, Form::Sphere) && half[a] < 0.05 {
            let axis = rotate(
                rot,
                V3::new(
                    f32::from(u8::from(a == 0)),
                    f32::from(u8::from(a == 1)),
                    f32::from(u8::from(a == 2)),
                ),
            );
            center = center - axis * (0.05 - half[a]);
            half[a] = 0.05;
        }
    }
    (center, half, rot, form)
}

pub(crate) fn merge_parts(parts: &mut Vec<Part>, explicit: Option<Form>) {
    if let Some(explicit) = explicit
        && !parts.is_empty()
    {
        if parts.len() == 1 {
            parts[0].3 = explicit;
        } else {
            let mut lo = V3::new(f32::MAX, f32::MAX, f32::MAX);
            let mut hi = V3::new(-f32::MAX, -f32::MAX, -f32::MAX);
            for &(center, half, rot, _) in parts.iter() {
                let r = M3::from_quat(rot).cols;
                let extent = V3::new(
                    r[0].x.abs() * half[0] + r[1].x.abs() * half[1] + r[2].x.abs() * half[2],
                    r[0].y.abs() * half[0] + r[1].y.abs() * half[1] + r[2].y.abs() * half[2],
                    r[0].z.abs() * half[0] + r[1].z.abs() * half[1] + r[2].z.abs() * half[2],
                );
                lo = lo.min(center - extent);
                hi = hi.max(center + extent);
            }
            parts.clear();
            parts.push(((lo + hi) * 0.5, ((hi - lo) * 0.5).to_array(), Quat::IDENTITY, explicit));
        }
    }
}

pub(crate) fn add_parts(world: &mut World, handle: i32, parts: &[Part], base: ShapeDef, custom: Option<Geometry>) -> bool {
    let added = if parts.len() > 1 {
        let shapes: Vec<_> = parts
            .iter()
            .map(|&(center, half, rot, form)| {
                let mut shape = base;
                shape.position = center;
                shape.rotation = rot;
                (form.geometry(half, world.def.limits), shape)
            })
            .collect();
        world
            .add_shapes(handle, &shapes)
            .into_iter()
            .filter(|&id| id >= 0)
            .count()
    } else if let Some(&(center, half, rot, form)) = parts.first() {
        let mut shape = base;
        shape.position = center;
        shape.rotation = rot;
        usize::from(world.add_shape(handle, &custom.unwrap_or_else(|| form.geometry(half, world.def.limits)), shape) >= 0)
    } else {
        0
    };
    if added == 0 {
        let mut shape = base;
        shape.position = V3::ZERO;
        shape.rotation = Quat::IDENTITY;
        let fallback = Geometry::Box {
            half_extents: V3::new(0.05, 0.05, 0.05),
        };
        if world.add_shape(handle, &fallback, shape) < 0 {
            return false;
        }
    }
    true
}

impl Form {
    fn geometry(self, h: V, limits: BodyLimits) -> Geometry {
        let [x, y, z] = h.map(|a| a.min(limits.max_extent));
        match self {
            Form::Box => Geometry::Box {
                half_extents: V3::new(x, y, z),
            },
            Form::Sphere => Geometry::Sphere {
                radius: ((x + y + z) / 3.).max(0.005),
            },
            Form::Capsule => Geometry::Capsule {
                radius: x.max(z),
                half_height: (y - x.max(z)).max(0.),
            },
            Form::Cylinder => {
                let count = (limits.max_hull_points / 2).clamp(6, 16);
                let mut points = Vec::with_capacity(count * 2);
                for i in 0..count {
                    let angle = i as f32 / count as f32 * 2. * PI;
                    for b in [-y, y] {
                        points.push(V3::new(angle.cos() * x, b, angle.sin() * z));
                    }
                }
                Geometry::Hull { points }
            }
        }
    }
}

impl Trust {
    pub(crate) fn body_limits(self) -> BodyLimits {
        match self {
            Trust::App => BodyLimits::APP,
            Trust::User => BodyLimits::USER,
            Trust::Untrusted => BodyLimits::UNTRUSTED,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct BodyState {
    pub position: V,
    pub center: V,
    pub rotation: V4,
    pub velocity: V,
    pub spin: V,
    pub forward: V,
    pub up: V,
    pub right: V,
    pub mass: f32,
    pub awake: bool,
}

impl Snapshot<'_> {
    pub fn is_awake(&self) -> bool {
        self.data.physics_awake
    }

    pub fn has_bodies(&self) -> bool {
        !self.data.bodies.live.is_empty()
    }

    pub(crate) fn fixed_time(&self) -> f64 {
        let bodies = &self.data.bodies;
        bodies
            .tick_time
            .unwrap_or_else(|| bodies.clock.as_ref().map_or(0., FixedClock::time))
    }
    pub(crate) fn shape_cast(
        &self,
        radius: f32,
        start: V3,
        end: V3,
        mask: u32,
    ) -> Option<(Id, f32, V3)> {
        let bodies = &self.data.bodies;
        let d = end - start;
        if d.len() <= 0. || d.len() >= 10_000. {
            return None;
        }
        let shape = QueryShape::Sphere {
            radius: radius.clamp(0.001, 100.),
        };
        let hit = bodies.world.as_ref()?.shape_cast(
            shape,
            Transform::new(start, Quat::IDENTITY),
            d,
            mask,
        )?;
        let owner = bodies.live.iter().find(|item| item.handle == hit.body)?;
        Some((owner.id, hit.fraction, hit.normal))
    }
    pub(crate) fn contacts(&self, id: Id, mut push: impl FnMut(Option<Id>, V, V, f32)) {
        let bodies = &self.data.bodies;
        let Some(world) = bodies.world.as_ref() else {
            return;
        };
        let Some(&handle) = self.key(id).and_then(|key| bodies.handles.get(&key)) else {
            return;
        };
        let mut count = 0;
        world.visit_touching(handle, |other, normal, point, impulse| {
            if count < 16 {
                let target = bodies
                    .live
                    .iter()
                    .find(|item| item.handle == other)
                    .map(|item| item.id);
                push(target, normal.to_array(), point.to_array(), impulse);
                count += 1;
            }
        })
    }

    pub(crate) fn grounded(&self, id: Id) -> Option<bool> {
        let key = self.key(id)?;
        let item = self.data.bodies.live.iter().find(|item| item.key == key)?;
        item.character.as_ref().map(|c| c.grounded())
    }

    pub(crate) fn overlap_sphere(&self, centre: V, radius: f32, mask: u32) -> impl Iterator<Item = Id> {
        self.overlap(QueryShape::Sphere { radius }, centre, mask)
    }

    pub(crate) fn overlap_box(&self, low: V, high: V) -> impl Iterator<Item = Id> {
        let half = std::array::from_fn(|i| ((high[i] - low[i]) * 0.5).max(0.0001));
        let centre = std::array::from_fn(|i| (low[i] + high[i]) * 0.5);
        self.overlap(QueryShape::Box { half_extents: V3::from_array(half) }, centre, u32::MAX)
    }

    fn overlap(&self, shape: QueryShape, centre: V, mask: u32) -> impl Iterator<Item = Id> {
        let bodies = &self.data.bodies;
        let mut shapes = Vec::new();
        if let Some(world) = &bodies.world {
            world.overlap(shape, Transform::new(V3::from_array(centre), Quat::IDENTITY), mask, &mut shapes);
            for shape in &mut shapes {
                *shape = world.body_owning_shape(*shape);
            }
        }
        shapes.truncate(256);
        shapes.into_iter().filter_map(|body| {
            bodies.live.iter().find(|item| item.handle == body).map(|item| item.id)
        })
    }

    pub(crate) fn raycast(&self, start: V3, end: V3, mask: u32) -> Option<(Id, f32, V3)> {
        let bodies = &self.data.bodies;
        let hit = bodies.world.as_ref()?.ray_cast_closest(start, end, mask)?;
        let owner = bodies.live.iter().find(|item| item.handle == hit.body)?;
        (hit.fraction < 1.).then_some((owner.id, hit.fraction, hit.normal))
    }

    pub(crate) fn body(&self, id: Id) -> Option<BodyState> {
        let bodies = &self.data.bodies;
        let world = bodies.world.as_ref()?;
        let &handle = bodies.handles.get(&self.key(id)?)?;
        if !world.is_valid(handle) {
            return None;
        }
        let q = world.rotation(handle);
        let axis = |v| loom_physics::math::rotate(q, V3::from_array(v)).to_array();
        Some(BodyState {
            position: world.position(handle).to_array(),
            center: world.center(handle).to_array(),
            rotation: [q.x, q.y, q.z, q.w],
            velocity: world.linear_velocity(handle).to_array(),
            spin: world.angular_velocity(handle).to_array(),
            forward: axis([0., 0., -1.]),
            up: axis([0., 1., 0.]),
            right: axis([1., 0., 0.]),
            mass: world.mass(handle),
            awake: world.is_awake(handle),
        })
    }
}

impl Scene {
    pub(crate) fn fixed_timing(&mut self, scale: f64, rate: f64) {
        let scale = if self.trust == Trust::Untrusted {
            scale.min(1.)
        } else {
            scale
        };
        let cap = self.limits.ticks;
        let rate = if cap > 0 { rate.min(cap as f64) } else { rate };
        let bodies = &mut self.data.bodies;
        let clock = bodies.clock.get_or_insert_with(|| FixedClock::new(60, 4));
        clock.set_time_scale(scale);
        clock.set_max_steps((4 * clock.time_scale().ceil() as i64).clamp(4, 16));
        bodies.tick_every = FixedClock::ticks_every(clock.hz(), rate);
    }

    pub fn fixed_steps(
        &mut self,
        elapsed: f64,
    ) -> impl Iterator<Item = Option<(f64, f64)>> + use<> {
        let bodies = &mut self.data.bodies;
        let clock = bodies.clock.get_or_insert_with(|| FixedClock::new(60, 4));
        let count = clock.advance(elapsed);
        bodies.stepped = true;
        let every = bodies.tick_every.max(1);
        let interval = every.min(clock.hz()) as f64 / clock.hz() as f64;
        let end = clock.steps();
        let time = clock.time();
        let dt = clock.dt();
        (end - count..end).map(move |index| {
            (index % every == 0).then_some((time - (end - index - 1) as f64 * dt, interval))
        })
    }

    pub fn set_tick_time(&mut self, time: Option<f64>) {
        self.data.bodies.tick_time = time;
    }

    pub fn step_physics(&mut self) {
        let mut bodies = std::mem::take(&mut self.data.bodies);
        bodies.run(&mut self.data);
        self.data.bodies = bodies;
    }

    pub(crate) fn reset_bodies(&mut self) {
        let d = &mut self.data;
        d.bodies.followers = 0;
        for item in std::mem::take(&mut d.bodies.live) {
            if d.driven.remove(&item.id).is_some()
                && let Some(i) = d.resolve(item.id)
            {
                d.queue(i);
            }
        }
        for v in std::mem::take(&mut d.bodies.vehicles).into_values() {
            for id in v.ids() {
                if d.driven.remove(&id).is_some()
                    && let Some(i) = d.resolve(id)
                {
                    d.queue(i);
                }
            }
        }
        for id in std::mem::take(&mut d.broken).into_keys() {
            d.driven.remove(&id);
            if let Some(i) = d.resolve(id) { d.queue(i); }
        }
        d.physics_awake = false;
        d.bodies.reports = Reports::default();
        d.bodies.constraints.reset();
        d.bodies.handles.clear();
        d.bodies.world = None;
        d.bodies.grab = None;
        if let Some(clock) = &mut d.bodies.clock {
            clock.reset();
        }
    }
}

impl Tables {
    fn standing(&self, i: usize) -> Placed {
        let mut placed = self.placed[i];
        if self.links[i].queued {
            placed.world = self.stood(i, self.nodes[i].pose.matrix());
        }
        placed
    }

    fn travelled(&self, i: usize, time: f32) -> Matrix {
        match self.movement(i) {
            Some(motion) => self.stood(i, motion.apply(self.nodes[i].pose, time).matrix()),
            None => self.standing(i).world,
        }
    }

    fn movement(&self, i: usize) -> Option<Motion> {
        self.movements.get(self.links[i].motion).map(|(_, motion)| *motion)
    }

    fn crossed_wrap(&self, i: usize, displacement: V3) -> bool {
        let Some(motion) = self.movement(i) else { return false };
        let width = motion.wrap[1] - motion.wrap[0];
        if width <= 0. {
            return false;
        }
        let [x, y, z] = displacement.to_array();
        let local = if let Some(basis) = self.standing_basis(i) {
            let Some(inv) = inverse(basis) else { return false };
            xyz(transform(inv, [x, y, z, 0.]))
        } else {
            [x, y, z]
        };
        local.into_iter().zip(motion.velocity).any(|(delta, speed)| {
            speed != 0. && delta.abs() * 2. > width
        })
    }

    fn footing(&self, i: usize) -> Matrix {
        let is_land = self.keys[i].is_some_and(|key| self.lands.contains_key(&key));
        if is_land { self.standing(i).world } else { self.resting(i) }
    }
}

impl Bodies {
    pub(crate) fn reach(&self, o: V, d: V) -> f32 {
        let (o, d) = (V3::from_array(o), V3::from_array(d));
        let hit = self.world.as_ref().and_then(|world| world.ray_cast_closest(o, o + d * 10000., u32::MAX));
        hit.map_or(1., |hit| hit.fraction)
    }

    pub(crate) fn pointer(&mut self, phase: u32, ray: Option<(V, V)>) -> bool {
        if phase >= 2 { return self.grab.take().is_some(); }
        let (Some((o, d)), Some(world)) = (ray, self.world.as_mut()) else { return false };
        let (o, d) = (V3::from_array(o), V3::from_array(d));
        if phase == 0 {
            self.grab = None;
            let Some(hit) = world.ray_cast_closest(o, o + d * 10000., u32::MAX) else { return false };
            if !self.live.iter().any(|b| b.handle == hit.body && b.spec.drag) { return false; }
            let pose = world.transform(hit.body);
            self.grab = Some(Grab {
                handle: hit.body, depth: hit.fraction * 10000.,
                anchor: inv_rotate(pose.q, hit.point - pose.p), target: hit.point,
            });
            world.wake(hit.body);
        } else if let Some(grab) = &mut self.grab {
            grab.target = o + d * grab.depth;
        } else { return false; }
        true
    }

    pub(crate) fn navigate(&mut self, key: u64, navigation: &mut Navigation, to: V, speed: f32) -> bool {
        let Some(item) = self.live.iter_mut().find(|item| item.key == key) else { return false };
        let (Some(c), Some(world)) = (&mut item.character, &mut self.world) else { return false };
        let from = world.position(item.handle).to_array();
        c.walk = V3::ZERO;
        c.route = navigation.path(from, to).map(|path| crate::game::Agent::new(item.handle as u32, path, speed));
        world.wake(item.handle);
        true
    }

    pub(crate) fn orient(&mut self, key: u64, [x, y, z, w]: [f32; 4]) -> bool {
        let (Some(world), Some(&handle)) = (self.world.as_mut(), self.handles.get(&key)) else { return false };
        world.set_transform(handle, world.position(handle), Quat::new(x, y, z, w));
        world.wake(handle);
        true
    }

    pub(crate) fn jump(&mut self, key: u64, speed: Option<f32>) -> bool {
        let Some(item) = self.live.iter_mut().find(|item| item.key == key) else { return false };
        let (Some(c), Some(settings), Some(world)) = (&mut item.character, item.spec.character, &mut self.world) else { return false };
        c.jump(speed.unwrap_or(settings.jump));
        world.wake(item.handle);
        true
    }

    pub(crate) fn motor(&mut self, key: u64, speed: f32) -> bool {
        let (Some(world), true) = (self.world.as_mut(), self.handles.contains_key(&key)) else { return false };
        self.constraints.motor(world, key, speed);
        true
    }

    pub(crate) fn resume(&mut self) {
        if let Some(world) = self.world.as_mut() {
            world.watchdog.resume();
        }
    }

    #[cfg(test)]
    pub(crate) fn watchdog(&mut self) -> &mut loom_physics::limits::Watchdog {
        &mut self.world.as_mut().unwrap().watchdog
    }

    pub(crate) fn wake(&mut self) {
        if let Some(world) = self.world.as_mut() {
            for item in &self.live {
                world.wake(item.handle);
            }
        }
    }

    pub(crate) fn command(&mut self, key: u64, name: &str, v: V, point: Option<V>) -> bool {
        let Some(world) = self.world.as_mut() else {
            return false;
        };
        let Some(&handle) = self.handles.get(&key) else {
            return false;
        };
        if name == "g3d.walk" {
            let Some(c) = self.live.iter_mut().find(|b| b.handle == handle).and_then(|b| b.character.as_mut()) else { return false };
            c.walk = V3::new(v[0].clamp(-100., 100.), 0., v[2].clamp(-100., 100.));
            c.route = None;
            world.wake(handle);
            return true;
        }
        if name == "g3d.drive" {
            let Some(vehicle) = self.vehicles.get_mut(&handle) else {
                return false;
            };
            vehicle.drive(v);
            world.wake(handle);
            return true;
        }
        let v = V3::from_array(v);
        match name {
            "g3d.force" => world.apply_force(handle, v, point.map(V3::from_array)),
            "g3d.applyImpulse" => world.apply_linear_impulse(handle, v, point.map(V3::from_array)),
            "g3d.torque" => world.apply_torque(handle, v),
            "g3d.angularImpulse" => world.apply_angular_impulse(handle, v),
            "g3d.setSpin" => world.set_angular_velocity(handle, v),
            "g3d.push" => world.set_linear_velocity(handle, world.linear_velocity(handle) + v),
            "g3d.impulse" => world.apply_linear_impulse(handle, v, None),
            "g3d.setVelocity" => world.set_linear_velocity(handle, v),
            "g3d.spin" => {
                world.set_angular_velocity(handle, world.angular_velocity(handle) + v * (PI / 180.))
            }
            "g3d.place" => {
                world.set_transform(handle, v, world.rotation(handle));
                world.set_linear_velocity(handle, V3::ZERO);
                world.set_angular_velocity(handle, V3::ZERO);
                if let Some(c) = self.live.iter_mut().find(|b| b.handle == handle).and_then(|b| b.character.as_mut()) {
                    c.placed();
                }
            }
            _ => return false,
        }
        world.wake(handle);
        true
    }

    pub(super) fn present(&self) -> bool {
        !self.specs.is_empty() || !self.live.is_empty()
    }
    pub(super) fn colliders(&self, names: &HashMap<u64, String>) -> (Vec<ParticleCollider>, Vec<ParticleSensor>) {
        let (mut solid, mut sensors) = (Vec::new(), Vec::new());
        let Some(world) = self.world.as_ref() else {
            return (solid, sensors);
        };
        let heard = self.reports.heard.iter().any(|name| name.starts_with("physicsSensor"));
        for s in world.particle_colliders(64, heard) {
            let shape = ParticleCollider {
                center: s.pose.p,
                half: s.half,
                rotation: s.pose.q,
                rounded: s.radius,
                category: s.category,
                mask: s.mask,
                one_way: false,
                is_3d: true,
            };
            if s.sensor {
                let owner = self.live.iter().find(|item| item.handle == s.body);
                let name = owner.and_then(|item| names.get(&item.key)).map_or("", String::as_str);
                sensors.push(ParticleSensor::new(s.body, name, shape));
            } else {
                solid.push(shape);
            }
        }
        (solid, sensors)
    }

    fn insert(
        world: &mut World,
        spec: Spec,
        t: &Tables,
        specs: &HashMap<u64, Spec>,
        forms: &HashMap<u64, Form>,
        index: usize,
        placed: Placed,
    ) -> Option<(i32, Option<character::Character>, Vec<i32>)> {
        let node = t.nodes[index];
        let mut def = spec.body;
        def.position = V3::from_array(xyz(placed.world[3]));
        def.rotation = rotation(placed.world);
        if let Some(land) = t.keys[index].and_then(|key| t.lands.get(&key)) {
            let size: V = std::array::from_fn(|i| length(xyz(placed.world[i])) * node.size[i]);
            let size = V3::from_array(size);
            let [x, z] = land.params.origin();
            let cell = land.params.cell;
            let mut shape = spec.shape;
            shape.position = V3::new(x, 0., z) * size;
            let handle = world.create_body(def);
            if handle < 0 {
                return None;
            }
            let shapes = world.add_heightfield(handle, land.samples.clone(), V3::new(cell, 1., cell) * size, shape, None);
            if shapes.is_empty() {
                world.destroy_body(handle);
                return None;
            }
            return Some((handle, None, shapes));
        }
        if let Some(bounds) = node.shape {
            let axes: [f32; 3] =
                std::array::from_fn(|i| length(xyz(placed.world[i])) * node.size[i].abs());
            if !axes.iter().all(|s| s.is_finite() && *s > 1e-6) {
                return None;
            }
            let mut shape = spec.shape;
            let mut center = mul(scale(add(bounds.lo, bounds.hi), 0.5), axes);
            let mut half = mul(scale(sub(bounds.hi, bounds.lo), 0.5), axes);
            for i in 0..3 {
                if !matches!(spec.form, Form::Sphere) && half[i] < 0.05 {
                    center[i] -= 0.05 - half[i];
                    half[i] = 0.05;
                }
            }
            shape.position = V3::from_array(center);
            let geometry = spec.form.geometry(half, world.def.limits);
            let handle = world.create_body(def);
            if handle < 0 {
                return None;
            }
            if world.add_shape(handle, &geometry, shape) < 0 {
                world.destroy_body(handle);
                return None;
            }
            if spec.mass.is_some() || spec.inertia.is_some() {
                world.set_mass(handle, spec.mass, spec.inertia);
            }
            return Some((handle, character::Character::new(spec, shape.position, half, world.def.limits), Vec::new()));
        }
        let pose = Transform::new(def.position, def.rotation);
        let mut parts: Vec<(V3, [f32; 3], Quat, Form)> = Vec::new();
        let mut stack = Vec::new();
        let mut child = t.links[index].first;
        while child != NONE {
            stack.push((child, placed.world));
            child = t.links[child].next;
        }
        while let Some((d, parent_world)) = stack.pop() {
            if !t.links[d].alive {
                continue;
            }
            let d_node = t.nodes[d];
            let d_world = if t.links[d].queued {
                let base = t.attachments.bases.get(&t.id(d));
                multiply(*base.unwrap_or(&parent_world), d_node.pose.matrix())
            } else {
                t.placed[d].world
            };
            let mut next = t.links[d].first;
            while next != NONE {
                stack.push((next, d_world));
                next = t.links[next].next;
            }
            if t.keys[d].is_some_and(|k| specs.contains_key(&k) || t.lands.contains_key(&k)) {
                continue;
            }
            let Some(bounds) = d_node.shape else {
                continue;
            };
            let cols = [0, 1, 2].map(|a| {
                inv_rotate(
                    pose.q,
                    V3::from_array(scale(xyz(d_world[a]), d_node.size[a])),
                )
            });
            let lens = cols.map(V3::len);
            if !lens.iter().all(|s| s.is_finite() && *s > 1e-6) {
                continue;
            }
            let mut rel = IDENTITY;
            for a in 0..3 {
                rel[a][..3].copy_from_slice(&(cols[a] / lens[a]).to_array());
            }
            let rot = rotation(rel);
            let mid = scale(add(bounds.lo, bounds.hi), 0.5);
            let center = pose.inv_apply(V3::from_array(xyz(d_world[3])))
                + cols[0] * mid[0]
                + cols[1] * mid[1]
                + cols[2] * mid[2];
            let half = [0, 1, 2].map(|a| (bounds.hi[a] - bounds.lo[a]) * 0.5 * lens[a]);
            let form = t.keys[d]
                .and_then(|k| forms.get(&k).copied())
                .unwrap_or(Form::Box);
            parts.push(thick_part(center, half, rot, form));
        }
        merge_parts(&mut parts, spec.explicit_form);
        let handle = world.create_body(def);
        if handle < 0 {
            return None;
        }
        if !add_parts(world, handle, &parts, spec.shape, None) {
            world.destroy_body(handle);
            return None;
        }
        if spec.mass.is_some() || spec.inertia.is_some() {
            world.set_mass(handle, spec.mass, spec.inertia);
        }
        let character = parts.first().and_then(|&(offset, half, _, _)| character::Character::new(spec, offset, half, world.def.limits));
        Some((handle, character, Vec::new()))
    }

    fn push_fields(world: &mut World, live: &[Live], fields: &[Field]) {
        for item in live {
            if fields.is_empty() || !world.is_awake(item.handle) { continue; }
            let gravity = world.def.gravity * item.spec.body.gravity_scale;
            let (point, velocity) = (world.position(item.handle), world.linear_velocity(item.handle));
            let push = acceleration(fields, point, velocity, gravity, item.spec.shape.category);
            if push.len_sq() > 0.000001 {
                world.apply_force(item.handle, push * world.mass(item.handle), None);
            }
        }
    }

    fn follow(world: &mut World, live: &[Live], t: &Tables, time: f32, dt: f32) {
        for item in live.iter().filter(|item| item.follows()) {
            let Some(i) = t.resolve(item.id) else { continue };
            let place = t.travelled(i, time);
            let (way, turn) = item.way_to(world, place);
            if t.crossed_wrap(i, way) {
                world.set_transform(item.handle, V3::from_array(xyz(place[3])), rotation(place));
                world.set_linear_velocity(item.handle, V3::ZERO);
                world.set_angular_velocity(item.handle, V3::ZERO);
                continue;
            }
            world.set_linear_velocity(item.handle, way * (1. / dt));
            world.set_angular_velocity(item.handle, turn * (1. / dt));
        }
    }

    fn step(world: &mut World, constraints: &mut constraints::Constraints, live: &mut [Live], reports: &mut Reports, grab: Option<&Grab>, vehicles: &mut std::collections::BTreeMap<i32, Vehicle>, dt: f32) {
        if let Some(grab) = grab { grab.apply(world); }
        for vehicle in vehicles.values_mut() {
            vehicle.step(world, dt)
        }
        for item in live {
            if let Some(c) = &mut item.character && c.step(world, item.handle, item.spec, dt) && reports.arrivals.len() < 16 {
                reports.arrivals.push(item.id);
            }
        }
        world.step(dt, 4);
        constraints.check_breaks(world, reports);
    }

    fn run(&mut self, t: &mut Tables) {
        let (Some(world), Some(clock)) = (self.world.as_deref_mut(), &self.clock) else { return };
        Self::push_fields(world, &self.live, &self.fields);
        if self.followers != 0 {
            Self::follow(world, &self.live, t, self.time, clock.dt() as f32);
        }
        Self::step(world, &mut self.constraints, &mut self.live, &mut self.reports, self.grab.as_ref(), &mut self.vehicles, clock.dt() as f32);
        self.reports.collect(world, &self.live);
        let fragile: HashMap<_, _> = self.live.iter().filter(|b| b.spec.breaks > 0.).map(|b| (b.handle, b.spec.breaks)).collect();
        if fragile.is_empty() { return }
        let mut broken = std::collections::BTreeMap::new();
        world.visit_contact_impulses(|a, b, impulse| {
            for body in [a, b] {
                if fragile.get(&body).is_some_and(|&limit| impulse >= limit) {
                    let worst = broken.entry(body).or_insert(impulse);
                    *worst = worst.max(impulse);
                }
            }
        });
        if broken.is_empty() { return }
        self.live.retain(|item| {
            let Some(&impulse) = broken.get(&item.handle) else { return true };
            self.reports.note_break(item.id, "body", impulse);
            self.followers -= usize::from(item.follows());
            self.handles.remove(&item.key);
            self.old_wheels.extend(self.vehicles.remove(&item.handle).iter().flat_map(Vehicle::ids));
            if self.grab.as_ref().is_some_and(|g| g.handle == item.handle) { self.grab = None; }
            world.destroy_body(item.handle);
            t.broken.insert(item.id, item.spec);
            if let Some(i) = t.resolve(item.id) { t.queue(i); }
            false
        });
        self.constraints.prune(world, &self.handles);
    }

    fn mend(&self, t: &mut Tables) {
        let mut broken = std::mem::take(&mut t.broken);
        broken.retain(|&id, spec| {
            let at = t.resolve(id);
            let same = at.and_then(|i| t.keys[i]).and_then(|key| self.specs.get(&key)) == Some(spec);
            if !same {
                t.driven.remove(&id);
                if let Some(i) = at { t.queue(i); }
            }
            same
        });
        t.broken = broken;
    }

    pub(super) fn advance(&mut self, t: &mut Tables, trust: Trust, dt: f32, time: f32) {
        let stepped = std::mem::take(&mut self.stepped);
        self.time = time;
        self.mend(t);
        if self.specs.is_empty() && self.live.is_empty() {
            return;
        }
        let gravity = V3::from_array(self.gravity);
        let world = self.world.get_or_insert_with(|| {
            let mut def = WorldDef::new(gravity);
            def.limits = trust.body_limits();
            def.workers = 1;
            Box::new(World::new(def))
        });
        if world.def.gravity != gravity {
            world.def.gravity = gravity;
            for item in &self.live {
                world.wake(item.handle);
            }
        }
        self.old_wheels
            .extend(self.vehicles.values().flat_map(Vehicle::ids));
        self.live.retain_mut(|item| {
            let at = t.resolve(item.id).filter(|_| item.spec.body.body_type == BodyType::Static);
            let place = at.map_or(item.place, |i| t.footing(i));
            let sizes = |m: Matrix| [0, 1, 2].map(|i| length(xyz(m[i])));
            let kept = match (&item.ground, t.lands.get(&item.key)) {
                (None, None) => true,
                (Some((samples, _)), Some(land)) => {
                    Arc::ptr_eq(samples, &land.samples) && sizes(item.place) == sizes(place)
                }
                _ => false,
            };
            if let Some(i) = at && kept && item.place != place {
                let now = t.standing(i).world;
                world.set_transform(item.handle, V3::from_array(xyz(now[3])), rotation(now));
                item.place = place;
            }
            if kept
                && self.specs.get(&item.key) == Some(&item.spec)
                && t.resolve(item.id).is_some_and(|i| t.placed[i].shown || item.spec.shape.is_sensor)
            {
                return true;
            }
            self.vehicles.remove(&item.handle);
            self.followers -= usize::from(item.follows());
            self.handles.remove(&item.key);
            if self.grab.as_ref().is_some_and(|g| g.handle == item.handle) { self.grab = None; }
            world.destroy_body(item.handle);
            if t.driven.remove(&item.id).is_some()
                && let Some(i) = t.resolve(item.id)
            {
                t.queue(i);
            }
            false
        });
        self.constraints.prune(world, &self.handles);
        if self.live.len() + t.broken.len() < self.specs.len() {
            for i in 0..t.keys.len() {
                let Some(key) = t.keys[i] else { continue };
                let Some(&spec) = self.specs.get(&key) else {
                    continue;
                };
                if !t.links[i].alive || (!t.placed[i].shown && !spec.shape.is_sensor) || self.handles.contains_key(&key)
                    || t.broken.contains_key(&t.id(i))
                {
                    continue;
                }
                let motion = t.movement(i).unwrap_or_default();
                let coasts = |own: V3, path: V| own != V3::ZERO && path == [0.; 3];
                let free = match spec.body.body_type {
                    BodyType::Dynamic => true,
                    BodyType::Kinematic => {
                        coasts(spec.body.linear_velocity, motion.velocity)
                            || coasts(spec.body.angular_velocity, motion.spin)
                    }
                    BodyType::Static => false,
                };
                let mut placed = t.standing(i);
                if spec.body.body_type == BodyType::Kinematic && !free && spec.character.is_none() {
                    placed.world = t.travelled(i, time);
                }
                if spec.character.is_some() && self.live.iter().filter(|item| item.character.is_some()).count() >= 16 { continue; }
                let Some((handle, character, shapes)) =
                    Self::insert(world, spec, t, &self.specs, &self.forms, i, placed)
                else {
                    continue;
                };
                let driven = free || character.is_some();
                self.handles.insert(key, handle);
                if let Some(spec) = spec.suspension
                    && self.vehicles.len() < 8
                {
                    self.vehicles
                        .insert(handle, Vehicle::new(key, handle, spec));
                }
                let item = Live {
                    ground: t.lands.get(&key).map(|land| (land.samples.clone(), shapes)),
                    place: t.footing(i),
                    base: world.transform(handle),
                    id: t.id(i),
                    key,
                    handle,
                    spec,
                    character,
                    driven,
                    awake: spec.body.body_type != BodyType::Static,
                };
                self.followers += usize::from(item.follows());
                self.live.push(item);
            }
        }
        self.constraints.connect(world, &self.handles, &self.live);
        if !self.vehicles.is_empty() {
            for item in &self.live {
                if let Some(v) = self.vehicles.get_mut(&item.handle) {
                    v.attach(t, &self.wheels, world.def.limits, item.base);
                }
            }
        }
        for id in self.old_wheels.drain(..) {
            if !self.vehicles.values().any(|v| v.ids().any(|i| i == id))
                && t.driven.remove(&id).is_some()
                && let Some(i) = t.resolve(id)
            {
                t.queue(i)
            }
        }
        let clock = self.clock.get_or_insert_with(|| FixedClock::new(60, 4));
        if !stepped {
            for _ in 0..clock.advance(f64::from(dt)) { self.run(t); }
        }
        let (Some(world), Some(clock)) = (&self.world, &self.clock) else { return };
        let was_awake = t.physics_awake;
        t.physics_awake = self.grab.is_some();
        for item in &mut self.live {
            if !item.driven {
                if item.follows()
                    && let Some(i) = t.resolve(item.id)
                {
                    let (way, turn) = item.way_to(world, t.travelled(i, time));
                    t.physics_awake |= way.len().max(turn.len()) > 1e-3;
                }
                continue;
            }
            let moving = world.is_awake(item.handle);
            if std::mem::replace(&mut item.awake, moving) != moving {
                let handler = if moving { "physicsWake3d" } else { "physicsSleep3d" };
                self.reports.note(handler, &[Some(item.id)], None);
            }
            let awake = item.character.as_ref().map_or_else(|| world.is_awake(item.handle), |c| {
                c.route.is_some() || world.linear_velocity(item.handle) != V3::ZERO || c.in_motion()
            });
            let xf = interpolated_pose(world, item.handle, if awake { clock.alpha() } else { 1. });
            if dt > 0.
                && let Some(v) = self.vehicles.get(&item.handle)
            {
                v.draw(t, xf);
            }
            let transform = matrix(xf, item.spec.scale);
            t.physics_awake |= awake;
            if t.driven.insert(item.id, transform) != Some(transform) {
                t.queue(item.id.index as usize);
            }
        }
        self.reports.settled |= was_awake && !t.physics_awake;
        if !t.roots.is_empty() {
            t.update(time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DocumentScene;
    use loom_compiler::{Options, libraries::Libraries};
    use loom_runtime::{
        binary::DecodeProfile,
        document::decode,
        model::SlotId,
        session::{Event, Input, Session},
    };

    #[test]
    fn missing_joint_target_keeps_built_joint_handles_and_rebuilds_on_return() {
        let source = r#"
import g3d
state hasHook = true
state hasExtra = false
Scene3D(camera: .ortho(size: 12), gravity: [0, 0, 0]) {
    if hasHook { Mesh(.box).size(0.4).position([-3, 2, 0]).body3d(.static).id("hook") }
    Mesh(.box).size(0.4).position([3, 2, 0]).body3d(.static).id("post")
    if hasExtra { Mesh(.box).size(0.4).position([0, 4, 0]).body3d(.static).id("extra") }
    Mesh(.sphere).size(0.4).position([0, 2, 0]).body3d(.dynamic)
        .joint3d(to: "nobody", kind: .distance)
        .joint3d(to: "hook", kind: .distance)
        .joint3d(to: "post", kind: .distance)
        .id("bob")
}.frame(width: 400, height: 300)
"#;
        let libs = Libraries::standard();
        let opts = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &libs,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &opts)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let mut session = Session::open(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::App);
        let sync = |scene: &mut DocumentScene, session: &Session<'_>| {
            scene
                .frame_session(session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
                .unwrap();
        };
        sync(&mut scene, &session);

        let key_of = |session: &Session<'_>, target: &str| -> u64 {
            session
                .instances()
                .iter()
                .skip(root + 1)
                .find_map(|inst| {
                    let props = inst.properties.slice(session.properties()).unwrap();
                    let prop = props.iter().rev().find(|p| p.key == 48 && p.action.is_none())?;
                    let loom_runtime::model::Value::String(id) = prop.value else { return None };
                    (session.values().string(id).ok()? == target).then_some(inst.identity.0)
                })
                .unwrap()
        };
        let inspect = |scene: &DocumentScene, session: &Session<'_>| -> (usize, Vec<(usize, i32, i32)>, i32) {
            let bodies = &scene.driver.scene.data.bodies;
            let world = bodies.world.as_deref().unwrap();
            let post_key = key_of(session, "post");
            let bob_key = key_of(session, "bob");
            let post_handle = bodies.handles[&post_key];
            let mut active: Vec<_> = bodies
                .constraints
                .active_entries(bob_key)
                .collect();
            active.sort_unstable_by_key(|&(slot, _, _)| slot);
            (world.joint_count, active, post_handle)
        };

        let (count, built, post_handle) = inspect(&scene, &session);
        assert_eq!(count, 2);
        assert_eq!(built.len(), 2);

        session.step(&[Event::Set(SlotId(1), Input::Bool(true))]).unwrap();
        sync(&mut scene, &session);
        assert_eq!(inspect(&scene, &session).1, built);

        session.step(&[Event::Set(SlotId(1), Input::Bool(false))]).unwrap();
        sync(&mut scene, &session);
        assert_eq!(inspect(&scene, &session).1, built);

        session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
        sync(&mut scene, &session);
        let (count_after, remaining, _) = inspect(&scene, &session);
        assert_eq!(count_after, 1);
        assert_eq!(remaining, vec![built[1]]);
        assert_eq!(remaining[0].2, post_handle);

        session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
        sync(&mut scene, &session);
        assert_eq!(inspect(&scene, &session).0, 2);
    }
}

#[cfg(test)]
mod transfer;
