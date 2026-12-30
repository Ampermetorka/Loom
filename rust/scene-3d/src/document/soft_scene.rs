use super::*;
use crate::tree::rigid::rotation;
use loom_physics::deformables::{
    ParticleBody, ParticleBodySpec, ParticleKind, ParticleObstacles, ParticleSensorTracker,
    ParticleSurface, ParticleSurfaces,
};
use loom_physics::fields::{Field, acceleration};
use loom_physics::math::V3;
use loom_raster_3d::Mesh as ImageMesh;
use loom_runtime::host::SceneEvent;

#[derive(Clone, Copy, PartialEq)]
struct Definition {
    spec: ParticleBodySpec,
    gravity_scale: f32,
    category: u32,
    mask: u32,
}

struct Live {
    id: Id,
    body: ParticleBody,
    inside: ParticleSensorTracker,
    mesh: Option<ImageMesh>,
}

#[derive(Default)]
pub(crate) struct Notes {
    pub heard: Vec<&'static str>,
    pub events: Vec<SceneEvent>,
    names: HashMap<u64, String>,
}

impl Notes {
    fn add(&mut self, handler: &'static str, sensor: Option<&str>, key: u64) {
        if self.events.len() < 16 && self.heard.contains(&handler) {
            let name = self.names.get(&key).cloned().unwrap_or_default();
            let bodies = sensor.map(str::to_owned).into_iter().chain([name]).collect();
            self.events.push(SceneEvent::Physics { handler, bodies, impulse: None });
        }
    }

    fn tear(&mut self, key: u64, edges: usize) {
        if edges > 0 && self.events.len() < 16 {
            let name = self.names.get(&key).cloned().unwrap_or_default();
            self.events.push(SceneEvent::Break(name, "edge", edges as f64));
        }
    }

    fn wake(&mut self, key: u64, body: &mut ParticleBody) {
        if body.sleeping {
            self.add("physicsWake3d", None, key);
        }
        body.wake();
    }
}

#[derive(Default)]
pub(crate) struct Deformables {
    pub notes: Notes,
    pub fields: Vec<Field>,
    specs: HashMap<u64, Definition>,
    bodies: HashMap<u64, Live>,
    previous: Vec<usize>,
    time: f64,
    authored_gravity: Option<V>,
    gravity: V,
    seed: u64,
}

fn dimensions(world: Matrix, size: V, trust: Trust) -> V {
    let max = trust.body_limits().max_extent;
    std::array::from_fn(|i| (length(xyz(world[i])) * size[i].abs()).clamp(0.01, max))
}

impl Deformables {
    pub(super) fn raycast(
        &self,
        start: V3,
        end: V3,
        mask: u32,
        limit: f32,
    ) -> Option<(Id, f32, V3)> {
        self.bodies
            .values()
            .filter_map(|item| {
                if item.body.category & mask == 0 {
                    return None;
                }
                let (fraction, normal) = item.body.raycast(start, end)?;
                (fraction < limit).then_some((item.id, fraction, normal))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.index.cmp(&b.0.index)))
    }

    pub(super) fn within(&self, low: V, high: V) -> impl Iterator<Item = Id> {
        self.bodies.values().filter_map(move |item| {
            let (lower, upper) = item.body.bounds();
            let r = item.body.radius;
            let apart = |((lower, upper), (low, high)): ((f32, f32), (f32, f32))| {
                upper + r < low || lower - r > high
            };
            let sides = lower.to_array().into_iter().zip(upper.to_array()).zip(low.into_iter().zip(high));
            (!sides.into_iter().any(apart)).then_some(item.id)
        })
    }

    pub(super) fn wake(&mut self) {
        let mut bodies: Vec<_> = self.bodies.iter_mut().collect();
        bodies.sort_unstable_by_key(|(_, live)| live.id.index);
        for (&key, live) in bodies {
            self.notes.wake(key, &mut live.body);
        }
    }

    pub(super) fn command(&mut self, key: u64, name: &str, v: V) -> bool {
        let Some(live) = self.bodies.get_mut(&key) else {
            return false;
        };
        let place = name == "g3d.place";
        if !place && !matches!(name, "g3d.push" | "g3d.setVelocity") {
            return false;
        }
        self.notes.wake(key, &mut live.body);
        let mut v = V3::from_array(v);
        if place {
            live.body.move_by(v - live.body.center());
            v = V3::ZERO;
        }
        live.body.kick(v, name != "g3d.push");
        live.mesh = None;
        true
    }

