use super::{Affine, Ink, Stage, Theme, effects::Fields};
use crate::{
    hashing::Map,
    layout::page::label,
    model::{Frame, Value},
    session::Session,
    values::Result,
};
use loom_motion::transforms::Matrix;
use std::{f64::consts::{PI, TAU}, sync::Arc};

const MAX_COLORS: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tilt {
    pitch: f64,
    yaw: f64,
    perspective: f64,
    depth: f64,
    scale: f64,
    parallax: [f64; 2],
    spring: f64,
    origin: Option<[f64; 2]>,
    fit: bool,
    thickness: f64,
    shift: bool,
    shift_opacity: Option<f64>,
    rotate: f64,
    raw: bool,
    pub argument: Option<usize>,
    interval: f64,
    vertical_color: bool,
    colors: Arc<[Ink]>,
    pub reference: Option<u32>,
    roll: f64,
    suspended: bool,
    frozen: bool,
}

pub(crate) struct Look {
    pub matrix: Option<Matrix>,
    pub argument: Option<(usize, [f32; 4])>,
    pub is_visible: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    at: [f64; 3],
    velocity: [f64; 3],
}

#[derive(Default)]
struct State {
    reference: Option<u32>,
    pose: Pose,
    target: [f64; 3],
    seen: Option<f64>,
    waited: f64,
    argument: Option<[f32; 4]>,
    roll: f64,
}

#[derive(Default)]
pub(crate) struct Tilts {
    states: Map<u32, State>,
    aims: Map<u32, [f64; 3]>,
    point: Option<[f64; 2]>,
    rolls: Map<u32, f64>,
    frozen: bool,
    suspended: bool,
    changed: bool,
    running: bool,
}

fn within(session: &Session<'_>, mut index: usize, name: &str) -> Result<bool> {
    let values = session.values();
    loop {
        let Some(instance) = session.instances().get(index) else { return Ok(false) };
        let props = instance.properties.slice(session.properties()).unwrap_or_default();
        if let Some(id) = props.iter().rev().find(|p| p.key == 48 && p.action.is_none())
            && values.text(id.value)? == name
        {
            return Ok(true);
        }
        let Some(parent) = instance.parent.filter(|&i| (i as usize) < index) else { return Ok(false) };
        index = parent as usize;
    }
}

fn palette(fields: &Fields<'_>, colors: &[Value], theme: &mut Theme) -> Result<Arc<[Ink]>> {
    if !(1..=MAX_COLORS).contains(&colors.len()) {
        return Ok(Arc::default());
    }
    let mut inks = Vec::with_capacity(colors.len());
    for &color in colors {
        let Value::String(name) = color else { return Ok(Arc::default()) };
        let name = fields.values.string(name)?;
        if theme.resolve_color(name).is_none() {
            return Ok(Arc::default());
        }
        inks.push(theme.ink(name, true));
    }
    Ok(inks.into())
}

fn straight(matrix: Matrix, size: [f64; 2], anchor: [f64; 2]) -> Matrix {
    let m = matrix.0;
    if m[3] != 0. || m[7] != 0. || m[15] != 1. {
        return matrix;
    }
    let mut out = Matrix::IDENTITY;
    if size[0] > 0. && size[1] > 0. {
        let [across, down] = [size[0] / 2. - anchor[0], size[1] / 2. - anchor[1]];
        out.0[0] = m[0];
        out.0[5] = m[5];
        out.0[12] = m[12] + m[4] * down;
        out.0[13] = m[13] + m[1] * across;
    } else {
        (out.0[12], out.0[13]) = (m[12], m[13]);
    }
    out
}

impl Tilt {
    pub fn read(session: &Session<'_>, index: usize, record: Value, theme: &mut Theme) -> Result<Option<Self>> {
        if !matches!(record, Value::Record(_)) {
            return Ok(None);
        }
        let fields = Fields { values: session.values(), record };
        let mut reference = None;
        if let Some(Value::String(name)) = fields.find("reference")? {
            let name = fields.values.string(name)?;
            if !within(session, index, name)? {
                return Ok(None);
            }
            reference = label(name);
        }
        Self::parse(&fields, reference, theme).map(Some)
    }

    fn parse(fields: &Fields<'_>, reference: Option<u32>, theme: &mut Theme) -> Result<Self> {
        let double = |name| -> Result<Option<f64>> {
            Ok(fields.find(name)?.and_then(|v| fields.values.double(v)).filter(|v| v.is_finite()))
        };
        let number = |name, rest, low: f64, high: f64| -> Result<f64> {
            Ok(double(name)?.map_or(rest, |v| v.clamp(low, high)))
        };
        let holds = |name| -> Result<bool> { Ok(fields.input(name)?.truthy()) };
        let argument = number("shaderArgument", -1., -1., 8.)?;
        let rate = number("shaderFps", 0., 0., 480.)?;
        let colors = match fields.list("colors")? {
            Some(colors) => palette(fields, colors, theme)?,
            None => Arc::default(),
        };
        Ok(Self {
            pitch: number("pitch", 0., -180., 180.)? * PI / 180.,
            yaw: number("yaw", 0., -180., 180.)? * PI / 180.,
            perspective: number("perspective", 0., 0., 65536.)?,
            depth: number("translateZ", 0., -4096., 4096.)?,
            scale: number("scale", 1., 0.01, 16.)?,
            parallax: [number("parallaxX", 0., -4096., 4096.)?, number("parallaxY", 0., -4096., 4096.)?],
            spring: number("returnSpring", 0.3, 0., 4.)?,
            origin: fields.point("origin")?.map(|at| at.map(|v| v.clamp(-4., 4.))),
            fit: holds("fit")?,
            thickness: number("thickness", 0., -4096., 4096.)?,
            shift: holds("shift")?,
            shift_opacity: double("shiftOpacity")?.map(|v| v.max(0.)),
            rotate: number("rotate", 0., -720., 720.)? * PI / 180.,
            raw: holds("raw")?,
            argument: ((0. ..8.).contains(&argument) && argument.fract() == 0.).then_some(argument as usize),
            interval: if rate > 0. { 1. / rate } else { 0. },
            vertical_color: number("colorAxis", 0., 0., 1.)? >= 0.5,
            colors,
            reference,
            roll: number("roll", 0., -PI, PI)?,
            suspended: holds("suspended")?,
            frozen: holds("frozen")?,
        })
    }

    fn at(&self, pose: [f64; 3]) -> [f64; 2] {
        let [x, y, z] = pose;
        if self.raw { [x, y] } else { [x * z, y * z] }
    }

    fn argument(&self, pose: [f64; 3], roll: f64) -> [f32; 4] {
        let [x, y] = self.at(pose);
        [x as f32, y as f32, pose[2] as f32, roll as f32]
    }

    fn color(&self, pose: [f64; 3]) -> Option<Ink> {
        let last = self.colors.len().checked_sub(1)?;
        let place = self.argument(pose, self.roll)[usize::from(self.vertical_color)];
        let index = ((place + 1.) * (last as f32 / 2.)).round();
        let index = if index.is_finite() { index.clamp(0., last as f32) as usize } else { self.colors.len() / 2 };
        self.colors.get(index).copied()
    }

