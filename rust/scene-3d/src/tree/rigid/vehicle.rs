use super::*;
use loom_physics::math::SWIFT_FLOAT_PI;

#[cfg(not(all(target_vendor = "apple", target_arch = "aarch64")))]
use loom_physics::math::rotate;

#[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
fn rotate(q: Quat, v: V3) -> V3 {
    V3::from_array(crate::apple_math::action(
        [q.x, q.y, q.z, q.w],
        v.to_array(),
    ))
}

fn wheel_rotation(q: Quat, steer: Quat, spin: Quat, base: Quat) -> Quat {
    #[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
    {
        use crate::apple_math::{quaternion_product, unit_rotation};
        let components = |v: Quat| [v.x, v.y, v.z, v.w];
        let raw = [steer, spin, base]
            .into_iter()
            .map(components)
            .fold(components(q), quaternion_product);
        let [x, y, z, w] = unit_rotation(raw);
        Quat::new(x, y, z, w)
    }
    #[cfg(not(all(target_vendor = "apple", target_arch = "aarch64")))]
    {
        (q * steer * spin * base).normalize()
    }
}

pub(crate) const VEHICLE_BIT: u32 = 0x0800_0000;
const UP: V3 = V3::new(0., 1., 0.);
const FORWARD: V3 = V3::new(0., 0., -1.);

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Suspension {
    pub engine: f32,
    pub brake: f32,
    pub steer: f32,
    pub hertz: f32,
    pub damping: f32,
    pub travel: f32,
    pub grip: f32,
}

pub(crate) struct WheelSpec {
    pub name: String,
    pub chassis: Option<u64>,
    pub drive: bool,
    pub steer: Option<bool>,
}

struct Wheel {
    id: Id,
    mount: V3,
    base: Quat,
    radius: f32,
    drive: bool,
    steer: bool,
    compression: f32,
    spin: f32,
    contact: bool,
}

pub struct Vehicle {
    key: u64,
    handle: i32,
    spec: Suspension,
    wheels: Vec<Wheel>,
    input: V,
    angle: f32,
}

