use super::*;
use crate::tree::{attachment::Attachment, rigid::Note};
use loom_game::{NavShape, Point};

#[derive(Debug, PartialEq)]
pub enum GameAnswer {
    Body(BodyState),
    Ray {
        id: String,
        point: [f64; 3],
        normal: [f64; 3],
        fraction: Option<f64>,
    },
    Contacts(Vec<(String, V, V, f32)>),
    Vehicle {
        speed: f64,
        wheels: usize,
        contacts: usize,
        steer: f64,
    },
    Path(Vec<[f64; 3]>),
    Point([f64; 3]),
    Grid(GridAnswer),
    Time(f64),
    Height(f64),
    Names(Vec<String>),
    Flag(bool),
    TickBudget {
        budget_ms: f64,
        last_ms: f64,
        max_ms: f64,
        frozen: bool,
        diagnostic: String,
    },
    Node(String),
    Pick {
        id: String,
        point: [f64; 3],
    },
}

fn number(values: Values<'_>, value: Value) -> Option<f32> {
    values
        .double(value)
        .filter(|x| x.is_finite())
        .map(|x| scalar(x, 0.))
}

fn rotation(values: Values<'_>, value: Value) -> Option<[f32; 4]> {
    let Value::List(list) = value else { return None };
    let parts = values.list(list).ok()?.get(..4)?;
    let mut turn = [0.; 4];
    for (part, &value) in turn.iter_mut().zip(parts) {
        *part = values.double(value).map(|n| n as f32).filter(|n| n.is_finite())?;
    }
    let length = turn.iter().map(|n| n * n).sum::<f32>().sqrt();
    (length > 1e-6 && length.is_finite()).then(|| turn.map(|n| n / length))
}

fn model_command<'a>(values: Values<'a>, name: &str, args: &[Value]) -> Option<ModelCommand<'a>> {
    let float = |i: usize| args.get(i).and_then(|&v| number(values, v));
    Some(match name {
        "g3d.play" => {
            let Some(&Value::String(clip)) = args.get(1) else { return None };
            ModelCommand::Play {
                clip: values.string(clip).ok()?,
                looped: args.get(2).is_none_or(|&v| values.truth(v) == Ok(true)),
                blend: float(3).unwrap_or(0.),
                speed: float(4),
            }
        }
        "g3d.setSpeed" => ModelCommand::Speed(float(1)?),
        "g3d.setTime" => ModelCommand::Time(float(1)?),
        _ => ModelCommand::Stop,
    })
}

fn point(values: Values<'_>, value: Value) -> Option<Point> {
    let Value::List(r) = value else { return None };
    let l = values.list(r).ok()?;
    if !(2..=3).contains(&l.len()) {
        return None;
    }
    Some([number(values, l[0])?, number(values, *l.last()?)?])
}

fn components(values: Values<'_>, value: Value) -> Option<V> {
    let Value::List(list) = value else { return None };
    let items = values.list(list).ok()?;
    let n = |i: usize| {
        values
            .double(*items.get(i)?)
            .filter(|n| n.is_finite())
            .map(|n| n.clamp(-1e7, 1e7) as f32)
    };
    Some([n(0)?, n(1)?, n(2)?])
}

fn shape(values: Values<'_>, value: Value) -> Option<NavShape> {
    if let Value::List(r) = value {
        let l = values.list(r).ok()?;
        let n = |i| l.get(i).and_then(|&v| number(values, v));
        return match l.len() {
            3 => NavShape::circle(n(0)?, n(1)?, n(2)?),
            4 | 5 => NavShape::rectangle(
                n(0)?,
                n(1)?,
                n(2)?,
                n(3)?,
                if l.len() == 5 { n(4)? } else { 0. },
            ),
            _ => None,
        };
    }
    let r = Record::new(values, value);
    let n = |a, b| {
        r.get(a)
            .or_else(|| r.get(b))
            .and_then(|v| number(values, v))
    };
    let x = n("x", "x")?;
    let z = n("z", "z")?;
    if let Some(radius) = n("r", "radius") {
        return NavShape::circle(x, z, radius);
    }
    NavShape::rectangle(
        x,
        z,
        n("w", "width")?,
        n("d", "depth")?,
        n("rot", "rotation").unwrap_or(0.),
    )
}

struct Grid {
    origin: Point,
    size: Point,
    cell: f32,
    blocked: Vec<NavShape>,
    open: Vec<NavShape>,
    changed: bool,
}