    fn matrix(&self, pose: [f64; 3], size: [f64; 2], scale: f64, roll: f64) -> (Matrix, bool) {
        let [x, y, z] = pose;
        let rolled = if self.yaw != 0. { roll } else { 0. };
        let turns = |matrix: Matrix| {
            let matrix = if self.pitch != 0. { matrix.rotated(-self.pitch * y * z, [1., 0., 0.]) } else { matrix };
            if self.yaw != 0. { matrix.rotated(self.yaw * x * z + rolled, [0., 1., 0.]) } else { matrix }
        };
        let mut matrix = Matrix::IDENTITY;
        if self.perspective > 0. {
            let strength = z.max(if rolled != 0. { 1. } else { 0. });
            let toward = -strength / self.perspective.max(1.);
            matrix.0[11] = toward;
            if let Some([left, top]) = self.origin {
                matrix.0[8] = (left - 0.5) * size[0] * toward;
                matrix.0[9] = (top - 0.5) * size[1] * toward;
            }
        }
        let [px, py] = self.at(pose);
        let zoom = 1. + (self.scale - 1.) * z;
        matrix = turns(matrix).translated(px * self.parallax[0], py * self.parallax[1], z * self.depth).scaled(zoom, zoom, 1.);
        if self.rotate != 0. {
            matrix = matrix.rotated(self.rotate * px, [0., 0., 1.]);
        }
        if !self.fit && self.thickness == 0. {
            return (matrix, self.shift_opacity.is_none());
        }
        let turned = turns(Matrix::IDENTITY).0;
        let edge = [-self.thickness * turned[8], -self.thickness * turned[9]];
        let half = size.map(|side| side / 2.);
        let mut fitted = 1.;
        if self.fit && half[0] > 0. {
            let m = matrix.0;
            let corners = [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]].map(|[a, b]| [a * half[0], b * half[1]]);
            let reach = corners.into_iter().fold(0_f64, |reach, [cx, cy]| {
                let w = cx * m[3] + cy * m[7] + m[15];
                let shown = (cx * m[0] + cy * m[4] + m[12]) / if w.abs() < 0.0001 { 0.0001 } else { w };
                reach.max(shown.abs()).max((shown + edge[0]).abs())
            });
            if reach > half[0] {
                fitted = half[0] / reach;
            }
        }
        if fitted != 1. {
            matrix = matrix.concat(Matrix::IDENTITY.scaled(fitted, fitted, 1.));
        }
        if self.shift {
            matrix = matrix.concat(Matrix::IDENTITY.translated(edge[0] * fitted, edge[1] * fitted, 0.));
        }
        (matrix, self.shift_opacity.is_none_or(|least| edge[0].hypot(edge[1]) * scale > least))
    }

    pub(super) fn tracks_pointer(&self) -> bool {
        !self.suspended && !self.frozen
    }
}

impl State {
    fn moves(&self) -> bool {
        self.pose != Pose { at: self.target, velocity: [0.; 3] }
    }

    fn step(&mut self, spring: f64, seconds: f64) {
        self.waited += seconds;
        let Pose { at, velocity } = &mut self.pose;
        let returns = self.target[2] == 0.;
        if returns && spring > 0. {
            let omega = TAU / spring.max(0.01);
            let decay = (-omega * seconds).exp();
            for (at, velocity) in at.iter_mut().zip(velocity.iter_mut()) {
                let slope = *velocity + omega * *at;
                *at = (*at + slope * seconds) * decay;
                *velocity = (*velocity - omega * slope * seconds) * decay;
            }
            if at.iter().chain(velocity.iter()).all(|v| v.abs() < 0.0005) {
                self.pose = Pose::default();
            }
            return;
        }
        let kept = [if returns { 0.9_f64 } else { 0.8 }, if returns { 0.9 } else { 0.8 }, 0.9];
        for i in 0..3 {
            let left = self.target[i] - at[i];
            let near = if i == 2 { 0.005 } else { 0.0005 };
            at[i] = if left.abs() < near { self.target[i] } else { at[i] + left * (1. - kept[i].powf(seconds * 60.)) };
        }
        *velocity = [0.; 3];
    }

    fn is_due(&mut self, interval: f64, moves: bool) -> bool {
        if interval <= 0. || !moves {
            self.waited = 0.;
            return true;
        }
        if self.waited + 0.001 < interval {
            return false;
        }
        self.waited = (self.waited - interval).min(interval);
        true
    }
}

impl Tilts {
    pub(crate) fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    pub fn forget(&mut self, e: u32) {
        if !self.states.is_empty() {
            self.states.remove(&e);
        }
    }

    pub(crate) fn target_of(&self, e: u32) -> Option<[f64; 3]> {
        self.states.get(&e).map(|state| state.target)
    }

    pub(crate) fn point(&self) -> Option<[f64; 2]> {
        self.point
    }

    pub(crate) fn heard(&self, point: Option<[f64; 2]>) -> Option<[f64; 2]> {
        point.filter(|_| !self.suspended)
    }

    pub fn point_at(&mut self, point: Option<[f64; 2]>) -> bool {
        let point = self.heard(point);
        let changed = self.point != point;
        self.point = point;
        changed && !self.frozen && !self.states.is_empty()
    }

    #[cfg(test)]
    pub fn apply_roll(&self, tilt: &mut Arc<Tilt>) {
        let roll = self.roll(tilt);
        if tilt.roll != roll { Arc::make_mut(tilt).roll = roll; }
    }

    fn roll(&self, tilt: &Tilt) -> f64 {
        self.turned(tilt.reference, tilt.roll)
    }

    fn turned(&self, reference: Option<u32>, roll: f64) -> f64 {
        let offset = reference.and_then(|key| self.rolls.get(&key)).copied().unwrap_or_default();
        (roll + offset).clamp(-PI, PI)
    }

    pub fn pose(&self, e: u32, tilt: &Tilt) -> Option<[f64; 6]> {
        let [x, y, hover] = self.states.get(&e)?.pose.at;
        let roll = self.roll(tilt);
        let yaw = if tilt.yaw == 0. { 0. } else { tilt.yaw * x * hover + roll };
        Some([x * hover, y * hover, hover, roll, -tilt.pitch * y * hover, yaw])
    }

    pub fn flags(&self) -> (bool, bool) { (self.frozen, self.suspended) }

    pub fn control(&mut self, action: crate::page::PointerTransform<'_>) -> (bool, bool) {
        use crate::page::PointerTransform;
        match action {
            PointerTransform::Frame => (std::mem::take(&mut self.changed), self.running),
            PointerTransform::Roll(name, roll) => {
                let Some(key) = label(name) else { return (false, false) };
                let roll = if roll.is_finite() { roll.clamp(-PI, PI) } else { 0. };
                let old = if roll == 0. { self.rolls.remove(&key) } else { self.rolls.insert(key, roll) };
                let changed = old.unwrap_or_default() != roll && self.states.values().any(|s| s.reference == Some(key));
                (changed, changed)
            }
            PointerTransform::Freeze(value) => {
                self.frozen = value;
                if value {
                    self.running = false;
                    for state in self.states.values_mut() { state.seen = None; }
                }
                (false, !value && (self.point.is_some() || self.states.values().any(State::moves)))
            }
            PointerTransform::Suspend(value) => {
                self.suspended = value;
                (false, value && self.point_at(None))
            }
            PointerTransform::Reset => {
                let moved = self.states.values().any(|s| s.pose != Pose::default());
                self.point = None;
                self.running = false;
                for state in self.states.values_mut() {
                    *state = State { reference: state.reference, roll: state.roll, ..State::default() };
                }
                (moved, moved)
            }
        }
    }

    pub fn begin(&mut self) {
        self.running = false;
        self.aims.clear();
    }