impl Vehicle {
    pub(super) fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.wheels.iter().map(|w| w.id)
    }
    pub(crate) fn new(key: u64, handle: i32, spec: Suspension) -> Self {
        Self {
            key,
            handle,
            spec,
            wheels: Vec::new(),
            input: [0.; 3],
            angle: 0.,
        }
    }

    pub fn drive(&mut self, v: V) {
        self.input = [v[0].clamp(-1., 1.), v[1].clamp(-1., 1.), v[2].clamp(0., 1.)];
    }

    pub(super) fn attach(
        &mut self,
        t: &Tables,
        specs: &HashMap<u64, WheelSpec>,
        limits: BodyLimits,
        base: Transform,
    ) {
        self.wheels.retain_mut(|w| {
            let Some(i) = t.resolve(w.id) else {
                return false;
            };
            let Some(spec) = t.keys[i].and_then(|k| specs.get(&k)) else {
                return false;
            };
            w.drive = spec.drive;
            w.steer = spec.steer.unwrap_or(w.mount.z < 0.);
            spec.chassis == Some(self.key) && t.placed[i].shown
        });
        if self.wheels.len() >= specs.len().min(8) {
            return;
        }
        let inv = base.q.conjugate();
        for (i, key) in t.keys.iter().enumerate() {
            let Some(spec) = key.and_then(|k| specs.get(&k)) else {
                continue;
            };
            if spec.chassis != Some(self.key)
                || !t.placed[i].shown
                || self.wheels.iter().any(|w| w.id == t.id(i))
            {
                continue;
            }
            let pose = t.nodes[i].pose.matrix();
            let parent = t.links[i].parent;
            let m = if parent == NONE {
                pose
            } else {
                multiply(t.placed[parent].world, pose)
            };
            let mount = rotate(inv, V3::from_array(xyz(m[3])) - base.p);
            let size = t.nodes[i].size.into_iter().fold(0., f32::max);
            self.wheels.push(Wheel {
                id: t.id(i),
                mount,
                base: inv * rotation(m),
                radius: (size * 0.5).clamp(0.02, limits.max_extent),
                drive: spec.drive,
                steer: spec.steer.unwrap_or(mount.z < 0.),
                compression: 0.,
                spin: 0.,
                contact: false,
            });
            if self.wheels.len() == 8 {
                break;
            }
        }
    }

    pub(super) fn step(&mut self, world: &mut World, h: f32) {
        let body = self.handle;
        let mass = world.mass(body);
        if self.wheels.is_empty() || mass <= 0. {
            return;
        }
        let xf = world.transform(body);
        let up = rotate(xf.q, UP);
        let portion = mass / self.wheels.len() as f32;
        let v = self.spec;
        let omega = 2. * SWIFT_FLOAT_PI * v.hertz;
        let k = portion * omega * omega;
        let c = 2. * v.damping * portion * omega;
        let [throttle, steering, brake] = self.input;
        self.angle += (steering * v.steer - self.angle).clamp(-3. * h, 3. * h);
        let driven = self.wheels.iter().filter(|w| w.drive).count().max(1) as f32;
        let com = world.center(body);
        let lin = world.linear_velocity(body);
        let ang = world.angular_velocity(body);
        let mut active = throttle != 0. || brake > 0.;
        for w in &mut self.wheels {
            let mount = xf.p + rotate(xf.q, w.mount);
            let reach = v.travel + w.radius;
            let Some(hit) = world.ray_cast_closest(mount, mount - up * reach, !VEHICLE_BIT) else {
                w.contact = false;
                w.compression = (w.compression - h * 2.).max(0.);
                if w.drive {
                    w.spin += throttle * 8. * h
                }
                continue;
            };
            w.contact = true;
            w.compression = reach * (1. - hit.fraction);
            let vp =
                lin + V3::from_array(crate::cross(ang.to_array(), (hit.point - com).to_array()));
            let load = (k * w.compression - c * vp.dot(up)).max(0.);
            let mut forward = rotate(xf.q, FORWARD);
            if w.steer {
                forward = rotate(Quat::from_axis_angle(-self.angle, up), forward)
            }
            forward = forward - hit.normal * forward.dot(hit.normal);
            let length = forward.len();
            if length <= 1e-5 {
                continue;
            }
            forward = forward / length;
            let side = V3::from_array(crate::normalized(crate::cross(
                hit.normal.to_array(),
                forward.to_array(),
            )));
            let vf = vp.dot(forward);
            let vs = vp.dot(side);
            let limit = v.grip * load * h;
            let lateral = (-vs * portion * 0.5).clamp(-limit, limit);
            let mut long = if w.drive {
                throttle * v.engine * mass / driven * h
            } else {
                0.
            };
            if brake > 0. {
                let stop = brake * v.brake * portion * h;
                long += (-vf * portion).clamp(-stop, stop);
            }
            world.apply_linear_impulse(body, up * (load * h), Some(hit.point));
            let tire = hit.point + up * ((com - hit.point).dot(up) * 0.7);
            world.apply_linear_impulse(
                body,
                side * lateral + forward * long.clamp(-limit, limit),
                Some(tire),
            );
            w.spin += vf / w.radius * h;
            active |= vf.abs() > 0.01 || vs.abs() > 0.01;
        }
        if active {
            world.wake(body)
        }
    }

    fn wheel_pose(&self, w: &Wheel, xf: Transform) -> Transform {
        let local = w.mount - UP * (self.spec.travel - w.compression);
        let steer = if w.steer {
            Quat::from_axis_angle(-self.angle, UP)
        } else {
            Quat::IDENTITY
        };
        let spin = Quat::from_axis_angle(-w.spin % (2. * SWIFT_FLOAT_PI), V3::new(1., 0., 0.));
        Transform {
            p: xf.p + rotate(xf.q, local),
            q: wheel_rotation(xf.q, steer, spin, w.base),
        }
    }

    pub fn advance(&mut self, world: &mut World, dt: f32) {
        if world.is_valid(self.handle) && dt.is_finite() && dt > 0. {
            self.step(world, dt)
        }
    }

    pub fn wheel(
        &mut self,
        index: usize,
        mount: V,
        base: V4,
        radius: f32,
        drive: bool,
        steer: bool,
    ) {
        if let Some(w) = self.wheels.get_mut(index) {
            w.drive = drive;
            w.steer = steer;
        } else if index == self.wheels.len() && index < 8 {
            let [x, y, z, w] = base;
            self.wheels.push(Wheel {
                id: Id {
                    index: index as u32,
                    generation: 0,
                },
                mount: V3::from_array(mount),
                base: Quat::new(x, y, z, w),
                radius,
                drive,
                steer,
                compression: 0.,
                spin: 0.,
                contact: false,
            });
        }
    }

    pub fn placement(&self, index: usize, p: V, q: V4) -> Option<(V, V4)> {
        let [x, y, z, w] = q;
        let pose = self.wheel_pose(
            self.wheels.get(index)?,
            Transform {
                p: V3::from_array(p),
                q: Quat::new(x, y, z, w),
            },
        );
        Some((pose.p.to_array(), [pose.q.x, pose.q.y, pose.q.z, pose.q.w]))
    }

    pub fn status(&self, velocity: V, rotation: V4) -> (f32, usize, usize, f32) {
        let [x, y, z, w] = rotation;
        let forward = rotate(Quat::new(x, y, z, w), FORWARD);
        (
            V3::from_array(velocity).dot(forward),
            self.wheels.len(),
            self.wheels.iter().filter(|w| w.contact).count(),
            self.angle * 180. / SWIFT_FLOAT_PI,
        )
    }

    pub(super) fn draw(&self, t: &mut Tables, xf: Transform) {
        for w in &self.wheels {
            let Some(i) = t.resolve(w.id) else { continue };
            let pose = self.wheel_pose(w, xf);
            let transform = matrix(pose, t.nodes[i].pose.scale);
            if t.driven.insert(w.id, transform) != Some(transform) {
                t.queue(i)
            }
        }
    }
}

