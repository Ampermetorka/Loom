use super::{Kind, LayerId, Output, PRESETS, Property, Words, put};
use loom_animation_clock::{Completion, FiniteTrack, Timing};
use loom_motion::layer_motion::mirror::{Channel, Mirror};
use loom_motion::layer_motion::runs::{Playback, Run, Runs, Value};
use loom_motion::transforms::{Affine, Matrix};
use loom_motion::{Curve, CurveKind, KeyframeClock, KeyframeOptions, Point, Rect, Segments, Size, TimingCurve};

pub(super) const RUN: u64 = 1 << 63;
const NEW: u64 = u64::MAX;
const ALL: u64 = u64::MAX;
const UNATTENDED: u64 = u64::MAX - 1;
const COVER: u64 = u64::MAX - 2;
const WITH_COVERED: u64 = 0x80;
const POSE: u64 = 0x40;
const POSE_WIDTH: usize = 11;
const PROPERTIES: [&str; 22] = [
    "opacity", "cornerRadius", "borderWidth", "position", "bounds", "transform", "backgroundColor", "borderColor",
    "colors", "locations", "startPoint", "endPoint", "path", "fillColor", "strokeColor", "lineWidth", "miterLimit",
    "strokeStart", "strokeEnd", "contents", "transition", "arrival",
];
const MOVING: [&str; 3] = ["position", "bounds", "transform"];
const LARGEST: usize = 16;

const COMPLETES: u64 = 1;
const ADDITIVE: u64 = 1 << 1;
const STAYS: u64 = 1 << 2;
const REPEATS: u64 = 1 << 3;
const DISCRETE: u64 = 1 << 4;
const FILLS_BEFORE: u64 = 1 << 5;
const FILLS_AFTER: u64 = 1 << 6;
const IS_CURVE: u64 = 1 << 7;
const FROM_SHOWN: u64 = 1 << 8;
const HAS_MODEL: u64 = 1 << 9;
const IS_CENTERED: u64 = 1 << 10;

const IS_RUNNING: u64 = 1;
const IS_REPEATING: u64 = 1 << 1;
const MOVES: u64 = 1 << 2;

fn width(value: &Value) -> usize {
    match value {
        Value::Number(_) => 1,
        Value::Point(_) | Value::Size(_) => 2,
        Value::Rect(_) | Value::Color(_) => 4,
        Value::Transform(_) => 16,
        Value::Numbers(values) => values.len(),
        Value::Colors(values) => values.len() * 4,
    }
}

fn write_value(value: &Value, out: &mut Vec<u64>) {
    let mut add = |numbers: &[f64]| out.extend(numbers.iter().map(|number| number.to_bits()));
    match value {
        Value::Number(v) => add(&[*v]),
        Value::Point(v) => add(&[v.x, v.y]),
        Value::Size(v) => add(&[v.width, v.height]),
        Value::Rect(v) => add(&[v.origin.x, v.origin.y, v.size.width, v.size.height]),
        Value::Color(v) => add(v),
        Value::Transform(Matrix(v)) => add(v),
        Value::Numbers(v) => add(v),
        Value::Colors(v) => add(v.as_flattened()),
    }
}