    pub fn aims(&self) -> bool {
        self.point.is_some() && !self.states.is_empty()
    }

    pub fn aim(&mut self, name: u32, frame: Frame, place: Affine) {
        self.aims.insert(name, self.target(frame, place));
    }

    fn target(&self, frame: Frame, place: Affine) -> [f64; 3] {
        let Some(([x, y], back)) = self.point.zip(place.inverse()) else { return [0.; 3] };
        let at = [back.a * x + back.c * y + back.tx - frame.x, back.b * x + back.d * y + back.ty - frame.y];
        let holds = |at: f64, side: f64| side > 0. && (0. ..side).contains(&at);
        if holds(at[0], frame.width) && holds(at[1], frame.height) {
            [(at[0] - frame.width / 2.) * 2. / frame.width, (at[1] - frame.height / 2.) * 2. / frame.height, 1.]
        } else {
            [0.; 3]
        }
    }

    pub fn follow(&mut self, e: u32, tilt: &Tilt, stage: Option<Stage>, frame: Frame, place: Affine) -> bool {
        let target = match tilt.reference {
            _ if tilt.suspended => [0.; 3],
            Some(name) => self.aims.get(&name).copied().unwrap_or_default(),
            None => self.target(frame, place),
        };
        let roll = self.roll(tilt);
        let known = self.states.get(&e).map(|state| (state.reference, state.pose.at, self.turned(state.reference, state.roll)));
        let turns = known.is_some_and(|(.., before)| before != roll);
        if known.is_none_or(|(reference, ..)| reference != tilt.reference) {
            let peers = self.states.values();
            let pose = peers.filter(|peer| peer.reference.is_some() && peer.reference == tilt.reference).map(|peer| peer.pose).next();
            let pose = pose.unwrap_or_default();
            self.changed |= known.map_or([0.; 3], |(_, at, _)| at) != pose.at;
            self.states.insert(e, State { reference: tilt.reference, pose, ..State::default() });
        }
        self.changed |= known.map_or(0., |(.., before)| before) != roll;
        let Some(state) = self.states.get_mut(&e) else { return false };
        state.target = target;
        state.roll = tilt.roll;
        let Some(stage) = stage.filter(|stage| !stage.reduces_motion) else {
            self.changed |= state.pose.at != [0.; 3];
            *state = State { reference: tilt.reference, roll: tilt.roll, ..State::default() };
            return false;
        };
        let frozen = self.frozen || tilt.frozen;
        let previous = state.pose.at;
        if frozen || !state.moves() {
            state.seen = None;
        } else {
            if let Some(seen) = state.seen.filter(|&seen| stage.time > seen) {
                state.step(tilt.spring, (stage.time - seen).min(0.1));
            }
            state.seen = Some(stage.time);
        }
        let moves = !frozen && state.moves();
        self.changed |= previous != state.pose.at;
        self.running |= moves;
        if tilt.argument.is_some() && (state.is_due(tilt.interval, moves) || state.argument.is_none()) {
            state.argument = Some(tilt.argument(state.pose.at, roll));
        }
        moves || turns && tilt.argument.is_some()
    }

    pub fn color(&self, e: u32, tilt: &Tilt) -> Option<Ink> {
        tilt.color(self.states.get(&e).map_or([0.; 3], |state| state.pose.at))
    }