impl Grid {
    fn read(node: Record<'_>, limit: usize) -> Option<Self> {
        let r = Record::new(node.values, node.get("navgrid")?);
        let shapes = |name, cap| -> Vec<_> {
            let items = r.list(name).unwrap_or_default().iter();
            items.filter_map(|&v| shape(r.values, v)).take(cap).collect()
        };
        let blocked = shapes("blocked", limit);
        let open = shapes("open", limit - blocked.len());
        Some(Self {
            origin: r.get("origin").and_then(|v| point(r.values, v)).unwrap_or([0.; 2]),
            size: point(r.values, r.get("size")?)?,
            cell: r.float("cell", 0.5).clamp(0.05, 10.),
            blocked,
            open,
            changed: true,
        })
    }
}

#[derive(Default)]
pub(super) struct GridSources {
    names: Labels,
    tags: Labels,
    hover_blocked: std::collections::HashSet<u64>,
    pub grids: NavGrids,
    authored: HashMap<u64, Grid>,
}
impl GridSources {
    pub fn key(&self, name: &str) -> Option<u64> {
        self.names.first(name).map(|(_, key)| key)
    }
    pub fn reset(&mut self) {
        self.names.clear();
        self.tags.clear();
        self.hover_blocked.clear();
        self.authored.clear();
    }
    pub fn track(&mut self, i: usize, key: u64, props: &[EvaluatedProperty], node: Record<'_>, shapes: usize) {
        if let Some(grid) = Grid::read(node, shapes) {
            self.authored.insert(key, grid);
        } else {
            self.authored.remove(&key);
        }
        let label = if let Value::String(id) = property(props, 48) {
            node.values.string(id).ok()
        } else {
            None
        };
        self.names.track(i, key, label.filter(|s| !s.is_empty()));
        self.tags.track(i, key, node.text("tag"));
        if node.boolean("hoverable", true) {
            self.hover_blocked.remove(&key);
        } else {
            self.hover_blocked.insert(key);
        }
    }
}
fn sorted<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut kept = std::collections::BTreeMap::new();
    for name in names {
        kept.entry(loom_model_payload::clip_key(name)).or_insert(name);
    }
    kept.into_values().collect()
}