impl Snapshot<'_> {
    pub(crate) fn vehicle(&self, id: Id) -> Option<(f32, usize, usize, f32)> {
        let bodies = &self.data.bodies;
        let v = bodies.vehicles.get(bodies.handles.get(&self.key(id)?)?)?;
        let world = bodies.world.as_ref()?;
        let q = world.rotation(v.handle);
        Some(v.status(
            world.linear_velocity(v.handle).to_array(),
            [q.x, q.y, q.z, q.w],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{FORWARD, Quat, Suspension, Vehicle, rotate};
    use crate::{DocumentScene, NoPhysics, Rest, Trust};
    use loom_compiler::{Options, compile, libraries::Libraries};
    use loom_runtime::{
        binary::DecodeProfile,
        document::decode,
        model::SlotId,
        session::{Event, Input, Session},
    };

    #[test]
    fn a_wheel_follows_the_changes_of_its_body() {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = r#"import g3d
state changed = false
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
    Mesh(.plane).size([200, 1, 200]).body3d(.static)
    Mesh(.box).size([1.6, 0.5, 3]).position([0, 1, 0]).body3d(.vehicle).id("car")
    Mesh(.box).size([1.6, 0.5, 3]).position([2, 1, 0]).body3d(.vehicle).id("trailer")
    Mesh(.cylinder).size([0.7, 0.3, 0.7]).position([1, 0.75, 0]).body3d(.wheel, vehicle: changed ? "trailer" : "car").id("moved")
    Mesh(.cylinder).size([0.7, 0.3, 0.7]).position([-0.9, 0.75, 0]).body3d(.wheel, vehicle: "car", drive: !changed, steer: changed).id("kept")
}.frame(height: 300)"#;
        let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let mut session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::User);
        let mut wheels = |session: &Session<'_>, frames: usize, dt: f64| {
            for _ in 0..frames {
                scene
                    .frame_session(session, 1, root, dt, [400., 300.], &mut NoPhysics, &mut Rest)
                    .unwrap();
            }
            let vehicles = &scene.driver.scene.bodies().vehicles;
            let kept = vehicles.values().flat_map(|v| &v.wheels).find(|w| w.mount.x < -0.5).unwrap();
            (
                vehicles.values().map(|v| v.wheels.len()).collect::<Vec<_>>(),
                [kept.drive, kept.steer],
                kept.mount,
            )
        };
        let (counts, flags, mount) = wheels(&session, 7, 1. / 60.);
        assert_eq!((counts, flags), (vec![2, 0], [true, false]));
        session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
        assert_eq!(wheels(&session, 1, 0.), (vec![1, 1], [false, true], mount));
    }

    #[test]
    fn a_front_wheel_points_to_the_side_of_the_turn() {
        let spec = Suspension { engine: 9., brake: 20., steer: 0.5, hertz: 4., damping: 0.5, travel: 0.3, grip: 1.3 };
        let still = [0., 0., 0., 1.];
        for angle in [0.5, -0.5] {
            let mut car = Vehicle::new(0, 0, spec);
            car.wheel(0, [0., 0., -1.], still, 0.35, true, true);
            car.angle = angle;
            let (_, [x, y, z, w]) = car.placement(0, [0.; 3], still).unwrap();
            let ahead = rotate(Quat::new(x, y, z, w), FORWARD);
            assert!(ahead.x * angle > 0.2 && ahead.z < -0.8, "{angle} {ahead:?}");
        }
    }
}