    pub(super) fn reset(&mut self) {
        self.bodies.clear();
        self.notes.events.clear();
        self.time = 0.;
    }

    pub(super) fn set_gravity(&mut self, gravity: V) {
        if self.gravity != gravity {
            self.wake();
            self.gravity = gravity;
        }
    }

    pub(super) fn configure(&mut self, record: Record<'_>) -> V {
        let gravity = record.vector("gravity", [0., -9.81, 0.]);
        if self.authored_gravity.replace(gravity) != Some(gravity) {
            self.set_gravity(gravity);
        }
        self.seed = record
            .get("seed")
            .and_then(|v| record.values.double(v))
            .filter(|n| n.is_finite())
            .unwrap_or(1.)
            .abs()
            .clamp(1., 9_007_199_254_740_991.) as u64;
        self.gravity
    }

    pub(super) fn track(
        &mut self,
        key: u64,
        r: Record<'_>,
        props: &[EvaluatedProperty],
        size: V,
        filters: (u32, u32),
    ) {
        let body = Record::new(r.values, r.get("body").unwrap_or(Value::Null));
        let kind = body.text("type").unwrap_or("");
        let id = match property(props, 48) {
            Value::String(id) => r.values.string(id).unwrap_or(""),
            _ => "",
        };
        if kind.is_empty() || id.is_empty() {
            self.notes.names.remove(&key);
        } else if self.notes.names.get(&key).is_none_or(|name| name != id) {
            self.notes.names.insert(key, id.to_owned());
        }
        let (category, mask) = filters;
        let mesh = r.text("kind") == Some("mesh");
        let Some(kind) = ParticleKind::from_raw(kind)
            .filter(|k| mesh && !matches!(k, ParticleKind::Fluid | ParticleKind::Particles))
        else {
            self.specs.remove(&key);
            self.bodies.remove(&key);
            return;
        };
        let mut spec = ParticleBodySpec::new(
            kind,
            V3::ZERO,
            V3::from_array(size),
            body.float("particles", 24.)
                .clamp(4., ParticleBody::MAX_PARTICLES as f32) as usize,
        );
        spec.is_3d = true;
        spec.seed = id.as_bytes().iter().fold(self.seed, |salt, &b| {
            (salt ^ u64::from(b)).wrapping_mul(1099511628211)
        });
        spec.pressure = body.float("pressure", 1.).clamp(0.1, 2.);
        spec.compressibility = body.float("compressibility", 0.05).clamp(0., 20.);
        spec.minimum_measure = body.float("minVolume", 0.55).clamp(0.1, 1.);
        spec.stiffness = body.float("stiffness", 0.65).clamp(0.05, 1.);
        spec.tear_ratio = body.float("tear", 0.).clamp(0., 20.);
        spec.damping = body.float("linearDamping", 4.).clamp(0., 60.);
        spec.pinned = body.boolean("pinned", false);
        spec.velocity = V3::from_array(
            body.vector("velocity", [0.; 3])
                .map(|n| n.clamp(-400., 400.)),
        );
        let definition = Definition {
            spec,
            gravity_scale: body.float("gravityScale", 1.).clamp(-10., 10.),
            category,
            mask,
        };
        if self.specs.insert(key, definition) != Some(definition) {
            self.bodies.remove(&key);
        }
    }

    pub(super) fn retain(&mut self, next: &HashMap<u64, Option<u64>>) {
        self.specs.retain(|k, _| next.contains_key(k));
        self.bodies.retain(|k, _| next.contains_key(k));
        self.notes.names.retain(|k, _| next.contains_key(k));
    }