impl Words<'_> {
    fn numbers<const N: usize>(&mut self) -> Option<[f64; N]> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = self.number()?;
        }
        Some(numbers)
    }

    fn list(&mut self) -> Option<Vec<f64>> {
        (0..self.count(1)?).map(|_| self.number()).collect()
    }

    fn name(&mut self) -> Option<String> {
        let length = usize::try_from(self.next()?).ok()?;
        let words = length.div_ceil(8);
        if words > self.0.len() {
            return None;
        }
        let mut bytes: Vec<u8> = (0..words).filter_map(|_| self.next()).flat_map(u64::to_le_bytes).collect();
        bytes.truncate(length);
        String::from_utf8(bytes).ok()
    }

    fn value(&mut self) -> Option<Value> {
        Some(match self.next()? {
            0 => Value::Number(self.number()?),
            1 => self.numbers().map(|[x, y]| Value::Point(Point { x, y }))?,
            2 => self.numbers().map(|[width, height]| Value::Size(Size { width, height }))?,
            3 => self.numbers().map(|[x, y, width, height]| Value::Rect(Rect::new(x, y, width, height)))?,
            4 => Value::Color(self.numbers()?),
            5 => Value::Transform(Matrix(self.numbers()?)),
            6 => Value::Numbers(self.list()?),
            7 => Value::Colors((0..self.count(4)?).map(|_| self.numbers()).collect::<Option<_>>()?),
            _ => return None,
        })
    }

    fn segments(&mut self, count: usize) -> Option<Segments> {
        let times = Some(self.list()?);
        let points = (0..self.count(4)?).map(|_| self.numbers()).collect::<Option<Vec<_>>>()?;
        let curves = points.into_iter().map(loom_motion::Timing::Bezier).collect();
        Some(Segments::new(count, &KeyframeOptions { times, curves, ..KeyframeOptions::default() }, None))
    }

    fn curve(&mut self) -> Option<Curve> {
        let (timing, is_finite) = self.timing_parts()?;
        let kind = match timing.kind {
            Kind::Timing(preset) => {
                use loom_motion::Preset::{Default, EaseIn, EaseInOut, EaseOut, Linear};
                let at = PRESETS.iter().position(|known| *known == preset)?;
                CurveKind::Preset([Linear, EaseIn, EaseOut, EaseInOut, Default][at])
            }
            Kind::Bezier(a, b, c, d) => CurveKind::Bezier([a, b, c, d]),
            Kind::Spring { mass, stiffness, damping, spring_duration } => {
                CurveKind::Spring { mass, stiffness, damping, spring_duration }
            }
        };
        Some(Curve::new(kind, if is_finite { timing.duration } else { f64::NAN }, timing.delay))
    }
}

fn finite(curve: Curve, start: f64, duration: f64, axis: u8, from: f64, to: f64) -> Option<FiniteTrack> {
    use loom_motion::Preset;
    let kind = match curve.kind {
        CurveKind::Preset(preset) => Kind::Timing(PRESETS[match preset {
            Preset::Linear => 0,
            Preset::EaseIn => 1,
            Preset::EaseOut => 2,
            Preset::EaseInOut => 3,
            Preset::Default => 4,
        }]),
        CurveKind::Bezier([a, b, c, d]) => Kind::Bezier(a, b, c, d),
        CurveKind::Spring { mass, stiffness, damping, spring_duration } => {
            Kind::Spring { mass, stiffness, damping, spring_duration }
        }
    };
    let property = *super::PROPERTIES.get(axis as usize)?;
    FiniteTrack::between(property, from, to, start, Timing::new(kind, duration, 0.0))
}

struct Frames {
    key: u64,
    mirror: Mirror,
    pose: [f64; POSE_WIDTH],
    is_over: bool,
}

#[derive(Default)]
struct Player {
    runs: Runs<u64>,
    frames: Option<Frames>,
    transform: Option<Matrix>,
    moment: f64,
    shown: Vec<u64>,
    rests: bool,
}

impl Player {
    fn room(&self) -> usize {
        let frames = if self.frames.is_some() { 5 + POSE_WIDTH } else { 0 };
        4 + frames + self.runs.entries().map(|(_, run, _)| room(run.values())).sum::<usize>()
    }

    fn plays_frames(&self) -> bool {
        self.frames.as_ref().is_some_and(|frames| !frames.is_over)
    }

    fn is_empty(&self) -> bool {
        self.runs.is_empty() && !self.plays_frames()
    }

    fn advance(&mut self, now: f64, ends: &mut Vec<(u64, bool)>) {
        self.moment = self.moment.max(now);
        self.runs.advance(self.moment, ends);
        let Some(frames) = self.frames.as_mut().filter(|frames| !frames.is_over) else { return };
        (frames.pose, frames.is_over) = frames.mirror.sample(self.moment);
        if frames.is_over {
            ends.push((frames.key, true));
        }
    }

    fn remove_all(&mut self, ends: &mut Vec<(u64, bool)>) {
        self.runs.remove_all(ends);
        if let Some(frames) = self.frames.as_mut().filter(|frames| !frames.is_over) {
            frames.is_over = true;
            ends.push((frames.key, false));
        }
    }

    fn moves(&self) -> bool {
        self.plays_frames()
            || self.runs.entries().any(|(_, run, _)| run.playback.is_running(self.moment, run.values().len()))
    }

    fn tracks(&self) -> Vec<(u64, u8)> {
        let mut tracks = Vec::new();
        for (key, run, covered) in self.runs.entries() {
            let Some((_, channels)) = run.window(self.moment).filter(|_| !covered) else { return Vec::new() };
            tracks.extend(channels.into_iter().flatten().map(|channel| (key, channel.kind)));
        }
        tracks
    }