#[derive(Default)]
struct Labels {
    by_key: HashMap<u64, (usize, std::sync::Arc<str>)>,
    entries: HashMap<Box<str>, std::collections::BTreeMap<usize, u64>>,
}
impl Labels {
    fn clear(&mut self) {
        self.by_key.clear();
        self.entries.clear();
    }
    fn track(&mut self, i: usize, key: u64, label: Option<&str>) {
        if self.by_key.get(&key).map(|v| (v.0, v.1.as_ref())) == label.map(|s| (i, s)) {
            return;
        }
        if let Some((old, previous)) = self.by_key.remove(&key) {
            let previous = loom_model_payload::clip_key(&previous);
            if let Some(set) = self.entries.get_mut(&*previous) {
                set.remove(&old);
                if set.is_empty() {
                    self.entries.remove(&*previous);
                }
            }
        }
        if let Some(s) = label {
            let name = loom_model_payload::clip_key(s);
            if !self.entries.contains_key(&*name) {
                self.entries
                    .insert(name.as_ref().into(), Default::default());
            }
            if let Some(set) = self.entries.get_mut(&*name) {
                set.insert(i, key);
            }
            self.by_key.insert(key, (i, s.into()));
        }
    }
    fn all(&self, label: &str) -> Option<&std::collections::BTreeMap<usize, u64>> {
        self.entries.get(&*loom_model_payload::clip_key(label))
    }
    fn first(&self, label: &str) -> Option<(usize, u64)> {
        self.all(label)?
            .first_key_value()
            .map(|(&i, &key)| (i, key))
    }
}
impl Record<'_> {
    pub(super) fn attachment(self) -> Option<Attachment> {
        let value = self.get("attach")?;
        let r = Record::new(self.values, value);
        let named = |s: &&str| !s.is_empty();
        let joint = self.text("attach").or_else(|| r.text("joint")).or_else(|| r.text("_0")).filter(named);
        let to = r.text("to").filter(named);
        (joint.is_some() || to.is_some()).then(|| Attachment {
            to: to.map(str::to_owned),
            joint: joint.map(str::to_owned),
            target: None,
        })
    }
}
impl DocumentScene {
    pub(super) fn name_of(&self, snapshot: &Snapshot<'_>, mut id: Id) -> &str {
        loop {
            if let Some((_, s)) = snapshot
                .key(id)
                .and_then(|k| self.grid_sources.names.by_key.get(&k))
            {
                return s;
            }
            let Some(parent) = snapshot.parent(id) else {
                return "";
            };
            id = parent;
        }
    }
    pub(super) fn take_body_events(&mut self) -> Vec<loom_runtime::host::SceneEvent> {
        use loom_runtime::host::SceneEvent;
        let reports = &mut self.driver.scene.bodies().reports;
        let settled = std::mem::take(&mut reports.settled);
        if reports.collisions.is_empty() && reports.sensors.is_empty() && reports.arrivals.is_empty() && reports.broken.is_empty() && reports.notes.is_empty()
            && self.driver.deformables.notes.events.is_empty()
        {
            return if settled { vec![SceneEvent::Settled] } else { Vec::new() };
        }
        let mut reports = std::mem::take(reports);
        let snapshot = self.driver.scene.snapshot();
        let mut events = Vec::new();
        for (a, b, speed) in reports.collisions.drain(..) {
            let (a, b) = (self.name_of(&snapshot, a), self.name_of(&snapshot, b));
            if !a.is_empty() || !b.is_empty() {
                events.push(SceneEvent::Collision(a.into(), b.into(), (f64::from(speed) * 10000.).round() / 10000.));
            }
        }
        for (a, b) in reports.sensors.drain(..) {
            events.push(SceneEvent::Sensor(self.name_of(&snapshot, a).into(), self.name_of(&snapshot, b).into()));
        }
        for id in reports.arrivals.drain(..) {
            events.push(SceneEvent::Arrive(self.name_of(&snapshot, id).into()));
        }
        for Note { handler, bodies, impulse } in reports.notes.drain(..) {
            let name = |id: Id| {
                let key = snapshot.key(id)?;
                Some(self.grid_sources.names.by_key.get(&key)?.1.to_string())
            };
            let bodies = bodies.into_iter().map(|id| id.and_then(name).unwrap_or_default()).collect();
            events.push(SceneEvent::Physics { handler, bodies, impulse: impulse.map(f64::from) });
        }
        for (owner, kind, amount) in reports.broken.drain(..) {
            events.push(SceneEvent::Break(self.name_of(&snapshot, owner).into(), kind, f64::from(amount)));
        }
        events.append(&mut self.driver.deformables.notes.events);
        if settled { events.push(SceneEvent::Settled); }
        self.driver.scene.bodies().reports = reports;
        events
    }

    pub fn has_node(&self, id: &str) -> bool {
        self.grid_sources.names.first(id).is_some()
    }

    pub fn grab(&mut self, point: [f64; 2], phase: u32) -> bool {
        let ray = self.driver.view.and_then(|(projection, size)| projection.ray(point, size));
        let soft = &mut self.driver.deformables;
        let bodies = self.driver.scene.bodies();
        if phase == 0 {
            soft.release();
            bodies.pointer(2, None);
        }
        let held = match phase {
            0 => ray.and_then(|(o, d)| soft.grab(o, d, bodies.reach(o, d))),
            1 => soft.pull(ray),
            _ => soft.release(),
        };
        held.unwrap_or_else(|| bodies.pointer(phase, ray))
    }

    pub fn panels(&self) -> Vec<loom_runtime::host::ScenePanel> {
        let panels = &self.driver.panels.views;
        if panels.is_empty() {
            return Vec::new();
        }
        let s = self.driver.scene.snapshot();
        let placed = |panel: &crate::PanelView| {
            let identity = s.key(panel.id)?;
            let [a, b, _, c] = panel.placement.matrix.map(|column| column.map(f64::from));
            Some(loom_runtime::host::ScenePanel {
                image: self.driver.panels.image(panel.id),
                scale: panel.scale,
                identity,
                pose: [a[0], a[1], a[3], b[0], b[1], b[3], c[0], c[1], c[3]],
                depth: [a[2], b[2], c[2]],
                takes_hits: panel.pixels.is_some()
                    && panel.placement.hittable()
                    && !self.grid_sources.hover_blocked.contains(&identity),
            })
        };
        panels.iter().filter_map(placed).collect()
    }