    pub(crate) fn paint(
        &mut self,
        snapshot: &Snapshot<'_>,
        picture: &mut crate::raster::Picture,
        trust: Trust,
        dt: f64,
    ) -> bool {
        for i in self.previous.drain(..) {
            picture.update_slot(i, snapshot.at(i), snapshot);
        }
        if self.specs.is_empty() {
            return false;
        }
        self.bodies.retain(|&key, live| {
            snapshot.authored(key) == Some(live.id)
                && snapshot.get(live.id).is_some_and(|p| p.shown)
        });
        let cap: usize = if trust == Trust::Untrusted { 96 } else { 384 };
        let mut left =
            cap.saturating_sub(self.bodies.values().map(|v| v.body.positions.len()).sum());
        let (obstacles, sensors) = snapshot.colliders(&self.notes.names);
        for &slot in &picture.slots {
            let Some((id, p)) = snapshot.at(slot) else {
                continue;
            };
            let Some(key) = snapshot.key(id) else {
                continue;
            };
            let center = V3::from_array(xyz(p.world[3]));
            let Some(def) = self.specs.get(&key) else {
                continue;
            };
            if left < 8 || self.bodies.contains_key(&key) {
                continue;
            }
            let mut spec = def.spec;
            spec.size = V3::from_array(dimensions(p.world, spec.size.to_array(), trust));
            spec.center = center;
            spec.count = spec.count.min(left);
            let mut body = ParticleBody::from_spec(spec);
            if body.positions.len() > left {
                continue;
            }
            left -= body.positions.len();
            body.rotate(rotation(p.world), center);
            body.gravity_scale = def.gravity_scale;
            body.category = def.category;
            body.mask = def.mask;
            self.bodies.insert(
                key,
                Live {
                    id,
                    body,
                    inside: ParticleSensorTracker::new(),
                    mesh: None,
                },
            );
        }
        let h = 1. / 240.;
        if self.bodies.values().any(|v| !v.body.sleeping) {
            self.time += dt;
        }
        let steps = ((self.time / h) as usize).min(8);
        if steps > 0 {
            self.time = (self.time - steps as f64 * h) % h;
        }
        let mut surfaces = Vec::new();
        if steps > 0 && self.bodies.len() > 1 {
            for &slot in &picture.slots {
                if let Some(key) = snapshot.at(slot).and_then(|(id, _)| snapshot.key(id))
                    && let Some(live) = self.bodies.get(&key)
                    && let Some(surface) = ParticleSurface::new(&live.body)
                {
                    surfaces.push((key, surface));
                }
            }
        }
        let mut active = false;
        for (item, &slot) in picture.scene.instances.iter_mut().zip(&picture.slots) {
            let Some(key) = snapshot.at(slot).and_then(|(id, _)| snapshot.key(id)) else {
                continue;
            };
            let Some(live) = self.bodies.get_mut(&key) else {
                continue;
            };
            let b = &mut live.body;
            if steps > 0 && !b.sleeping {
                let (lower, upper) = b.bounds();
                let others = surfaces
                    .iter()
                    .filter(|(other, s)| {
                        *other != key
                            && s.category & b.mask != 0
                            && s.mask & b.category != 0
                            && s.overlaps(lower, upper, b.radius + 0.3)
                    })
                    .map(|(_, s)| s.clone())
                    .collect();
                let contacts = ParticleSurfaces::new(others, b.radius);
                let colliders: Vec<_> = obstacles
                    .iter()
                    .filter(|c| c.category & b.mask != 0 && c.mask & b.category != 0)
                    .cloned()
                    .collect();
                let blocks = ParticleObstacles::new(&colliders, b.radius);
                let mut torn = 0;
                let (gravity, category) = (V3::from_array(self.gravity), b.category);
                let own = gravity * b.gravity_scale;
                for _ in 0..steps {
                    if b.sleeping { break; }
                    b.step_with(
                        gravity,
                        |p, v| acceleration(&self.fields, p, v, own, category),
                        |p, prev, _| contacts.project(blocks.project(p, prev)),
                    );
                    torn += b.torn;
                }
                live.inside.track(b, &sensors, |sensor, entered| {
                    let handler = if entered { "physicsSensorEnter3d" } else { "physicsSensorExit3d" };
                    self.notes.add(handler, Some(sensor), key);
                });
                self.notes.tear(key, torn);
                if b.sleeping {
                    self.notes.add("physicsSleep3d", None, key);
                }
                live.mesh = deformed_mesh::draw(
                    b,
                    if b.sleeping {
                        1.
                    } else {
                        (self.time / h) as f32
                    },
                );
            } else if live.mesh.is_none() {
                live.mesh = deformed_mesh::draw(b, 1.);
            }
            if let Some(mesh) = &live.mesh {
                item.mesh = mesh.clone();
                item.transform = IDENTITY;
                self.previous.push(slot);
            }
            active |= !b.sleeping;
        }
        active
    }
}