    fn write(&self, place: u64) -> Vec<u64> {
        let now = self.moment;
        let (mut flags, mut ids, mut parts, mut count) = (0, 0, Vec::new(), 0);
        let mut block = vec![place, 0];
        block.push(self.runs.next_event(now).unwrap_or(f64::NAN).to_bits());
        block.push(self.runs.transition_end().unwrap_or(f64::NAN).to_bits());
        if let Some(frames) = &self.frames {
            if !frames.is_over {
                block.push(frames.key);
                (flags, ids) = (IS_RUNNING, 1);
            }
            parts.extend([POSE | (POSE_WIDTH as u64) << 8, frames.key]);
            parts.extend(frames.pose.map(f64::to_bits));
            count = 1;
        }
        let mut seen: Vec<&str> = Vec::new();
        for (key, run, _) in self.runs.entries() {
            block.push(key);
            ids += 1;
            let property = run.path().0;
            if run.playback.is_running(now, run.values().len()) {
                flags |= if run.playback.repeats { IS_REPEATING } else { IS_RUNNING };
                flags |= if MOVING.contains(&property) { MOVES } else { 0 };
            }
            let Some(index) = PROPERTIES.iter().position(|name| *name == property) else { continue };
            if seen.contains(&property) {
                continue;
            }
            seen.push(property);
            let model = (property == "transform").then(|| Value::Transform(self.transform.unwrap_or(Matrix::IDENTITY)));
            let covers = index < 2 && self.runs.entries().any(|(_, run, covered)| covered && run.path().0 == property);
            for uncovered in [true, false] {
                if !uncovered && !covers {
                    continue;
                }
                let Some(shown) = self.runs.shown(property, now, model.as_ref(), uncovered) else { continue };
                let id = index as u64 | if uncovered { 0 } else { WITH_COVERED };
                parts.extend([id | (width(&shown.value) as u64) << 8 | u64::from(shown.over_model) << 32, shown.key]);
                write_value(&shown.value, &mut parts);
                count += 1;
            }
        }
        let tracks = self.tracks();
        block[1] = ids | count << 16 | (tracks.len() as u64) << 32 | flags << 48;
        for (key, kind) in tracks {
            block.extend([key, u64::from(kind)]);
        }
        block.extend(parts);
        block
    }
}

fn room(values: &[Value]) -> usize {
    11 + 2 * values.iter().map(width).max().unwrap_or(0).max(LARGEST)
}

struct Slot {
    generation: u32,
    player: Option<Player>,
}

#[derive(Default)]
pub(super) struct Players {
    slots: Vec<Slot>,
    changed: Vec<usize>,
    ends: Vec<(u64, bool)>,
}

pub(super) enum Order {
    Play { now: f64, place: u64, replaced: u64, key: u64, run: Box<Run>, flags: u64, model: Option<Value> },
    Stop { now: f64, place: u64, key: u64 },
    Turn { place: u64, transform: Matrix },
    Frames { now: f64, key: u64, mirror: Box<Mirror> },
}

impl Order {
    pub(super) fn read(operation: u64, words: &mut Words) -> Option<Self> {
        match operation {
            super::PLAY => Self::play(words),
            super::STOP => Some(Self::Stop { now: words.number()?, place: words.next()?, key: words.next()? }),
            super::FRAMES => Self::frames(words),
            _ => Some(Self::Turn { place: words.next()?, transform: Matrix::affine(Affine(words.numbers()?)) }),
        }
    }

    fn frames(words: &mut Words) -> Option<Self> {
        let (now, key) = (words.number()?, words.next()?);
        let [start, duration, offset, repeat_count, end, opacity, width, height] = words.numbers()?;
        let (repeat_count, autoreverse) = (repeat_count as f32, words.next()? == 1);
        let options = KeyframeOptions { duration, offset, repeat_count, autoreverse, ..KeyframeOptions::default() };
        let mut channels = [const { None }; POSE_WIDTH];
        for channel in &mut channels {
            let values = words.list()?;
            if !values.is_empty() {
                *channel = Some(Channel { segments: words.segments(values.len())?, values });
            }
        }
        let clock = KeyframeClock::starting(&options, start);
        let mirror = Box::new(Mirror { clock, end, opacity, size: Size { width, height }, channels });
        Some(Self::Frames { now, key, mirror })
    }