    pub fn pointer_hit(&self, point: [f64; 2], hover: bool) -> Option<(String, [f64; 3])> {
        let (projection, size) = self.driver.view?;
        let (o, d) = projection.ray(point, size)?;
        let s = self.driver.scene.snapshot();
        let hit = s.pick(o, d, |mut id| {
            if !hover {
                return true;
            }
            loop {
                if s.key(id)
                    .is_some_and(|k| self.grid_sources.hover_blocked.contains(&k))
                {
                    return false;
                }
                let Some(p) = s.parent(id) else { return true };
                id = p;
            }
        });
        if let Some((id, p)) = hit {
            let name = self.name_of(&s, id);
            if !hover || !name.is_empty() {
                return Some((name.to_owned(), rounded(p)));
            }
        }
        if hover {
            return Some((String::new(), [0.; 3]));
        }
        let t = -o[1] / d[1];
        (d[1].abs() > 1e-5 && t > 0.).then(|| {
            let ground = sub(o, scale(d, o[1] / d[1]));
            (String::new(), rounded([ground[0], 0., ground[2]]))
        })
    }
    pub fn query(
        &mut self,
        session: &Session<'_>,
        session_id: u64,
        name: &str,
        args: &[Value],
        now: f64,
    ) -> Option<GameAnswer> {
        let (s, _, rev) = self.stamp?;
        if s != session_id || rev != session.revision() {
            return None;
        }
        let values = session.values();
        if matches!(name, "g3d.path" | "g3d.reachable" | "g3d.nearestFree") {
            return self.grid_query(values, name, args, now);
        }
        self.world_query(values, name, args)
    }

    pub fn grid_query(
        &mut self,
        values: Values<'_>,
        name: &str,
        args: &[Value],
        now: f64,
    ) -> Option<GameAnswer> {
        let Value::String(label) = *args.first()? else {
            return None;
        };
        let limits = self.trust.navigation_limits();
        let GridSources { names, grids, authored, .. } = &mut self.grid_sources;
        if !grids.admit(limits, now) {
            return None;
        }
        let (_, key) = names.first(values.string(label).ok()?)?;
        let id = self.driver.scene.authored(key)?;
        let grid = authored.get_mut(&key)?;
        if grid.changed || !grids.contains(id) {
            if !grids.configure(id, self.trust, grid.origin, grid.size, grid.cell, &grid.blocked, &grid.open) {
                return None;
            }
            grid.changed = false;
        }
        let p = |i| args.get(i).and_then(|&v| point(values, v));
        let (query, radius) = match name {
            "g3d.path" => (GridQuery::Path(p(1)?, p(2)?), 3),
            "g3d.reachable" => (GridQuery::Reachable(p(1)?, p(2)?), 3),
            _ => (GridQuery::NearestFree(p(1)?), 2),
        };
        let radius = args.get(radius).and_then(|&v| number(values, v)).unwrap_or(0.);
        grids.answer(id, limits, query, radius).map(GameAnswer::Grid)
    }

