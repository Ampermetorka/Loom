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
    drag: bool,
}

const REACH: f32 = 10_000.;

struct Held {
    key: u64,
    depth: f32,
    offset: V3,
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
    held: Option<Held>,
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

    pub(super) fn grab(&mut self, o: V, d: V, limit: f32) -> Option<bool> {
        let (o, d) = (V3::from_array(o), V3::from_array(d));
        let (key, at) = self
            .bodies
            .iter()
            .filter(|(key, _)| self.specs.get(key).is_some_and(|spec| spec.drag))
            .filter_map(|(&key, live)| Some((key, live.body.raycast(o, o + d * REACH)?.0)))
            .filter(|hit| hit.1 < limit)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let body = &mut self.bodies.get_mut(&key)?.body;
        self.notes.wake(key, body);
        let depth = at * REACH;
        let offset = body.begin_grab(o + d * depth, f32::MAX);
        self.held = offset.map(|offset| Held { key, depth, offset });
        Some(self.held.is_some())
    }

    pub(super) fn pull(&mut self, ray: Option<(V, V)>) -> Option<bool> {
        let held = self.held.as_ref()?;
        if let Some((o, d)) = ray
            && let Some(live) = self.bodies.get_mut(&held.key)
        {
            let point = V3::from_array(o) + V3::from_array(d) * held.depth;
            live.body.update_grab(Some(point + held.offset));
        }
        Some(true)
    }

    pub(super) fn release(&mut self) -> Option<bool> {
        let held = self.held.take()?;
        if let Some(live) = self.bodies.get_mut(&held.key) {
            live.body.update_grab(None);
        }
        Some(true)
    }

    pub(super) fn reset(&mut self) {
        self.bodies.clear();
        self.held = None;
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
            drag: body.boolean("drag", false),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DocumentScene, NoPhysics, Rest};
    use loom_compiler::{Options, compile, libraries::Libraries};
    use loom_runtime::{binary::DecodeProfile, document::decode, model::SlotId, session::{Event, Input, Session}};

    fn encoded(source: &str) -> Vec<u8> {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        compile(source, &options).unwrap().document.encoded().unwrap()
    }

    fn open(source: &str, size: [f32; 2], test: impl FnOnce(&mut DocumentScene, &dyn Fn(&mut DocumentScene, usize))) {
        let bytes = encoded(source);
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let run = |scene: &mut DocumentScene, frames| {
            for _ in 0..frames {
                scene.frame_session(&session, 1, root, 1. / 60., size, &mut NoPhysics, &mut Rest).unwrap();
            }
        };
        let mut scene = DocumentScene::new(Trust::App);
        run(&mut scene, 1);
        test(&mut scene, &run);
    }

    #[test]
    fn a_world_that_was_too_slow_goes_on_with_new_arguments_of_its_scene() {
        let bytes = encoded(
            r##"state gust = 1
            state color = "#ff0000"
            Scene3D(camera: .ortho(size: 10), gust: gust) {
                Mesh(.sphere).position([0, 5, 0]).body3d(.dynamic).material(.lambert(color))
            }.frame(width: 100, height: 100)"##,
        );
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let mut session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::App);
        let mut run = |session: &Session<'_>, stops: bool| {
            for _ in 0..3 {
                scene.frame_session(session, 1, root, 1. / 60., [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
            }
            let watchdog = scene.driver.scene.bodies().watchdog();
            watchdog.paused |= stops;
            watchdog.paused
        };
        run(&session, true);
        assert!(run(&session, false));
        session.step(&[Event::Set(SlotId(1), Input::Text("#00ff00"))]).unwrap();
        assert!(run(&session, false));
        session.step(&[Event::Set(SlotId(0), Input::Int(2))]).unwrap();
        assert!(!run(&session, false));
    }