    fn play(words: &mut Words) -> Option<Self> {
        let (now, place, replaced, key) = (words.number()?, words.next()?, words.next()?, words.next()?);
        let (flags, path) = (words.next()?, words.name()?);
        let has = |flag| flags & flag != 0;
        let model = if has(HAS_MODEL) { Some(words.value()?) } else { None };
        let mut values = (0..words.count(2)?).map(|_| words.value()).collect::<Option<Vec<_>>>()?;
        let mut run = if has(IS_CURVE) {
            let to = values.pop()?;
            let from = values.pop().unwrap_or_else(|| to.clone());
            let curve = words.curve()?;
            let mut run = Run::curve(&path, from, to, curve, now);
            run.follows_window = has(IS_CENTERED) && curve.delay == 0.0;
            run
        } else {
            let [begin, duration, offset] = words.numbers()?;
            let segments = words.segments(values.len())?;
            let whole = if words.next()? == 1 { Some(TimingCurve::new(words.numbers()?)) } else { None };
            let playback = Playback { offset, fills_before: has(FILLS_BEFORE), ..Playback::new(begin, duration) };
            Run::keyframes(&path, values, playback, segments, whole)
        };
        (run.playback.repeats, run.playback.discrete) = (has(REPEATS), has(DISCRETE));
        (run.playback.fills_after, run.removes, run.additive) = (has(FILLS_AFTER), !has(STAYS), has(ADDITIVE));
        run.completion = has(COMPLETES).then_some(key);
        Some(Self::Play { now, place, replaced, key, run: Box::new(run), flags, model })
    }

    fn room(&self) -> usize {
        match self {
            Self::Play { run, .. } => 4 + room(run.values()),
            Self::Frames { .. } => 9 + POSE_WIDTH,
            _ => 0,
        }
    }
}

impl Players {
    fn live(&self) -> impl Iterator<Item = &Player> {
        self.slots.iter().filter_map(|slot| slot.player.as_ref())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.live().next().is_none()
    }

    pub(super) fn room(&self, order: Option<&Order>) -> usize {
        let held: usize = self.live().map(Player::room).sum::<usize>() + order.map_or(0, Order::room);
        if held == 0 { 0 } else { 2 + held }
    }

    pub(super) fn running(&self) -> usize {
        self.live().map(|player| player.tracks().len()).sum()
    }

    fn find(&mut self, place: u64) -> Option<(usize, &mut Player)> {
        let index = place as u32 as usize;
        let slot = self.slots.get_mut(index)?;
        if slot.generation != (place >> 32) as u32 {
            return None;
        }
        Some((index, slot.player.as_mut()?))
    }

    fn open(&mut self) -> usize {
        let player = Some(Player::default());
        if let Some(index) = self.slots.iter().position(|slot| slot.player.is_none()) {
            self.slots[index].player = player;
            return index;
        }
        self.slots.push(Slot { generation: 0, player });
        self.slots.len() - 1
    }

    pub(super) fn take(&mut self, order: Order, out: &mut Output) -> Option<u64> {
        let mut ends = std::mem::take(&mut self.ends);
        let index = match order {
            Order::Play { now, place, replaced, key, mut run, flags, model } => {
                let index = if place == NEW { self.open() } else { self.find(place)?.0 };
                let player = self.slots[index].player.as_mut()?;
                let property = run.path().0.to_owned();
                if let Some(model) = &model && flags & FROM_SHOWN != 0 {
                    let shown = player.runs.value(&property, player.moment, model, false);
                    if let Some(from) = shown.as_ref().unwrap_or(model).value(run.path().1) {
                        run.starts(from);
                    }
                }
                if let ("transform", Some(Value::Transform(model))) = (property.as_str(), model) {
                    player.transform = Some(model);
                }
                player.moment = player.moment.max(now);
                player.runs.remove(replaced, &mut ends);
                player.runs.add(key, *run, player.moment, &mut ends);
                index
            }
            Order::Stop { now, place, key } => {
                let (index, player) = self.find(place)?;
                match key {
                    ALL => player.remove_all(&mut ends),
                    UNATTENDED => {
                        for key in player.runs.unattended_keys().collect::<Vec<_>>() {
                            player.runs.remove(key, &mut ends);
                        }
                    }
                    COVER => player.runs.cover(),
                    _ => player.runs.remove(key, &mut ends),
                }
                player.advance(now, &mut ends);
                index
            }
            Order::Turn { place, transform } => {
                let (index, player) = self.find(place)?;
                player.transform = Some(transform);
                index
            }
            Order::Frames { now, key, mirror } => {
                let index = self.open();
                let player = self.slots[index].player.as_mut()?;
                player.moment = player.moment.max(now);
                let (pose, _) = mirror.sample(player.moment);
                player.frames = Some(Frames { key, mirror: *mirror, pose, is_over: false });
                index
            }
        };
        let place = index as u64 | u64::from(self.slots[index].generation) << 32;
        self.report(index, true);
        self.finish(ends, out);
        Some(place)
    }