    pub(super) fn resolve_targets(&mut self) {
        for c in self
            .driver
            .scene
            .bodies()
            .constraints
            .specs
            .values_mut()
            .flatten()
        {
            c.key = self.grid_sources.names.first(&c.target).map(|(_, key)| key);
        }
        for spec in self.driver.scene.bodies().wheels.values_mut() {
            spec.chassis = self
                .grid_sources
                .names
                .first(&spec.name)
                .map(|(_, key)| key);
        }
        self.driver.aim(|name| self.grid_sources.names.first(name).map(|(_, key)| key));
        for spec in self.driver.scene.attachments().specs.values_mut() {
            spec.target = spec.to.as_ref().and_then(|to| self.grid_sources.names.first(to)).map(|(_, key)| key);
        }
    }
    pub fn world_action(&mut self, values: Values<'_>, name: &str, args: &[Value]) -> bool {
        let vector = |start: usize| -> Option<V> {
            let n = |i: usize| number(values, *args.get(start + i)?);
            Some([n(0)?, n(1)?, n(2)?])
        };
        match name {
            "g3d.setCamera" | "g3d.cameraShake" => {
                match GameCommand::read(name, args, values, |_| None) {
                    Some(GameCommand::SetCamera(view)) => self.driver.camera.override_view = view,
                    Some(GameCommand::Shake(amount)) => self.driver.camera.shake(amount),
                    _ => return false,
                }
                if let Some((projection, size)) = &mut self.driver.view {
                    let snapshot = self.driver.scene.snapshot();
                    *projection = self.driver.camera.preview(&snapshot, 0., None).project(size.map(|v| v as f32));
                }
                true
            }
            "g3d.gravity" => {
                let Some(gravity) = vector(0) else {
                    return false;
                };
                self.driver.deformables.set_gravity(gravity);
                self.driver.scene.bodies().gravity = gravity;
                true
            }
            "g3d.reset" => {
                self.driver.scene.reset_bodies();
                self.driver.deformables.reset();
                true
            }
            "g3d.wake" => {
                self.driver.scene.bodies().wake();
                self.driver.deformables.wake();
                true
            }
            _ => {
                let Some(Value::String(id)) = args.first() else {
                    return false;
                };
                let Ok(id) = values.string(*id) else {
                    return false;
                };
                let Some((_, key)) = self.grid_sources.names.first(id) else {
                    return false;
                };
                if matches!(name, "g3d.play" | "g3d.stop" | "g3d.setSpeed" | "g3d.setTime") {
                    let command = model_command(values, name, args);
                    return command.is_some_and(|command| self.driver.command_model(key, command));
                }
                if name == "g3d.orient" {
                    let Some(turn) = args.get(1).and_then(|&v| rotation(values, v)) else { return false };
                    return self.driver.scene.bodies().orient(key, turn);
                }
                if name == "g3d.navigate" {
                    let Some(GameCommand::Navigate { target, speed, .. }) = GameCommand::read(name, args, values, |_| Some(0)) else { return false };
                    let driver = &mut self.driver;
                    driver.scene.update_navigation(&mut driver.navigation);
                    return driver.scene.bodies().navigate(key, &mut driver.navigation, target, speed);
                }
                if name == "g3d.sculpt" {
                    let arg = |i: usize| args.get(i).and_then(|&v| number(values, v));
                    let (Some(x), Some(z), Some(radius), Some(amount)) = (arg(1), arg(2), arg(3), arg(4)) else { return false };
                    return self.driver.scene.sculpt(key, [x, z], radius, amount);
                }
                if name == "g3d.motor" {
                    let Some(speed) = args.get(1).and_then(|&v| number(values, v)) else { return false };
                    return self.driver.scene.bodies().motor(key, speed);
                }
                if name == "g3d.jump" {
                    return self.driver.scene.bodies().jump(key, args.get(1).and_then(|&v| number(values, v)));
                }
                let components = |i: usize| components(values, *args.get(i)?);
                let v = if matches!(
                    name,
                    "g3d.force"
                        | "g3d.applyImpulse"
                        | "g3d.torque"
                        | "g3d.angularImpulse"
                        | "g3d.setSpin"
                ) {
                    let Some(v) = components(1) else { return false };
                    v
                } else if name == "g3d.walk" {
                    let arg = |i: usize| args.get(i).and_then(|v| number(values, *v));
                    let (Some(x), Some(z)) = (arg(1), arg(2)) else { return false };
                    [x, 0., z]
                } else if name == "g3d.drive" {
                    let arg = |i: usize| args.get(i).and_then(|v| number(values, *v));
                    let Some(throttle) = arg(1) else { return false };
                    [throttle, arg(2).unwrap_or(0.), arg(3).unwrap_or(0.)]
                } else {
                    let Some(v) = vector(1) else { return false };
                    v
                };
                self.driver.deformables.command(key, name, v)
                    || self.driver.scene.bodies().command(key, name, v, components(2))
            }
        }
    }