    fn body<'a>(scene: &'a DocumentScene, id: &str) -> &'a Live {
        let soft = &scene.driver.deformables;
        let (key, _) = soft.notes.names.iter().find(|(_, name)| *name == id).unwrap();
        &soft.bodies[key]
    }

    #[test]
    fn the_bubble_of_the_gallery_deforms_when_it_is_pulled() {
        let source = include_str!("../../../../Tests/Fixtures/gallery/physics-soft-cloth-3d/page.loom");
        open(source, [400., 318.], |scene, run| {
            assert_eq!(scene.driver.deformables.bodies.len(), 3);
            let before = body(scene, "bubble").body.positions.clone();
            let start = body(scene, "bubble").body.center() + V3::new(0., 0., 5.);
            let forward = [0., 0., -1.];
            let limit = scene.driver.scene.bodies().reach(start.to_array(), forward);
            assert_eq!(scene.driver.deformables.grab(start.to_array(), forward, limit), Some(true));
            let end = start + V3::new(0.25, 0.4, 0.);
            assert_eq!(scene.driver.deformables.pull(Some((end.to_array(), forward))), Some(true));
            run(scene, 30);
            let live = body(scene, "bubble");
            assert_ne!(live.body.positions, before);
            assert!(!live.mesh.as_ref().unwrap().indices().is_empty());
            assert!(live.body.measure() / live.body.rest_measure > 0.5);
            assert_eq!(scene.driver.deformables.release(), Some(true));
            let mut times = Vec::new();
            for i in 0..240 {
                if i % 45 == 0 {
                    scene.driver.scene.bodies().wake();
                    scene.driver.deformables.wake();
                }
                let start = std::time::Instant::now();
                run(scene, 1);
                if i >= 20 { times.push(start.elapsed().as_secs_f64() * 1000.); }
            }
            times.sort_unstable_by(f64::total_cmp);
            println!("physics2-bench physics-soft-cloth-3d median={} ms p95={} ms", times[times.len() / 2], times[209]);
            assert!(!scene.driver.paused);
        });
    }

    #[test]
    fn the_bubble_of_the_gallery_follows_a_fast_pointer_across_its_middle() {
        let source = include_str!("../../../../Tests/Fixtures/gallery/physics-soft-cloth-3d/page.loom");
        open(source, [400., 318.], |scene, run| {
            let from = body(scene, "bubble").body.center();
            let start = from + V3::new(-0.6, 0., 5.);
            let forward = [0., 0., -1.];
            let limit = scene.driver.scene.bodies().reach(start.to_array(), forward);
            assert_eq!(scene.driver.deformables.grab(start.to_array(), forward, limit), Some(true));
            let end = start + V3::new(3., 0.5, 0.);
            assert_eq!(scene.driver.deformables.pull(Some((end.to_array(), forward))), Some(true));
            run(scene, 60);
            let moved = body(scene, "bubble").body.center() - from;
            assert!(moved.x > 1.5, "{moved:?}");
        });
    }

    const SHELF: &str = r#"Scene3D(gravity: [0, 0, 0], camera: .ortho(size: 10, position: [0, 0, 10], target: [0, 0, 0])) {
        Mesh(.sphere).size(1).position([-3, 0, 0]).body3d(.soft, drag: true).id("bubble")
        Mesh(.sphere).size(1).position([-3, 0, -2]).body3d(.soft, drag: true).id("behind")
        Mesh(.plane).size([2, 2, 0.1]).position([0, 3, 0]).body3d(.cloth, drag: true).id("sail")
        Mesh(.box).size([2, 0.1, 0.1]).position([0, -3, 0]).body3d(.rope, drag: true).id("rope")
        Mesh(.sphere).size(1).position([3, 0, 0]).body3d(.soft).id("stone")
        Mesh(.sphere).size(1).position([3, 3, 0]).body3d(.soft, drag: true).id("hidden")
        Mesh(.box).size([2, 2, 0.2]).position([3, 3, 2]).body3d(.static)
        Mesh(.box).size(1).position([-3, -3, 0]).body3d(.dynamic, drag: true).id("crate")
    }.frame(width: 100, height: 100)"#;

    fn at(x: f64, y: f64) -> [f64; 2] {
        [50. + 10. * x, 50. - 10. * y]
    }

    #[test]
    fn the_pointer_pulls_what_can_be_dragged_and_nothing_behind_a_wall() {
        open(SHELF, [100., 100.], |scene, run| {
            for (id, x, y) in [("bubble", -3., 0.), ("sail", 0.2, 3.1), ("rope", 0., -3.)] {
                assert!(scene.grab(at(x, y), 0), "{id}");
                assert!(scene.grab(at(x + 1., y + 0.5), 1), "{id}");
                run(scene, 60);
                let center = body(scene, id).body.center();
                assert!((center.x - x as f32 - 1.).abs() < 0.5 && (center.y - y as f32 - 0.5).abs() < 0.5, "{id} {center:?}");
                assert!(scene.grab(at(x + 1., y + 0.5), 2), "{id}");
                assert!(!scene.grab(at(x, y), 1) && !scene.grab(at(x, y), 2), "{id}");
            }
            assert!(body(scene, "behind").body.center().dist(V3::new(-3., 0., -2.)) < 0.01);
            for (x, y) in [(3., 0.), (3., 3.), (-1.5, 1.5)] {
                assert!(!scene.grab(at(x, y), 0), "{x} {y}");
                assert!(!scene.grab(at(x, y), 1), "{x} {y}");
            }
        });
    }

    #[test]
    fn a_held_soft_body_stays_under_the_pointer_and_is_let_go() {
        open(SHELF, [100., 100.], |scene, run| {
            let held = [at(-2.9, 0.1); 2];
            let start = body(scene, "bubble").body.center();
            for (phase, point) in held.into_iter().enumerate() {
                assert!(scene.grab(point, phase as u32));
            }
            run(scene, 30);
            assert!(body(scene, "bubble").body.center().dist(start) < 0.01);
            assert!(scene.grab(held[0], 2));
            let (&key, _) = scene.driver.deformables.notes.names.iter().find(|(_, name)| *name == "bubble").unwrap();
            assert!(scene.driver.deformables.command(key, "g3d.setVelocity", [2., 0., 0.]));
            run(scene, 60);
            assert!(body(scene, "bubble").body.center().x > start.x + 0.4);
        });
    }

    #[test]
    fn a_new_press_lets_go_of_what_was_held() {
        open(SHELF, [100., 100.], |scene, _| {
            for [first, second] in [[at(-3., 0.), at(-3., -3.)], [at(-3., -3.), at(-3., 0.)]] {
                assert!(scene.grab(first, 0) && scene.grab(second, 0));
                assert!(scene.grab(second, 2));
                assert!(!scene.grab(second, 2));
            }
        });
    }
}