    pub(super) fn advance(&mut self, now: f64, out: &mut Output) {
        let mut ends = std::mem::take(&mut self.ends);
        for index in 0..self.slots.len() {
            let Some(player) = self.slots[index].player.as_mut().filter(|player| !player.rests) else { continue };
            player.advance(now, &mut ends);
            self.report(index, false);
        }
        self.finish(ends, out);
    }

    fn report(&mut self, index: usize, always: bool) {
        let slot = &mut self.slots[index];
        let place = index as u64 | u64::from(slot.generation) << 32;
        let Some(player) = &mut slot.player else { return };
        let shown = player.write(place);
        player.rests = !player.moves() && player.runs.next_event(player.moment).is_none();
        if always || shown != player.shown {
            player.shown = shown;
            self.changed.push(index);
        }
    }

    fn finish(&mut self, mut ends: Vec<(u64, bool)>, out: &mut Output) {
        out.completions.extend(ends.drain(..).map(|(token, finished)| Completion { token, finished }));
        self.ends = ends;
    }

    pub(super) fn write(&mut self, mut at: usize, output: &mut [u8]) {
        if self.is_empty() {
            return;
        }
        put(output, at, self.changed.len() as u64);
        let mut next = f64::INFINITY;
        for player in self.live() {
            next = next.min(if player.moves() { f64::NEG_INFINITY } else { player.runs.next_event(player.moment).unwrap_or(next) });
        }
        put(output, at + 1, next.to_bits());
        at += 2;
        for index in self.changed.drain(..) {
            let slot = &mut self.slots[index];
            let Some(player) = &slot.player else { continue };
            for word in &player.shown {
                put(output, at, *word);
                at += 1;
            }
            if player.is_empty() {
                slot.player = None;
                slot.generation = slot.generation.wrapping_add(1);
            }
        }
    }

    fn player(&self, key: u64) -> Option<(&Player, &Run)> {
        self.live().find_map(|player| {
            player.runs.entries().find(|(known, _, _)| *known == key).map(|(_, run, _)| (player, run))
        })
    }

    pub(super) fn track(&self, key: u64, axis: u8) -> Option<FiniteTrack> {
        let (player, run) = self.player(key)?;
        let (curve, channels) = run.window(player.moment)?;
        let channel = channels.into_iter().flatten().find(|channel| channel.axis == axis)?;
        finite(curve, run.playback.begin, run.playback.duration, axis, channel.from, channel.to)
    }