    pub fn world_query(
        &mut self,
        values: Values<'_>,
        name: &str,
        args: &[Value],
    ) -> Option<GameAnswer> {
        if matches!(name, "g3d.navPath" | "g3d.navNearest") {
            self.driver
                .scene
                .update_navigation(&mut self.driver.navigation);
        }
        self.driver.catch_up();
        let n = |i| args.get(i).and_then(|&v| number(values, v));
        let pos = |i| Some([n(i)?, n(i + 1)?, n(i + 2)?]);
        let text = |i: usize| match *args.get(i)? {
            Value::String(id) => values.string(id).ok(),
            _ => None,
        };
        match name {
            "g3d.jointPosition" => {
                let (_, key) = self.grid_sources.names.first(text(0)?)?;
                return self.driver.joint(key, text(1)?).map(rounded).map(GameAnswer::Point);
            }
            "g3d.navNearest" => {
                return self
                    .driver
                    .navigation
                    .nearest(pos(0)?)
                    .map(GameAnswer::Point);
            }
            "g3d.navPath" => {
                return self
                    .driver
                    .navigation
                    .path(pos(0)?, pos(3)?)
                    .map(|path| GameAnswer::Path(path.iter().copied().map(rounded).collect()));
            }
            _ => (),
        }
        let snapshot = self.driver.scene.snapshot();
        let named = |i| snapshot.authored(self.grid_sources.names.first(text(i)?)?.1);
        let float = |i: usize| {
            values
                .double(*args.get(i)?)
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        match name {
            "g3d.clips" | "g3d.joints" => {
                let r = named(0)
                    .and_then(|id| snapshot.model(id))
                    .and_then(|m| self.driver.resources.get(&m));
                Some(GameAnswer::Names(
                    r.map(|a| {
                        if name == "g3d.clips" {
                            &a.clips
                        } else {
                            &a.joints
                        }
                    })
                    .cloned()
                    .unwrap_or_default(),
                ))
            }
            "g3d.tickBudget" => {
                let b = &self.driver.budget;
                Some(GameAnswer::TickBudget {
                    budget_ms: b.budget_ms,
                    last_ms: b.last_ms,
                    max_ms: b.max_ms,
                    frozen: b.frozen,
                    diagnostic: b.diagnostic.clone(),
                })
            }
            "g3d.time" => Some(GameAnswer::Time(
                (self.driver.time * 10000.).round() / 10000.,
            )),
            "g3d.fixedTime" => Some(GameAnswer::Time(
                (snapshot.fixed_time() * 10000.).round() / 10000.,
            )),
            "g3d.contacts" => {
                let mut contacts = Vec::new();
                if let Some(id) = named(0) {
                    snapshot.contacts(id, |other, normal, point, impulse| {
                        let name = other
                            .map(|id| self.name_of(&snapshot, id))
                            .unwrap_or_default();
                        contacts.push((name.to_owned(), normal, point, impulse));
                    });
                }
                Some(GameAnswer::Contacts(contacts))
            }
            "g3d.grounded" => snapshot.grounded(named(0)?).map(GameAnswer::Flag),
            "g3d.overlap" => {
                let mut names = Vec::new();
                if let Some(centre) = args.first().and_then(|&v| components(values, v))
                    && let Some(radius) = args.get(1).and_then(|&v| values.double(v)).filter(|r| r.is_finite())
                {
                    let mask = args.get(2).and_then(|&v| self.layers.bits(values, v)).unwrap_or(u32::MAX);
                    let found = snapshot.overlap_sphere(centre, radius.clamp(0.001, 1000.) as f32, mask);
                    names.extend(found.map(|id| self.name_of(&snapshot, id)).filter(|name| !name.is_empty()));
                }
                Some(GameAnswer::Names(sorted(names.into_iter()).into_iter().take(64).map(str::to_owned).collect()))
            }
            "g3d.pointQuery" | "g3d.regionQuery" => {
                let a = pos(0)?;
                let b = [3, 4, 5].map(|i| n(i).unwrap_or(a[i - 3]));
                let low = std::array::from_fn(|i| a[i].min(b[i]));
                let high = std::array::from_fn(|i| a[i].max(b[i]));
                let soft = self.driver.deformables.within(low, high);
                let names = sorted(
                    snapshot
                        .overlap_box(low, high)
                        .chain(soft)
                        .filter_map(|id| self.grid_sources.names.by_key.get(&snapshot.key(id)?))
                        .map(|(_, name)| name.as_ref()),
                );
                if name == "g3d.pointQuery" {
                    return names.first().map(|&name| GameAnswer::Node(name.to_owned()));
                }
                Some(GameAnswer::Names(names.into_iter().take(64).map(str::to_owned).collect()))
            }
            "g3d.raycast" | "g3d.shapeCast" => {
                use loom_physics::math::V3;
                let shape = name == "g3d.shapeCast";
                let offset = usize::from(shape);
                let start = V3::from_array(pos(offset)?);
                let end = V3::from_array(pos(offset + 3)?);
                let mask = args
                    .get(offset + 6)
                    .and_then(|&v| self.layers.bits(values, v))
                    .unwrap_or(u32::MAX);
                let (id, fraction, normal) = if shape {
                    snapshot.shape_cast(float(0)?, start, end, mask)?
                } else {
                    let rigid = snapshot.raycast(start, end, mask);
                    let limit = rigid.map_or(1., |(_, fraction, _)| fraction);
                    self.driver
                        .deformables
                        .raycast(start, end, mask, limit)
                        .or(rigid)?
                };
                Some(GameAnswer::Ray {
                    id: self.name_of(&snapshot, id).to_owned(),
                    point: rounded((start + (end - start) * fraction).to_array()),
                    normal: rounded(normal.to_array()),
                    fraction: shape.then(|| (f64::from(fraction) * 1000.).round() / 1000.),
                })
            }
            "g3d.velocity" => Some(GameAnswer::Point(rounded(
                snapshot.body(named(0)?)?.velocity,
            ))),
            "g3d.vehicle" => {
                let (speed, wheels, contacts, steer) = snapshot.vehicle(named(0)?)?;
                let [speed, steer, _] = rounded([speed, steer, 0.]);
                Some(GameAnswer::Vehicle {
                    speed,
                    wheels,
                    contacts,
                    steer,
                })
            }
            "g3d.body" => snapshot.body(named(0)?).map(GameAnswer::Body),
            "g3d.position" => Some(GameAnswer::Point(rounded(xyz(snapshot
                .get(named(0)?)?
                .world[3])))),
            "g3d.height" | "g3d.normal" => {
                let key = match args.get(2) {
                    Some(Value::String(_)) => self.grid_sources.names.first(text(2)?)?.1,
                    _ => self.scope.iter().map(|e| e.key).find(|&key| snapshot.has_ground(key))?,
                };
                let (height, normal) = snapshot.ground(key, n(0)?, n(1)?)?;
                Some(if name == "g3d.height" {
                    GameAnswer::Height(height.into())
                } else {
                    GameAnswer::Point(normal.map(f64::from))
                })
            }
            "g3d.hit" => {
                let src = named(0)?;
                let group = self.grid_sources.tags.all(text(1)?)?;
                let hit = snapshot.hit_in(
                    src,
                    float(2).unwrap_or(0.),
                    group.values().filter_map(|&key| snapshot.authored(key)),
                )?;
                Some(GameAnswer::Node(self.name_of(&snapshot, hit).into()))
            }
            "g3d.pick" => {
                let (projection, size) = self.driver.view?;
                let (o, d) = projection.ray([float(0)? as f64, float(1)? as f64], size)?;
                let (id, position) = snapshot.pick(o, d, |_| true)?;
                let id = self.name_of(&snapshot, id).to_owned();
                Some(
                    if args.get(2).is_some_and(|&v| values.truth(v) == Ok(true)) {
                        GameAnswer::Pick {
                            id,
                            point: position.map(f64::from),
                        }
                    } else {
                        GameAnswer::Node(id)
                    },
                )
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{DocumentScene, NoPhysics, Rest, Trust};
    use loom_compiler::{Options, compile, libraries::Libraries};
    use loom_runtime::{
        binary::DecodeProfile,
        document::decode,
        model::SlotId,
        session::{Event, Input, Session},
    };

    #[test]
    fn a_moved_item_rebuilds_only_the_cells_around_it() {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = r#"state grid = "farm"
state start = [-8, -8]
state end = [-2, 8]
state radius = 0.3
state layout = [["x": 0, "z": 0, "w": 1, "d": 12, "rot": 90], ["x": 6, "z": 6, "r": 1.5]]
Scene3D(camera: .perspective(position: [0, 14, 14])) {
    NavGrid("farm", origin: [-10, -10], size: [20, 20], cell: 0.5, blocked: layout, open: [[0, 0, 1.6, 3]])
}.frame(height: 200)"#;
        let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let mut session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::User);
        let mut ask = |session: &Session<'_>| {
            scene
                .frame_session(session, 1, root, 0., [400., 200.], &mut NoPhysics, &mut Rest)
                .unwrap();
            scene.query(session, 1, "g3d.path", &session.state()[..4], 0.).unwrap();
            let grid = scene.grid_sources.grids.only();
            assert_eq!([grid.columns(), grid.blocked().len(), grid.open().len()], [40, 2, 1]);
            (grid.blocked()[0].degrees(), grid.last_updated_cells())
        };
        assert_eq!(ask(&session), (90., 1600));
        let mut furnish = |tree: f64| {
            let wall = [0., 0., 20., 1.].map(Input::Double);
            let tree = [tree, 6., 1.5].map(Input::Double);
            let layout = Input::List(&[Input::List(&wall), Input::List(&tree)]);
            session.step(&[Event::Set(SlotId(4), layout)]).unwrap();
            ask(&session).1
        };
        furnish(6.);
        let moved = furnish(5.5);
        assert!(moved > 0 && moved < 1600 / 2, "{moved}");
    }

    #[test]
    fn a_node_answers_to_its_id_and_tag_in_either_spelling_of_an_accent() {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = "state hero = \"he\u{301}ros\"
state trap = \"pie\u{300}ge\"
state same = \"h\u{e9}ros\"
state sameTrap = \"pi\u{e8}ge\"
state plain = \"heros\"
state other = \"pi\u{e9}ge\"
Scene3D(camera: .perspective(position: [0, 14, 14])) {
    Mesh(.box).size([1, 1, 1]).position([2, 0.5, 0]).id(\"h\u{e9}ros\")
    Mesh(.box).size([1, 1, 1]).position([2.5, 0.5, 0]).id(\"mur\").tag(\"pi\u{e8}ge\")
    Mesh(.box).size([1, 1, 1]).position([9, 0.5, 0]).id(\"he\u{301}ros\")
}.frame(height: 200)";
        let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::User);
        scene
            .frame_session(&session, 1, root, 0., [400., 200.], &mut NoPhysics, &mut Rest)
            .unwrap();
        let state = session.state();
        let mut ask = |name: &str, args: &[usize]| {
            let args: Vec<_> = args.iter().map(|&slot| state[slot]).collect();
            scene.query(&session, 1, name, &args, 0.)
        };
        let here = Some(super::GameAnswer::Point([2., 0.5, 0.]));
        assert_eq!(ask("g3d.position", &[2]), here);
        assert_eq!(ask("g3d.position", &[0]), here);
        assert_eq!(ask("g3d.position", &[4]), None);
        let wall = Some(super::GameAnswer::Node("mur".into()));
        assert_eq!(ask("g3d.hit", &[2, 3]), wall);
        assert_eq!(ask("g3d.hit", &[2, 1]), wall);
        assert_eq!(ask("g3d.hit", &[0, 1]), wall);
        assert_eq!(ask("g3d.hit", &[0, 3]), wall);
        assert_eq!(ask("g3d.hit", &[2, 5]), None);
        assert_eq!(ask("g3d.hit", &[4, 3]), None);
    }

    #[test]
    fn names_of_a_query_are_sorted_and_merged_as_strings() {
        for (names, expected) in [
            (&["cafz", "cafe\u{301}"][..], &["cafz", "cafe\u{301}"][..]),
            (&["cafe\u{301}", "cafz"], &["cafz", "cafe\u{301}"]),
            (&["cafz", "caf\u{e9}"], &["cafz", "caf\u{e9}"]),
            (&["\u{1112}\u{1161}\u{11ab}", "\u{3042}"], &["\u{3042}", "\u{1112}\u{1161}\u{11ab}"]),
            (&["\u{d55c}", "\u{3042}"], &["\u{3042}", "\u{d55c}"]),
            (&["caf\u{e9}", "cafe\u{301}", "cafe"], &["cafe", "caf\u{e9}"]),
            (&["cafe\u{301}", "caf\u{e9}", "cafe"], &["cafe", "cafe\u{301}"]),
            (&["A\u{30a}ngstrom", "Zebra", "\u{c5}land"], &["Zebra", "\u{c5}land", "A\u{30a}ngstrom"]),
            (&["o\u{308}l", "oz", "p"], &["oz", "p", "o\u{308}l"]),
            (&["wall", "Wall", "door", "door2", "\u{e9}cole"], &["Wall", "door", "door2", "wall", "\u{e9}cole"]),
            (&["a\u{323}\u{302}", "a\u{302}\u{323}", "b"], &["b", "a\u{323}\u{302}"]),
            (&["\u{2126}", "\u{3a9}", "\u{3a8}", "\u{3b1}"], &["\u{3a8}", "\u{2126}", "\u{3b1}"]),
            (&["\u{fb01}", "fi", "fj"], &["fi", "fj", "\u{fb01}"]),
            (&["\u{1f600}", "\u{ffe5}", "z"], &["z", "\u{ffe5}", "\u{1f600}"]),
            (&["b", "a", "b"], &["a", "b"]),
        ] {
            assert_eq!(super::sorted(names.iter().copied()), expected, "{names:?}");
        }
    }
}