    pub fn look(&self, e: u32, tilt: &Tilt, size: [f64; 2], scale: f64, anchor: [f64; 2]) -> Look {
        let state = self.states.get(&e);
        let pose = state.map_or([0.; 3], |state| state.pose.at);
        let roll = self.roll(tilt);
        let (matrix, is_visible) = tilt.matrix(pose, size, scale, roll);
        let matrix = if tilt.rotate == 0. { straight(matrix, size, [anchor[0] * size[0], anchor[1] * size[1]]) } else { matrix };
        let argument = state.and_then(|state| state.argument).unwrap_or_else(|| tilt.argument(pose, roll));
        Look {
            matrix: (matrix != Matrix::IDENTITY).then_some(matrix),
            argument: tilt.argument.map(|slot| (slot, argument)),
            is_visible,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{binary::Constants, session::Input, values::{Arena, Values}};

    fn still() -> Tilt {
        let (constants, arena) = (Constants::default(), Arena::default());
        let fields = Fields { values: Values { constants: &constants, arena: &arena }, record: Value::Null };
        Tilt::parse(&fields, None, &mut Theme::standard(false)).unwrap()
    }

    const CARD: Frame = Frame { x: 0., y: 0., width: 100., height: 100. };

    #[test]
    fn a_card_leans_to_the_pointer_and_returns_when_it_leaves() {
        let tilt = Tilt { yaw: 1., perspective: 500., spring: 0.3, ..still() };
        let place = Affine::moved(10., 0.);
        let mut tilts = Tilts::default();
        assert!(!tilts.follow(1, &tilt, Some(Stage::at(0.)), CARD, place));
        assert!(tilts.look(1, &tilt, [100.; 2], 2., [0.5; 2]).matrix.is_none());
        assert!(tilts.point_at(Some([85., 50.])) && !tilts.point_at(Some([85., 50.])));
        for frame in 1..200 {
            let moves = tilts.follow(1, &tilt, Some(Stage::at(f64::from(frame) / 60.)), CARD, place);
            assert!(moves || frame > 20);
        }
        assert_eq!(tilts.states.get(&1).unwrap().pose.at, [0.5, 0., 1.]);
        let matrix = tilts.look(1, &tilt, [100.; 2], 2., [0.5; 2]).matrix.unwrap();
        assert!((matrix.0[0] - 0.5_f64.cos()).abs() < 1e-9);
        assert!(tilts.point_at(None));
        for frame in 200..300 {
            tilts.follow(1, &tilt, Some(Stage::at(f64::from(frame) / 60.)), CARD, place);
        }
        assert!(tilts.look(1, &tilt, [100.; 2], 2., [0.5; 2]).matrix.is_none());
    }

    #[test]
    fn a_host_observes_the_rendered_pose_and_continues_from_a_freeze() {
        use crate::page::PointerTransform::*;
        let mut tilt = Arc::new(Tilt { pitch: 0.6, yaw: 0.4, reference: label("card"), roll: 0.1, ..still() });
        let mut tilts = Tilts::default();
        let frame = |tilts: &mut Tilts, n: i32| {
            tilts.begin();
            tilts.aim(label("card").unwrap(), CARD, Affine::moved(0., 0.));
            tilts.follow(1, &tilt, Some(Stage::at(f64::from(n) / 60.)), CARD, Affine::moved(0., 0.))
        };
        assert!(!frame(&mut tilts, 0));
        assert!(tilts.point_at(Some([75., 25.])));
        for n in 1..200 { frame(&mut tilts, n); }
        assert_eq!(tilts.control(Frame), (true, false));
        assert_eq!(tilts.control(Frame), (false, false));
        let held = tilts.pose(1, &tilt).unwrap();
        assert_eq!(&held[..5], &[0.5, -0.5, 1., 0.1, 0.3]);
        tilts.control(Freeze(true));
        assert!(!tilts.point_at(Some([25., 75.])));
        assert!(!frame(&mut tilts, 200));
        assert_eq!(tilts.pose(1, &tilt), Some(held));
        assert_eq!(tilts.control(Freeze(false)), (false, true));
        for n in 201..400 { frame(&mut tilts, n); }
        assert_eq!(&tilts.pose(1, &tilt).unwrap()[..3], &[-0.5, 0.5, 1.]);
        assert_eq!(tilts.control(Suspend(true)), (false, true));
        for n in 401..600 { frame(&mut tilts, n); }
        assert_eq!(&tilts.pose(1, &tilt).unwrap()[..3], &[0.; 3]);
        assert!(!tilts.point_at(Some([75., 25.])));
        tilts.control(Suspend(false));
        assert!(!frame(&mut tilts, 600));
        assert_eq!(tilts.control(Roll("card", 0.2)), (true, true));
        assert_eq!(tilts.control(Roll("card", 0.2)), (false, false));
        let yaw = tilts.pose(1, &tilt).unwrap()[5];
        tilts.apply_roll(&mut tilt);
        assert_eq!(tilt.roll, yaw);
        assert!((yaw - 0.3).abs() < 1e-12);
    }

    fn settled(tilt: &Tilt, point: [f64; 2]) -> Tilts {
        let mut tilts = Tilts::default();
        tilts.follow(1, tilt, Some(Stage::at(0.)), CARD, Affine::moved(0., 0.));
        tilts.point_at(Some(point));
        for frame in 1..200 {
            tilts.follow(1, tilt, Some(Stage::at(f64::from(frame) / 60.)), CARD, Affine::moved(0., 0.));
        }
        tilts
    }

    #[test]
    fn a_card_turned_without_perspective_only_scales_and_keeps_its_centre_where_the_turn_puts_it() {
        let tilt = Tilt { pitch: 0.4, yaw: 0.5, parallax: [3., 2.], ..still() };
        let tilts = settled(&tilt, [75., 75.]);
        let pose = tilts.states.get(&1).unwrap().pose.at;
        let raw = tilt.matrix(pose, [100.; 2], 2., tilt.roll).0.0;
        assert!(raw[1] != 0. || raw[4] != 0.);
        for anchor in [[0.5; 2], [0., 0.], [1., 0.25]] {
            let m = tilts.look(1, &tilt, [100.; 2], 2., anchor).matrix.unwrap().0;
            assert_eq!((m[1], m[4], m[3], m[7], m[15]), (0., 0., 0., 0., 1.));
            assert_eq!((m[0], m[5]), (raw[0], raw[5]));
            let [rx, ry] = [50. - anchor[0] * 100., 50. - anchor[1] * 100.];
            let want = [raw[0] * rx + raw[4] * ry + raw[12], raw[1] * rx + raw[5] * ry + raw[13]];
            assert!((m[0] * rx + m[12] - want[0]).abs() < 1e-9);
            assert!((m[5] * ry + m[13] - want[1]).abs() < 1e-9);
        }
    }

    #[test]
    fn a_turned_card_with_a_rotation_or_a_perspective_keeps_its_whole_matrix() {
        for tilt in [
            Tilt { pitch: 0.4, yaw: 0.5, rotate: 0.3, ..still() },
            Tilt { pitch: 0.4, yaw: 0.5, perspective: 300., ..still() },
        ] {
            let tilts = settled(&tilt, [75., 75.]);
            let pose = tilts.states.get(&1).unwrap().pose.at;
            let raw = tilt.matrix(pose, [100.; 2], 2., tilt.roll).0;
            assert_eq!(tilts.look(1, &tilt, [100.; 2], 2., [0.; 2]).matrix, Some(raw));
        }
    }

    #[test]
    fn a_roll_from_the_page_turns_a_card_without_a_pointer() {
        let tilt = Tilt { yaw: 0.1, roll: 0.2, argument: Some(1), ..still() };
        let mut tilts = Tilts::default();
        assert!(!tilts.follow(1, &tilt, Some(Stage::at(0.)), CARD, Affine::moved(0., 0.)));
        let look = tilts.look(1, &tilt, [100.; 2], 2., [0.5; 2]);
        assert!((look.matrix.unwrap().0[0] - 0.2_f64.cos()).abs() < 1e-9);
        assert_eq!(look.argument, Some((1, [0., 0., 0., 0.2])));
    }

    #[test]
    fn a_centered_pointer_rounds_half_steps_up_and_rejects_incomplete_palettes() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let names = ["#ff0000", "#00ff00", "#0000ff", "#ffffff"];
        let colors = names.map(|s| Input::Text(s).value(&constants, &mut arena).unwrap());
        let fields = Fields { values: Values { constants: &constants, arena: &arena }, record: Value::Null };
        let mut theme = Theme::standard(false);
        assert_eq!(palette(&fields, &vec![colors[0]; MAX_COLORS], &mut theme).unwrap().len(), MAX_COLORS);
        for refused in [vec![], vec![colors[0]; MAX_COLORS + 1], vec![Value::Null, colors[0]]] {
            assert!(palette(&fields, &refused, &mut theme).unwrap().is_empty());
        }
        for (count, expected) in [(1, [1., 0., 0., 1.]), (2, [0., 1., 0., 1.]), (3, [0., 1., 0., 1.]), (4, [0., 0., 1., 1.])] {
            let tilt = Tilt { colors: palette(&fields, &colors[..count], &mut theme).unwrap(), ..still() };
            assert_eq!(theme.rgba(tilt.color([0.; 3]).unwrap()), expected);
        }
    }

    const WIDE: Frame = Frame { width: 200., ..CARD };
    const TILE: Frame = Frame { x: 10., y: 10., width: 100., height: 64. };

    fn tick(t: &mut Tilts, spec: &Tilt, frame: Frame, time: f64) -> bool {
        t.begin();
        let place = Affine::moved(0., 0.);
        if let Some(name) = spec.reference { t.aim(name, frame, place); }
        t.follow(1, spec, Some(Stage::at(time)), frame, place)
    }

    fn rest(t: &mut Tilts, spec: &Tilt, frame: Frame, start: f64) {
        for i in 0..300 {
            if !tick(t, spec, frame, start + f64::from(i) / 60.) {
                assert!(!tick(t, spec, frame, start + f64::from(i + 1) / 60.));
                return;
            }
        }
        panic!("still moving");
    }

    fn look(t: &Tilts, spec: &Tilt) -> Look {
        t.look(1, spec, [100.; 2], 1., [0.5; 2])
    }

    fn light(t: &Tilts, spec: &Tilt) -> [f32; 4] {
        let (slot, value) = look(t, spec).argument.unwrap();
        assert_eq!(Some(slot), spec.argument);
        value
    }

    #[test]
    fn parallax_starts_and_stops() {
        let mut t = Tilts::default();
        let mut spec = Tilt { reference: label("card"), raw: true, parallax: [40., 20.], ..still() };
        assert!(!tick(&mut t, &spec, WIDE, 0.));
        assert!(look(&t, &spec).matrix.is_none());
        t.point_at(Some([150., 25.]));
        for (i, x) in [0., 4., 7.2].into_iter().enumerate() {
            assert!(tick(&mut t, &spec, WIDE, 5. + i as f64 / 60.));
            assert!((look(&t, &spec).matrix.unwrap_or(Matrix::IDENTITY).0[12] - x).abs() < 1e-9);
        }
        rest(&mut t, &spec, WIDE, 5.05);
        assert_eq!(&look(&t, &spec).matrix.unwrap().0[12..14], &[20., -10.]);
        assert!(!tick(&mut t, &spec, WIDE, 10.));
        spec.raw = false;
        spec.spring = 0.3;
        t.point_at(Some([200. - 1e-9, 50.]));
        rest(&mut t, &spec, WIDE, 15.);
        assert!((look(&t, &spec).matrix.unwrap().0[12] - 40.).abs() < 1e-6);
        t.point_at(Some([250., 50.]));
        assert!(tick(&mut t, &spec, WIDE, 20.));
        assert!(tick(&mut t, &spec, WIDE, 20.05));
        let phase = TAU * 0.05 / 0.3;
        let expected = 40. * ((1. + phase) * (-phase).exp()).powi(2);
        assert!((look(&t, &spec).matrix.unwrap().0[12] - expected).abs() < 1e-6);
        rest(&mut t, &spec, WIDE, 20.1);
        assert!(look(&t, &spec).matrix.is_none());
        assert!(!tick(&mut t, &spec, WIDE, 25.));
    }

    #[test]
    fn the_driver_stops_after_52_ticks() {
        use crate::page::PointerTransform::Frame;
        let mut t = Tilts::default();
        let spec = Tilt { reference: label("tile"), parallax: [4., -8.], spring: 0., ..still() };
        assert!(!tick(&mut t, &spec, TILE, 0.));
        assert!(look(&t, &spec).matrix.is_none());
        assert!(t.point_at(Some([85., 58.])));
        assert!(tick(&mut t, &spec, TILE, 1.));
        assert_eq!(t.target_of(1), Some([0.5, 0.5, 1.]));
        for i in 1..=52 {
            assert_eq!(tick(&mut t, &spec, TILE, 1. + f64::from(i) / 60.), i < 52);
            assert_eq!(t.control(Frame), (true, i < 52));
        }
        assert_eq!(t.states[&1].pose.at, [0.5, 0.5, 1.]);
        assert_eq!(&look(&t, &spec).matrix.unwrap().0[12..14], &[2., -4.]);
        t.point_at(Some([9., 42.]));
        assert!(tick(&mut t, &spec, TILE, 2.));
        assert_eq!(t.target_of(1), Some([0.; 3]));
        rest(&mut t, &spec, TILE, 2. + 1. / 60.);
        assert!(look(&t, &spec).matrix.is_none());
    }

    #[test]
    fn tick_duration_is_capped() {
        let spec = Tilt { reference: label("tile"), spring: 0., ..still() };
        for (dt, x, hover) in [(1. / 60., 0.1, 0.1), (1. / 30., 0.18, 0.19), (5., 0.368928, 0.468559)] {
            let mut t = Tilts::default();
            t.point_at(Some([85., 58.]));
            tick(&mut t, &spec, TILE, 0.);
            tick(&mut t, &spec, TILE, dt);
            let at = t.states[&1].pose.at;
            assert!((at[0] - x).abs() < 1e-9 && (at[2] - hover).abs() < 1e-9);
        }
    }

    #[test]
    fn a_light_returns_frame_by_frame() {
        for spring in [0., 0.3] {
            let mut t = Tilts::default();
            let spec = Tilt { reference: label("card"), argument: Some(1), roll: 0.25, spring, ..still() };
            assert!(!tick(&mut t, &spec, WIDE, 0.));
            assert_eq!(light(&t, &spec), [0., 0., 0., 0.25]);
            t.point_at(Some([150., 25.]));
            rest(&mut t, &spec, WIDE, 1.);
            assert_eq!(light(&t, &spec), [0.5, -0.5, 1., 0.25]);
            t.point_at(Some([250., 50.]));
            assert!(tick(&mut t, &spec, WIDE, 5.));
            for i in 1..=200 {
                let elapsed = f64::from(i) / 60.;
                let moving = tick(&mut t, &spec, WIDE, 5. + elapsed);
                let z = if spring == 0. {
                    if i >= 52 { 0. } else { 0.9_f64.powi(i) }
                } else {
                    let omega = TAU / spring;
                    let decay = (-omega * elapsed).exp();
                    let at = (1. + omega * elapsed) * decay;
                    if at < 0.0005 && omega * omega * elapsed * decay < 0.0005 { 0. } else { at }
                };
                let xy = (0.5 * z * z) as f32;
                for (got, want) in light(&t, &spec).into_iter().zip([xy, -xy, z as f32, 0.25]) {
                    assert!((got - want).abs() <= 1e-5, "{spring} frame {i}: {got} vs {want}");
                }
                if !moving {
                    assert!((10..200).contains(&i));
                    break;
                }
                assert!(i < 200);
            }
            assert_eq!(light(&t, &spec), [0., 0., 0., 0.25]);
            for i in 0..10 { assert!(!tick(&mut t, &spec, WIDE, 9. + f64::from(i) / 60.)); }
        }
    }

    #[test]
    fn a_shader_delivers_the_final_argument() {
        use crate::page::PointerTransform::{Reset, Roll};
        for (frame, name, point, goal, slot, fps) in [
            (TILE, "tile", [85., 58.], [0.5, 0.5, 1., 0.], 0, 20.),
            (WIDE, "card", [150., 25.], [0.5, -0.5, 1., 0.], 1, 10.),
        ] {
            let mut t = Tilts::default();
            let mut spec = Tilt { reference: label(name), argument: Some(if slot == 0 { 2 } else { 1 }), ..still() };
            let mut counts = [0; 2];
            for (n, start) in [0., 10.].into_iter().enumerate() {
                if n == 1 { spec.argument = Some(slot); spec.interval = 1. / fps; }
                assert!(!tick(&mut t, &spec, frame, start));
                let mut last = light(&t, &spec);
                assert_eq!(last, [0.; 4]);
                t.point_at(Some(point));
                assert!(tick(&mut t, &spec, frame, start + 1.));
                let mut stopped = false;
                for i in 1..=200 {
                    let moving = tick(&mut t, &spec, frame, start + 1. + f64::from(i) / 60.);
                    let value = light(&t, &spec);
                    counts[n] += usize::from(value != last);
                    last = value;
                    if !moving {
                        stopped = true;
                        if n == 0 { assert_eq!(counts[n], i as usize); }
                        break;
                    }
                }
                assert!(stopped);
                assert_eq!(last, goal);
                if n == 0 {
                    t.point_at(None);
                    rest(&mut t, &spec, frame, 5.);
                }
            }
            let [all, some] = counts;
            assert!(all > 30);
            if slot == 1 {
                assert!((2..=all / 5).contains(&some));
            } else {
                assert!(some < all / 2);
                t.control(Roll(name, 0.25));
                assert_eq!(t.pose(1, &spec).unwrap()[3], 0.25);
                tick(&mut t, &spec, frame, 15.);
                assert_eq!(light(&t, &spec)[3], 0.25);
                t.control(Reset);
                assert_eq!(light(&t, &spec), [0., 0., 0., 0.25]);
            }
        }
    }

    #[test]
    fn host_controls_keep_the_latest_pointer() {
        use crate::page::PointerTransform::{Freeze, Suspend};
        let mut t = Tilts::default();
        let spec = Tilt { reference: label("tile"), parallax: [4., 0.], spring: 0., ..still() };
        t.point_at(Some([85., 58.]));
        tick(&mut t, &spec, TILE, 0.);
        assert!(tick(&mut t, &spec, TILE, 1. / 60.));
        let held = t.states[&1].pose;
        t.control(Freeze(true));
        assert!(!t.running && !t.point_at(Some([35., 26.])));
        assert!(!tick(&mut t, &spec, TILE, 1.));
        assert_eq!(t.states[&1].pose, held);
        assert!(t.control(Freeze(false)).1);
        assert!(tick(&mut t, &spec, TILE, 2.));
        assert_eq!(t.target_of(1), Some([-0.5, -0.5, 1.]));
        t.point_at(Some([85., 58.]));
        rest(&mut t, &spec, TILE, 3.);
        assert_eq!(t.states[&1].pose.at, [0.5, 0.5, 1.]);
        assert!(t.control(Suspend(true)).1 && t.flags().1);
        assert!(tick(&mut t, &spec, TILE, 8.));
        assert_eq!(t.target_of(1), Some([0.; 3]));
        rest(&mut t, &spec, TILE, 8. + 1. / 60.);
        assert_eq!(t.states[&1].pose, Pose::default());
        assert!(!t.point_at(Some([85., 58.])));
        assert!(!tick(&mut t, &spec, TILE, 12.));
        assert_eq!(t.target_of(1), Some([0.; 3]));
        assert!(!t.control(Suspend(false)).1 && !t.flags().1);
        assert!(t.point_at(Some([85., 58.])));
        assert!(tick(&mut t, &spec, TILE, 13.));
        assert_eq!(t.target_of(1), Some([0.5, 0.5, 1.]));
        assert!(tick(&mut t, &spec, TILE, 13. + 1. / 60.));
        reduce(&mut t, &spec, TILE);
        t.point_at(Some([85., 58.]));
        reduce(&mut t, &spec, TILE);
    }

    fn reduce(t: &mut Tilts, spec: &Tilt, frame: Frame) {
        let stage = Stage { reduces_motion: true, ..Stage::at(30.) };
        t.begin();
        let place = Affine::moved(0., 0.);
        if let Some(name) = spec.reference { t.aim(name, frame, place); }
        assert!(!t.follow(1, spec, Some(stage), frame, place));
        assert!(!t.running);
        assert_eq!(t.states[&1].pose, Pose::default());
        assert!(look(t, spec).matrix.is_none());
    }

    #[test]
    fn a_card_freezes_suspends_and_reduces() {
        let mut t = Tilts::default();
        let mut spec = Tilt { reference: label("card"), parallax: [40., 0.], ..still() };
        t.point_at(Some([150., 50.]));
        rest(&mut t, &spec, WIDE, 0.);
        assert_eq!(look(&t, &spec).matrix.unwrap().0[12], 20.);
        spec.frozen = true;
        tick(&mut t, &spec, WIDE, 5.);
        t.point_at(Some([100., 50.]));
        assert!(!tick(&mut t, &spec, WIDE, 5. + 1. / 60.));
        assert_eq!(look(&t, &spec).matrix.unwrap().0[12], 20.);
        spec.frozen = false;
        rest(&mut t, &spec, WIDE, 6.);
        assert!(look(&t, &spec).matrix.is_none());
        t.point_at(Some([150., 50.]));
        rest(&mut t, &spec, WIDE, 10.);
        spec.suspended = true;
        rest(&mut t, &spec, WIDE, 15.);
        assert!(look(&t, &spec).matrix.is_none());
        spec.suspended = false;
        for i in 0..=5 { tick(&mut t, &spec, WIDE, 20. + f64::from(i) / 60.); }
        assert!(look(&t, &spec).matrix.unwrap().0[12] > 0.);
        reduce(&mut t, &spec, WIDE);
    }

    #[test]
    fn a_light_freezes_suspends_and_reduces() {
        let mut t = Tilts::default();
        let mut spec = Tilt { reference: label("card"), argument: Some(1), roll: 0.25, ..still() };
        let zero = [0., 0., 0., 0.25];
        assert!(!tick(&mut t, &spec, CARD, 0.));
        assert_eq!(light(&t, &spec), zero);
        t.point_at(Some([75., 25.]));
        rest(&mut t, &spec, CARD, 1.);
        spec.frozen = true;
        tick(&mut t, &spec, CARD, 5.);
        t.point_at(Some([25., 25.]));
        assert!(!tick(&mut t, &spec, CARD, 6.));
        assert_eq!(light(&t, &spec), [0.5, -0.5, 1., 0.25]);
        spec.frozen = false;
        spec.suspended = true;
        rest(&mut t, &spec, CARD, 7.);
        assert_eq!(light(&t, &spec), zero);
        spec.suspended = false;
        rest(&mut t, &spec, CARD, 12.);
        assert_eq!(light(&t, &spec), [-0.5, -0.5, 1., 0.25]);
        reduce(&mut t, &spec, CARD);
        assert_eq!(light(&t, &spec), zero);
        t.point_at(Some([150., 25.]));
        rest(&mut t, &spec, WIDE, 31.);
        assert_eq!(light(&t, &spec), [0.5, -0.5, 1., 0.25]);
        for point in [[150., 25.], [20., 20.]] {
            t.point_at(Some(point));
            reduce(&mut t, &spec, WIDE);
            assert_eq!(light(&t, &spec), zero);
        }
    }

    #[test]
    fn rolls_and_frame_notifications() {
        use crate::page::PointerTransform::{Frame, Roll};
        let mut t = Tilts::default();
        let angle = 6_f64.to_radians();
        let spec = Tilt { reference: label("card"), yaw: angle, perspective: 800., roll: 0.1, ..still() };
        tick(&mut t, &spec, WIDE, 0.);
        assert_eq!(t.pose(1, &spec).unwrap()[3], 0.1);
        let before = look(&t, &spec).matrix;
        assert_eq!(t.control(Roll("other", 0.2)), (false, false));
        assert_eq!(t.control(Roll("card", 0.2)), (true, true));
        assert_eq!(t.control(Roll("card", 0.2)), (false, false));
        assert!((t.pose(1, &spec).unwrap()[3] - 0.3).abs() < 1e-12);
        assert_ne!(look(&t, &spec).matrix, before);
        tick(&mut t, &spec, WIDE, 1. / 60.);
        assert!((t.pose(1, &spec).unwrap()[3] - 0.3).abs() < 1e-12);
        let mut t = Tilts::default();
        assert_eq!(t.control(Roll("card", 0.2)), (false, false));
        let spec = Tilt { roll: 0., ..spec };
        tick(&mut t, &spec, WIDE, 0.);
        assert_eq!(t.pose(1, &spec).unwrap()[3], 0.2);
        let mut t = Tilts::default();
        let spec = Tilt { pitch: angle, perspective: 0., ..spec };
        assert!(!tick(&mut t, &spec, WIDE, 0.));
        assert_eq!(t.control(Frame), (false, false));
        t.point_at(Some([150., 25.]));
        tick(&mut t, &spec, WIDE, 5.);
        for i in 1..=2 {
            tick(&mut t, &spec, WIDE, 5. + f64::from(i) / 60.);
            assert_eq!(t.control(Frame), (true, true));
        }
        rest(&mut t, &spec, WIDE, 5.05);
        assert_eq!(t.control(Frame), (true, false));
        assert!(!tick(&mut t, &spec, WIDE, 10.));
        assert_eq!(t.control(Frame), (false, false));
        let at = t.states[&1].pose.at;
        assert_eq!(at, [0.5, -0.5, 1.]);
        let raw = spec.matrix(at, [100.; 2], 1., 0.).0;
        let expected = Matrix::IDENTITY.rotated(angle / 2., [1., 0., 0.]).rotated(angle / 2., [0., 1., 0.]);
        assert_eq!(raw, expected);
    }

    #[test]
    fn late_and_unnamed_layers() {
        use crate::page::PointerTransform::{Reset, Roll};
        let mut t = Tilts::default();
        let mut spec = Tilt { reference: label("tile"), spring: 0., ..still() };
        let place = Affine::moved(0., 0.);
        t.point_at(Some([85., 58.]));
        rest(&mut t, &spec, TILE, 0.);
        t.control(Roll("tile", 0.3));
        for (parallax, x) in [(4., 2.), (6., 3.)] {
            spec.parallax[0] = parallax;
            assert!(!t.follow(2, &spec, Some(Stage::at(5.)), TILE, place));
            assert_eq!(&t.pose(2, &spec).unwrap()[..4], &[0.5, 0.5, 1., 0.3]);
            assert_eq!(t.look(2, &spec, [100., 64.], 2., [0.5; 2]).matrix.unwrap().0[12], x);
        }
        spec.reference = None;
        t.follow(2, &spec, Some(Stage::at(6.)), TILE, place);
        assert_eq!(&t.pose(2, &spec).unwrap()[..4], &[0.; 4]);

        let mut t = Tilts::default();
        let first = Frame { x: 0., y: 0., ..TILE };
        let second = Frame { x: 100., ..first };
        spec.parallax[0] = 4.;
        t.point_at(Some([75., 32.]));
        rest(&mut t, &spec, first, 0.);
        assert!(!t.follow(2, &spec, Some(Stage::at(5.)), second, place));
        assert_eq!(t.states[&2].pose, Pose::default());
        let held = t.states[&1].pose;
        spec.parallax[0] = 8.;
        tick(&mut t, &spec, first, 5.);
        assert_eq!(t.states[&1].pose, held);
        assert_eq!(look(&t, &spec).matrix.unwrap().0[12], 4.);
        t.point_at(Some([175., 32.]));
        assert!(tick(&mut t, &spec, first, 6.));
        let frozen = Tilt { frozen: true, roll: 0.2, parallax: [4., 0.], ..spec };
        t.follow(2, &frozen, Some(Stage::at(6.)), second, place);
        assert!(t.running);
        t.forget(1);
        t.begin();
        assert!(!t.follow(2, &frozen, Some(Stage::at(7.)), second, place));
        assert!(!t.running);
        assert_eq!(t.pose(2, &frozen).unwrap()[3], 0.2);
        assert_eq!(t.control(Reset), (false, false));
    }

    fn read_tilt(input: Input<'_>, theme: &mut Theme) -> Tilt {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let record = input.value(&constants, &mut arena).unwrap();
        let fields = Fields { values: Values { constants: &constants, arena: &arena }, record };
        Tilt::parse(&fields, None, theme).unwrap()
    }

    #[test]
    fn ordered_palettes_and_controls() {
        let mut theme = Theme::standard(false);
        let accent = Input::Text("accent");
        fn read(colors: Input<'_>) -> Tilt { read_tilt(Input::Record(&[("colors", colors)]), &mut Theme::standard(false)) }
        let expected = [theme.ink("accent", true), theme.ink("#11223344", true), theme.ink("accent", true)];
        let ordered = read_tilt(Input::Record(&[("colors", Input::List(&[accent, Input::Text("#11223344"), accent]))]), &mut theme);
        assert_eq!(&*ordered.colors, &expected);
        let changed = read_tilt(Input::Record(&[
            ("colors", Input::List(&[accent])), ("roll", Input::Double(1.5)), ("frozen", Input::Bool(true)),
        ]), &mut theme);
        assert_eq!((changed.roll, changed.frozen, changed.color([0.; 3])), (1.5, true, Some(expected[0])));
        for invalid in [Input::Int(3), Input::Text("missing")] {
            assert!(read(Input::List(&[accent, invalid, Input::Text("later")])).colors.is_empty());
        }
        assert!(read(Input::List(&[Input::Text("#ff0000"), Input::Int(4)])).colors.is_empty());
        assert!(still().colors.is_empty());
        assert!(read(accent).colors.is_empty());
        for (n, want) in [(0, 0), (1, 1), (4096, 4096), (4097, 0)] {
            assert_eq!(read(Input::List(&vec![accent; n])).colors.len(), want);
        }
    }

    #[test]
    fn a_palette_tracks_the_theme() {
        let red = [1., 0., 0., 1.];
        let base = [0., 0., 0., 1.];
        for name in ["themeOnly", "current"] {
            for available in [true, false, false, true] {
                let mut tokens = std::collections::HashMap::from([("baseInk".to_string(), base)]);
                if available { tokens.insert(name.to_string(), red); }
                let mut theme = Theme::new(false, tokens);
                let spec = read_tilt(Input::Record(&[("colors", Input::List(&[Input::Text(name)]))]), &mut theme);
                assert_eq!(spec.color([0.; 3]).map(|ink| theme.rgba(ink)), available.then_some(red));
                assert_eq!(theme.token("baseInk"), base);
            }
        }
    }

    #[test]
    fn palette_and_size_changes_preserve_motion() {
        let mut theme = Theme::new(false, [
            ("black".into(), [0., 0., 0., 1.]), ("gray".into(), [0.5, 0.5, 0.5, 1.]), ("white".into(), [1.; 4]),
        ].into());
        let colors = ["black", "gray", "white"].map(|s| theme.ink(s, true));
        let mut spec = Tilt { reference: label("tile"), spring: 0., colors: Arc::from([colors[0]]), ..still() };
        let mut t = Tilts::default();
        t.point_at(Some([85., 58.]));
        tick(&mut t, &spec, TILE, 0.);
        tick(&mut t, &spec, TILE, 1. / 60.);
        let held = t.states[&1].pose;
        let matrix = look(&t, &spec).matrix;
        assert!(t.color(1, &spec).is_some());
        spec.colors = Arc::default();
        assert!(tick(&mut t, &spec, TILE, 1. / 60.));
        assert_eq!(t.states[&1].pose, held);
        assert_eq!(look(&t, &spec).matrix, matrix);
        assert_eq!(t.color(1, &spec), None);
        tick(&mut t, &spec, TILE, 2. / 60.);
        assert!(t.states[&1].pose.at[0] > held.at[0]);

        let mut t = Tilts::default();
        spec.colors = colors.into();
        let sized = Tilt { perspective: 800., origin: Some([0.; 2]), colors: Arc::default(), ..spec.clone() };
        assert_eq!(t.color(1, &spec), Some(colors[1]));
        t.point_at(Some([109., 42.]));
        rest(&mut t, &spec, TILE, 0.);
        assert_eq!(t.color(1, &spec), Some(colors[2]));
        for (width, expected) in [(100., 0.0625), (200., 0.125)] {
            let matrix = sized.matrix(t.states[&1].pose.at, [width, 64.], 2., 0.).0;
            assert!((matrix.0[8] - expected).abs() <= 1e-12);
        }
    }

    #[test]
    fn colors_and_edge_visibility_follow_the_pointer_and_roll() {
        let mut theme = Theme::standard(false);
        let [red, green, blue] = ["#ff0000", "#00ff00", "#0000ff"].map(|s| theme.ink(s, true));
        let spec = Tilt { raw: true, colors: [red, green, blue].into(), reference: label("card"), ..still() };
        let mut t = Tilts::default();
        assert_eq!(theme.rgba(t.color(1, &spec).unwrap()), [0., 1., 0., 1.]);
        t.point_at(Some([190., 50.]));
        rest(&mut t, &spec, WIDE, 0.);
        assert_eq!(theme.rgba(t.color(1, &spec).unwrap()), [0., 0., 1., 1.]);
        let angle = 6.5_f64.to_radians();
        let edge = Tilt {
            pitch: angle, yaw: angle, perspective: 800., thickness: 9., shift: true, shift_opacity: Some(0.35),
            reference: label("card"), ..still()
        };
        let mut t = Tilts::default();
        assert!(!look(&t, &edge).is_visible);
        t.point_at(Some([190., 50.]));
        rest(&mut t, &edge, WIDE, 0.);
        assert!(look(&t, &edge).is_visible);
        let mut swaying = Tilt { yaw: angle, perspective: 800., colors: [red, blue].into(), ..still() };
        let mut t = Tilts::default();
        let before = look(&t, &swaying).matrix;
        for i in 1..=10 {
            swaying.roll = f64::from(i) / 20.;
            tick(&mut t, &swaying, WIDE, f64::from(i) / 60.);
            assert_eq!(t.color(1, &swaying), Some(blue));
        }
        assert_ne!(look(&t, &swaying).matrix, before);
    }

    #[test]
    fn a_tilted_card_with_fit_stays_inside_its_width_and_rotation_keeps_the_center() {
        let fit = Tilt {
            pitch: 6.5_f64.to_radians(),
            yaw: 6.5_f64.to_radians(),
            perspective: 800.,
            origin: Some([0., 0.]),
            fit: true,
            thickness: 2.4,
            spring: 0.,
            ..still()
        };
        for point in [[1., 1.], [199., 1.], [1., 99.], [199., 99.], [199., 50.]] {
            let mut tilts = Tilts::default();
            tilts.point_at(Some(point));
            rest(&mut tilts, &fit, WIDE, 0.);
            let m = tilts.look(1, &fit, [100.; 2], 1., [0.5; 2]).matrix.unwrap().0;
            let xs: Vec<f64> = [(-50., -50.), (50., -50.), (-50., 50.), (50., 50.)]
                .into_iter()
                .map(|(cx, cy)| {
                    let w = cx * m[3] + cy * m[7] + m[15];
                    (cx * m[0] + cy * m[4] + m[12]) / w + 50.
                })
                .collect();
            let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            assert!(min_x >= -1e-6 && max_x <= 100. + 1e-6);
            assert!(max_x - min_x > 90. && max_x - min_x < 100.);
        }

        let rotated = Tilt { rotate: 60_f64.to_radians(), raw: true, ..still() };
        let mut tilts = Tilts::default();
        tilts.point_at(Some([200. - 1e-9, 50.]));
        rest(&mut tilts, &rotated, WIDE, 0.);
        let m = tilts.look(1, &rotated, [100.; 2], 1., [0.5; 2]).matrix.unwrap().0;
        let center_x = m[12] + 50.;
        let center_y = m[13] + 50.;
        assert!((center_x - 50.).abs() < 1e-6 && (center_y - 50.).abs() < 1e-6);
        assert!((m[1].atan2(m[0]).to_degrees() - 60.).abs() < 1e-6);
    }

    #[test]
    fn every_field_stays_in_its_bounds() {
        let mut theme = Theme::standard(false);
        let point = [Input::Double(10.), Input::Double(-10.)];
        let spec = read_tilt(Input::Record(&[
            ("pitch", Input::Double(300.)), ("yaw", Input::Double(-250.)), ("perspective", Input::Double(f64::NAN)),
            ("scale", Input::Double(50.)), ("returnSpring", Input::Double(10.)), ("origin", Input::List(&point)),
            ("shaderArgument", Input::Double(2.5)), ("shaderFps", Input::Double(60.)), ("colorAxis", Input::Double(1.)),
            ("shiftOpacity", Input::Double(-5.)), ("roll", Input::Double(9.)), ("suspended", Input::Bool(true)), ("frozen", Input::Bool(false)),
        ]), &mut theme);
        assert_eq!(spec, Tilt {
            pitch: PI, yaw: -PI, scale: 16., spring: 4., origin: Some([4., -4.]), interval: 1. / 60., vertical_color: true,
            shift_opacity: Some(0.), roll: PI, suspended: true, ..still()
        });
        assert_eq!((spec.perspective, spec.argument, spec.frozen), (0., None, false));
    }

    #[test]
    fn a_roll_of_the_page_and_a_roll_of_the_host_add_up_to_half_a_turn_at_most() {
        use crate::page::PointerTransform::Roll;
        let mut t = Tilts::default();
        let spec = Tilt { reference: label("card"), pitch: 20_f64.to_radians(), yaw: 20_f64.to_radians(), perspective: 800., roll: 2., ..still() };
        tick(&mut t, &spec, CARD, 0.);
        assert_eq!(t.control(Roll("card", 2.5)), (true, true));
        assert_eq!(t.pose(1, &spec).unwrap()[3], PI);
        assert_eq!(t.control(Roll("card", f64::NAN)), (true, true));
        assert_eq!(t.pose(1, &spec).unwrap()[3], 2.);
    }

    #[test]
    fn a_shader_waits_for_its_interval_only_while_the_pose_moves() {
        let mut state = State { target: [1., 0., 1.], waited: 0.01, ..State::default() };
        assert!(state.moves());
        assert!(!state.is_due(1. / 30., true));
        state.waited = 0.04;
        assert!(state.is_due(1. / 30., true));
        assert!((state.waited - (0.04 - 1. / 30.)).abs() < 1e-12);
        assert!(state.is_due(1. / 30., false) && state.waited == 0.);
        assert!(state.is_due(0., true));
    }

    #[test]
    fn an_edge_shows_only_when_it_is_wide_enough_and_colors_end_with_the_palette() {
        let mut theme = Theme::standard(false);
        let colors = ["#000000", "#400000", "#800000", "#c00000", "#ff0000"].map(|name| theme.ink(name, true));
        let angle = 15_f64.to_radians();
        let spec = Tilt {
            pitch: angle, yaw: angle, perspective: 600., scale: 1.1, thickness: 8., fit: true, shift: true,
            shift_opacity: Some(0.5), colors: colors.into(), ..still()
        };
        assert_eq!(spec.matrix([0.; 3], [200., 100.], 2., 0.), (Matrix::IDENTITY, false));
        let (matrix, is_visible) = spec.matrix([1., 0., 1.], [200., 100.], 2., 0.);
        assert!(matrix != Matrix::IDENTITY && is_visible);
        assert_eq!([[1., 0., 1.], [-1., 0., 1.]].map(|pose| spec.color(pose)), [Some(colors[4]), Some(colors[0])]);
        let raw = Tilt { raw: true, colors: colors.into(), ..still() };
        assert_eq!([[1e25, 0., 1.], [-1e25, 0., 1.]].map(|pose| raw.color(pose)), [Some(colors[4]), Some(colors[0])]);
        assert_eq!(still().color([1., 0., 1.]), None);
    }

    #[test]
    fn a_host_gets_the_weighted_pose_with_the_angles_of_the_specification() {
        let mut t = Tilts::default();
        let spec = Tilt { pitch: 6_f64.to_radians(), yaw: 12_f64.to_radians(), roll: 0.1, ..still() };
        t.states.insert(1, State { pose: Pose { at: [0.5, -0.5, 0.5], ..Pose::default() }, ..State::default() });
        let [x, y, hover, roll, pitch, yaw] = t.pose(1, &spec).unwrap();
        assert_eq!([x, y, hover, roll], [0.25, -0.25, 0.5, 0.1]);
        assert!((pitch - 1.5_f64.to_radians()).abs() < 1e-12);
        assert!((yaw - 3_f64.to_radians() - 0.1).abs() < 1e-12);
    }
}