    pub(super) fn hold(&mut self, layer: LayerId, property: Property, value: f64) {
        let key = super::layer_word(layer);
        for player in self.slots.iter_mut().filter_map(|slot| slot.player.as_mut()) {
            if let Some(run) = player.runs.run_mut(key) {
                run.held[usize::from(property == Property::PositionY)] = Some(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINEAR: [f64; 6] = [0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

    struct Clock(u64);

    struct Block {
        place: u64,
        ids: Vec<u64>,
        flags: u64,
        next: f64,
        end: f64,
        tracks: Vec<(u64, u64)>,
        parts: Vec<(u64, u64, u64, Vec<f64>)>,
    }

    struct Reply {
        place: u64,
        ends: Vec<(u64, u64)>,
        next: f64,
        blocks: Vec<Block>,
    }

    fn bits(numbers: &[f64]) -> impl Iterator<Item = u64> {
        numbers.iter().map(|number| number.to_bits())
    }

    impl Clock {
        fn send(&mut self, input: &[u64], length: usize) -> Option<Vec<u64>> {
            let input: Vec<u8> = input.iter().flat_map(|word| word.to_le_bytes()).collect();
            let mut output = vec![0; length * 8];
            let answer = super::super::step(self.0, &input, &mut output);
            if answer.state != crate::DONE {
                return None;
            }
            if self.0 == 0 {
                self.0 = answer.id;
            }
            Some(output.as_chunks().0.iter().map(|word| u64::from_le_bytes(*word)).collect())
        }

        fn ask(&mut self, input: &[u64]) -> Reply {
            let words = self.send(input, 400).unwrap();
            let count = words[2] as usize;
            let ends = (0..count).map(|i| (words[3 + 2 * i], words[4 + 2 * i])).collect();
            let mut at = 3 + 2 * count;
            let (blocks, next) = (words[at], f64::from_bits(words[at + 1]));
            at += 2;
            let mut take = || {
                at += 1;
                words[at - 1]
            };
            let blocks = (0..blocks)
                .map(|_| {
                    let (place, sizes) = (take(), take());
                    let (next, end) = (f64::from_bits(take()), f64::from_bits(take()));
                    let ids = (0..sizes & 0xffff).map(|_| take()).collect();
                    let tracks = (0..sizes >> 32 & 0xffff).map(|_| (take(), take())).collect();
                    let parts = (0..sizes >> 16 & 0xffff)
                        .map(|_| {
                            let (head, key) = (take(), take());
                            let numbers = (0..head >> 8 & 0xff_ffff).map(|_| f64::from_bits(take())).collect();
                            (head & 0xff, head >> 32, key, numbers)
                        })
                        .collect();
                    Block { place, ids, flags: sizes >> 48, next, end, tracks, parts }
                })
                .collect();
            Reply { place: words[1], ends, next, blocks }
        }

        fn tick(&mut self, now: f64) -> Reply {
            self.ask(&[super::super::COMMIT, now.to_bits(), 0])
        }
    }

    impl Drop for Clock {
        fn drop(&mut self) {
            crate::free(self.0);
        }
    }

    fn head(now: f64, place: u64, replaced: u64, key: u64, flags: u64, path: &str) -> Vec<u64> {
        let mut words = vec![super::super::PLAY, now.to_bits(), place, replaced, RUN | key, flags, path.len() as u64];
        words.extend(path.as_bytes().chunks(8).map(|part| {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            u64::from_le_bytes(word)
        }));
        words
    }

    fn fade(now: f64, place: u64, replaced: u64, key: u64, flags: u64, from: f64, to: f64) -> Vec<u64> {
        let mut words = head(now, place, replaced, key, flags | IS_CURVE, "opacity");
        words.extend([2, 0, from.to_bits(), 0, to.to_bits(), 1 << 8]);
        words.extend(bits(&LINEAR));
        words
    }

    fn slide(now: f64, place: u64, key: u64, from: [f64; 2]) -> Vec<u64> {
        let mut words = head(now, place, 0, key, IS_CURVE | ADDITIVE | IS_CENTERED, "position");
        words.extend([2, 1]);
        words.extend(bits(&from));
        words.extend([1, 0, 0, 1 << 8]);
        words.extend(bits(&LINEAR));
        words
    }

    #[test]
    fn one_answer_carries_every_layer_that_changed() {
        let mut clock = Clock(0);
        let first = clock.ask(&fade(1.0, NEW, 0, 1, COMPLETES, 0.0, 1.0));
        let second = clock.ask(&slide(1.0, NEW, 2, [40.0, 0.0]));
        assert_ne!(first.place, second.place);
        assert_eq!(second.blocks.len(), 1);
        let half = clock.tick(1.5);
        assert_eq!(half.next, f64::NEG_INFINITY);
        assert_eq!(half.blocks.iter().map(|block| block.place).collect::<Vec<_>>(), [first.place, second.place]);
        assert_eq!(half.blocks[0].parts, [(0, 0, RUN | 1, vec![0.5])]);
        assert_eq!(half.blocks[1].parts, [(3, u64::from(u32::MAX), RUN | 2, vec![20.0, 0.0])]);
        assert_eq!([half.blocks[0].flags, half.blocks[1].flags], [IS_RUNNING, IS_RUNNING | MOVES]);
        assert_eq!([half.blocks[0].next, half.blocks[0].end], [2.0, 2.0]);
        assert!(half.ends.is_empty());
        let last = clock.tick(2.0);
        assert_eq!(last.ends, [(RUN | 1, 1)]);
        assert!(last.blocks.iter().all(|block| block.ids.is_empty() && block.parts.is_empty()));
        assert!(clock.send(&[super::super::STOP, 0, first.place, ALL], 400).is_none(), "a place ends with its runs");
        let again = clock.ask(&fade(3.0, NEW, 0, 3, 0, 0.0, 1.0));
        assert_eq!(again.place as u32, first.place as u32);
        assert_ne!(again.place, first.place);
    }

    #[test]
    fn a_still_layer_is_not_answered_and_needs_no_step() {
        let mut clock = Clock(0);
        let held = clock.ask(&fade(0.0, NEW, 0, 1, STAYS | FILLS_AFTER, 0.0, 0.5));
        let end = clock.tick(1.0);
        assert_eq!((end.blocks[0].parts.clone(), end.blocks[0].flags), (vec![(0, 0, RUN | 1, vec![0.5])], 0));
        assert_eq!(end.next, f64::INFINITY);
        assert!(clock.tick(2.0).blocks.is_empty());
        let mut late = head(2.0, held.place, RUN | 1, 2, IS_CURVE, "opacity");
        late.extend([2, 0, 0, 0, 1f64.to_bits(), 1 << 8]);
        late.extend(bits(&[0.0, 0.0, 0.0, 0.0, 1.0, 5.0]));
        let late = clock.ask(&late);
        assert_eq!((late.next, late.blocks[0].next, late.blocks[0].ids.clone()), (7.0, 7.0, vec![RUN | 2]));
        assert!(clock.tick(6.0).blocks.is_empty());
        assert_eq!(clock.tick(7.5).blocks[0].parts[0].3, [0.5]);
    }

    #[test]
    fn a_replaced_run_ends_unfinished_and_the_next_starts_from_what_is_shown() {
        let mut clock = Clock(0);
        let grow = |clock: &mut Clock, now: f64, place, replaced, key, to: f64, flags| {
            let mut words = head(now, place, replaced, key, IS_CURVE | HAS_MODEL | COMPLETES | flags, "transform.scale");
            words.push(5);
            words.extend(bits(Matrix::IDENTITY.0.as_slice()));
            words.extend([1, 0, to.to_bits(), 1 << 8]);
            words.extend(bits(&LINEAR));
            clock.ask(&words)
        };
        let first = grow(&mut clock, 0.0, NEW, 0, 1, 3.0, FROM_SHOWN);
        assert_eq!(first.blocks[0].parts[0].3[0], 1.0);
        let place = first.place;
        let second = grow(&mut clock, 0.0, place, RUN | 1, 2, 2.0, FROM_SHOWN);
        assert_eq!(second.ends, [(RUN | 1, 0)]);
        assert_eq!(clock.tick(0.5).blocks[0].parts[0].3[0], 1.5);
        let mut words = head(0.5, place, RUN | 2, 3, IS_CURVE | HAS_MODEL | FROM_SHOWN, "transform.scale");
        words.push(5);
        words.extend(bits(Matrix::IDENTITY.0.as_slice()));
        words.extend([1, 0, 1f64.to_bits(), 1 << 8]);
        words.extend(bits(&LINEAR));
        assert_eq!(clock.ask(&words).blocks[0].parts[0].3[0], 1.5);
        let mut turned = vec![super::super::TURN, place];
        turned.extend(bits(&[2.0, 0.0, 0.0, 2.0, 7.0, 8.0]));
        let parts = &clock.ask(&turned).blocks[0].parts[0].3;
        assert_eq!([parts[0], parts[12], parts[13]], [1.5, 7.0, 8.0]);
    }

    #[test]
    fn covered_runs_are_told_apart() {
        let mut clock = Clock(0);
        let place = clock.ask(&fade(0.0, NEW, 0, 1, 0, 0.2, 0.2)).place;
        let covered = clock.ask(&[super::super::STOP, 0, place, COVER]);
        assert_eq!(covered.blocks[0].parts, [(WITH_COVERED, 0, RUN | 1, vec![0.2])]);
        let both = clock.ask(&fade(0.0, place, 0, 2, ADDITIVE, 0.1, 0.1));
        assert_eq!(both.blocks[0].parts[0], (0, u64::from(u32::MAX), RUN | 2, vec![0.1]));
        assert_eq!(both.blocks[0].parts[1].0, WITH_COVERED);
        let rest = clock.ask(&[super::super::STOP, 0, place, UNATTENDED]);
        assert!(rest.blocks[0].ids.is_empty());
    }

    #[test]
    fn a_window_reads_the_runs_it_draws_and_gives_their_place_back() {
        let mut clock = Clock(0);
        let started = clock.ask(&slide(1.0, NEW, 1, [40.0, 20.0]));
        assert_eq!(started.blocks[0].tracks, [(RUN | 1, 0), (RUN | 1, 1)]);
        assert!(crate::window_track(clock.0, RUN | 1, 0, 1).is_none(), "both axes are drawn or none");
        let track = crate::window_track(clock.0, RUN | 1, 1, 2).unwrap();
        assert_eq!((track.start, track.value(1.5)), (1.0, 10.0));
        let motion = loom_render::presentation::Motion::to(11.0, 20.0, 3.0, 0.0, 1.0).unwrap();
        crate::continue_window_track(clock.0, RUN | 1, 1, track.start, 10.0, 0.0, motion);
        let half = clock.tick(1.5);
        assert_eq!(half.blocks[0].parts[0].3, [20.0, motion.sample(11.5).position]);
        let fade = clock.ask(&fade(1.5, started.place, 0, 2, 0, 0.0, 1.0));
        assert!(fade.blocks[0].tracks.is_empty(), "one motion the window can't draw keeps the page drawing");
    }

    #[test]
    fn keyframes_answer_their_whole_pose_until_they_end_or_are_cut() {
        let mut clock = Clock(0);
        let frames = |key: u64, repeats: f64| {
            let mut words = vec![super::super::FRAMES, 0, RUN | key];
            words.extend(bits(&[0.5, 2.0, 0.0, repeats, 1.0, 0.5, 100.0, 80.0]));
            words.push(0);
            for index in 0..POSE_WIDTH {
                let values: &[f64] = match index {
                    0 => &[0.0, 8.0, 0.0],
                    4 => &[0.0, 1.0],
                    8 => &[40.0, 20.0],
                    _ => &[],
                };
                words.push(values.len() as u64);
                words.extend(bits(values));
                if !values.is_empty() {
                    words.extend([0, 1]);
                    words.extend(bits(&[0.0, 0.0, 1.0, 1.0]));
                }
            }
            words
        };
        let pose = |reply: &Reply| reply.blocks[0].parts[0].3.clone();
        let first = clock.ask(&frames(1, 0.0));
        assert_eq!((first.next, first.blocks[0].flags), (f64::NEG_INFINITY, IS_RUNNING));
        assert_eq!(pose(&first)[..5], [0.0, 0.0, 1.0, 1.0, 0.0]);
        assert!(pose(&first)[5].is_nan());
        let half = clock.tick(1.5);
        assert_eq!((pose(&half)[0], pose(&half)[4]), (8.0, 0.25));
        assert_eq!(pose(&half)[6..], [35.0, 0.0, 30.0, 80.0, 0.0]);
        let last = clock.tick(2.5);
        assert_eq!((last.ends.as_slice(), last.blocks[0].ids.len()), ([(RUN | 1, 1)].as_slice(), 0));
        assert_eq!((pose(&last)[0], pose(&last)[4]), (0.0, 0.5));
        let endless = clock.ask(&frames(2, f64::INFINITY));
        let place = endless.place;
        assert_eq!(pose(&clock.tick(1001.5))[0], 8.0);
        let cut = clock.ask(&[super::super::STOP, 1001.5f64.to_bits(), place, ALL]);
        assert_eq!((cut.ends.as_slice(), cut.blocks[0].ids.len()), ([(RUN | 2, 0)].as_slice(), 0));
        let room = 3 + 2 + 9 + POSE_WIDTH;
        assert!(clock.send(&frames(3, 0.0), room - 1).is_none());
        assert!(clock.send(&frames(3, 0.0), room).is_some());
        assert!(clock.send(&[super::super::COMMIT, 2000f64.to_bits(), 0], room).is_some());
    }

    #[test]
    fn a_short_answer_or_a_broken_order_changes_nothing() {
        let mut clock = Clock(0);
        let place = clock.ask(&fade(0.0, NEW, 0, 1, COMPLETES, 0.0, 1.0)).place;
        let tick = [super::super::COMMIT, 2f64.to_bits(), 0];
        assert!(clock.send(&tick, 3 + 2 + 4 + 43 - 1).is_none());
        let more = fade(0.0, place, 0, 2, 0, 0.0, 1.0);
        assert!(clock.send(&more, 3 + 2 + 4 + 43).is_none());
        for end in 1..more.len() {
            assert!(clock.send(&more[..end], 400).is_none(), "{end}");
        }
        let mut endless = head(0.0, place, 0, 3, 0, "locations");
        endless.extend([1, 6, u64::MAX]);
        assert!(clock.send(&endless, 400).is_none());
        let words = clock.send(&tick, 3 + 2 + 4 + 43).unwrap();
        assert_eq!(&words[2..5], &[1, RUN | 1, 1]);
    }
}
