use crate::blocks::BLOCK;
use crate::math::{Aabb, Transform, V2, rotate};
use crate::physics_world::{IslandSim, PhysicsContact};

pub mod shape_flags {
    pub const ALIVE: u8 = 1;
    pub const SENSOR: u8 = 2;
    pub const EVENTS: u8 = 4;
    pub const MOVED: u8 = 8;
    pub const ONE_WAY: u8 = 16;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BodyType {
    #[default]
    Static,
    Kinematic,
    Dynamic,
}

#[derive(Clone, Copy, Debug)]
pub struct BodyDef {
    pub kind: BodyType,
    pub position: V2,
    pub angle: f32,
    pub linear_velocity: V2,
    pub angular_velocity: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub bullet: bool,
    pub fixed_rotation: bool,
    pub awake: bool,
    pub sleep_enabled: bool,
    pub user_data: i32,
}

impl BodyDef {
    pub fn new(kind: BodyType, position: V2) -> Self {
        Self { kind, position, ..Self::default() }
    }
}

impl Default for BodyDef {
    fn default() -> Self {
        Self {
            kind: BodyType::Dynamic,
            position: V2::ZERO,
            angle: 0.0,
            linear_velocity: V2::ZERO,
            angular_velocity: 0.0,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 1.0,
            bullet: false,
            fixed_rotation: false,
            awake: true,
            sleep_enabled: true,
            user_data: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ShapeDef {
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub rolling_resistance: f32,
    pub one_way: bool,
    pub sensor: bool,
    pub category: u32,
    pub mask: u32,
    pub events: bool,
    pub user_data: i32,
}

impl Default for ShapeDef {
    fn default() -> Self {
        Self {
            density: 1.0,
            friction: 0.6,
            restitution: 0.0,
            rolling_resistance: 0.0,
            one_way: false,
            sensor: false,
            category: 1,
            mask: u32::MAX,
            events: true,
            user_data: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEvent {
    pub shape_a: i32,
    pub shape_b: i32,
    pub body_a: i32,
    pub body_b: i32,
    pub point: V2,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub shape: i32,
    pub body: i32,
    pub point: V2,
    pub normal: V2,
    pub fraction: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C, align(16))]
pub struct BodyState {
    pub v: V2,
    pub w: f32,
    pub flags: u32,
    pub dp: V2,
    pub dq: V2,
}

impl Default for BodyState {
    fn default() -> Self {
        Self { v: V2::ZERO, w: 0.0, flags: 0, dp: V2::ZERO, dq: V2::new(1.0, 0.0) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BodySim {
    pub c: V2,
    pub q: V2,
    pub c0: V2,
    pub q0: V2,
    pub local_center: V2,
    pub force: V2,
    pub torque: f32,
    pub mass: f32,
    pub inv_mass: f32,
    pub inertia: f32,
    pub inv_i: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub sleep_time: f32,
    pub min_extent: f32,
    pub max_extent: f32,
    pub kind: BodyType,
    pub first_shape: i32,
    pub first_joint: i32,
    pub user_data: i32,
    pub generation: u32,
}

impl Default for BodySim {
    fn default() -> Self {
        Self {
            c: V2::ZERO,
            q: V2::new(1.0, 0.0),
            c0: V2::ZERO,
            q0: V2::new(1.0, 0.0),
            local_center: V2::ZERO,
            force: V2::ZERO,
            torque: 0.0,
            mass: 0.0,
            inv_mass: 0.0,
            inertia: 0.0,
            inv_i: 0.0,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 1.0,
            sleep_time: 0.0,
            min_extent: 0.0,
            max_extent: 0.0,
            kind: BodyType::Static,
            first_shape: -1,
            first_joint: -1,
            user_data: 0,
            generation: 0,
        }
    }
}

impl BodySim {
    #[inline]
    pub fn origin(&self) -> V2 {
        self.c - rotate(self.q, self.local_center)
    }

    #[inline]
    pub fn anchor(&self, local: V2) -> V2 {
        rotate(self.q, local - self.local_center)
    }

    #[inline]
    pub fn transform(&self) -> Transform {
        Transform { p: self.origin(), q: self.q }
    }

    #[inline]
    pub fn earlier_transform(&self) -> Transform {
        Transform { p: self.c0 - rotate(self.q0, self.local_center), q: self.q0 }
    }

    #[inline]
    pub fn is_static(&self) -> bool {
        self.kind == BodyType::Static
    }

    #[inline]
    pub fn is_dynamic(&self) -> bool {
        self.kind == BodyType::Dynamic
    }
}

impl IslandSim for BodySim {
    fn sleep_time(&self) -> f32 {
        self.sleep_time
    }

    fn set_sleep_time(&mut self, time: f32) {
        self.sleep_time = time;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub body: i32,
    pub next: i32,
    pub count: i32,
    pub radius: f32,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub rolling_resistance: f32,
    pub category: u32,
    pub mask: u32,
    pub flags: u8,
    pub in_static_tree: bool,
    pub proxy: i32,
    pub fat: Aabb,
    pub centroid: V2,
    pub user_data: i32,
    pub(crate) rest: i32,
    pub(crate) move_index: u32,
}

impl Shape {
    #[inline]
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Contact {
    pub shape_a: i32,
    pub shape_b: i32,
    pub body_a: i32,
    pub body_b: i32,
    pub flags: u8,
    pub color: u8,
    pub points: u8,
    pub(crate) link: u8,
}

impl Contact {
    #[inline]
    pub(crate) fn place(&self) -> Option<usize> {
        (1..=BLOCK as u8).contains(&self.link).then(|| usize::from(self.link) - 1)
    }

    #[inline]
    pub(crate) fn set_place(&mut self, place: Option<usize>) {
        self.link = place.map_or(0, |place| place as u8 + 1);
    }

    #[inline]
    pub(crate) fn gap_face(&self) -> Option<u8> {
        self.link.checked_sub(BLOCK as u8 + 1)
    }

    #[inline]
    pub(crate) fn set_gap_face(&mut self, face: u8) {
        self.link = BLOCK as u8 + 1 + face;
    }
}

impl PhysicsContact for Contact {
    fn bodies(&self) -> (i32, i32) {
        (self.body_a, self.body_b)
    }

    fn flags(&self) -> u8 {
        self.flags
    }

    fn color(&self) -> u8 {
        self.color
    }

    fn set_color(&mut self, color: u8) {
        self.color = color;
    }
}
