pub use super::playback::Playback;
pub use super::values::{Part, Value, key_path};
use crate::{Curve, CurveKind, Point, Rect, Segments, Size, TimingCurve};

enum Sampling {
    Curve(Curve),
    Keyframes(Segments, Option<TimingCurve>),
}

fn playable(curve: Curve) -> bool {
    if curve.delay < 0.0 || !(curve.delay + curve.duration).is_finite() {
        return false;
    }
    match curve.kind {
        CurveKind::Preset(_) => true,
        CurveKind::Bezier([x1, y1, x2, y2]) => {
            (0.0..=1.0).contains(&x1) && y1.is_finite() && (0.0..=1.0).contains(&x2) && y2.is_finite()
        }
        CurveKind::Spring { mass, stiffness, damping, spring_duration } => {
            [mass, stiffness, damping, spring_duration].into_iter().all(f64::is_finite)
                && mass > 0.0
                && stiffness > 0.0
                && damping >= 0.0
                && spring_duration >= 0.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    pub kind: u8,
    pub axis: u8,
    pub from: f64,
    pub to: f64,
}

pub struct Run {
    property: Box<str>,
    part: Part,
    values: Vec<Value>,
    sampling: Sampling,
    pub playback: Playback,
    pub additive: bool,
    pub removes: bool,
    pub completion: Option<u64>,
    pub follows_window: bool,
    pub held: [Option<f64>; 2],
}

impl Run {
    fn new(path: &str, values: Vec<Value>, playback: Playback, sampling: Sampling) -> Self {
        let (property, part) = key_path(path);
        Self {
            property: property.into(),
            part,
            values,
            sampling,
            playback,
            additive: false,
            removes: true,
            completion: None,
            follows_window: false,
            held: [None; 2],
        }
    }

    pub fn window(&self, now: f64) -> Option<(Curve, [Option<Channel>; 2])> {
        let (Sampling::Curve(curve), [from, to]) = (&self.sampling, self.values.as_slice()) else { return None };
        if !self.follows_window || self.playback.duration <= 0.0 || now >= self.playback.begin + self.playback.duration {
            return None;
        }
        let channel = |kind, axis, from, to| (from != to).then_some(Channel { kind, axis, from, to });
        let channels = match (&*self.property, self.part, self.additive, from, to) {
            ("position", Part::Whole, true, Value::Point(a), Value::Point(b)) => {
                let (x, y) = (channel(0, 0, a.x, b.x), channel(1, 1, a.y, b.y));
                if x.is_none() && a.x != 0.0 || y.is_none() && a.y != 0.0 {
                    return None;
                }
                [x, y]
            }
            ("transform", Part::Scale, false, &Value::Number(a), &Value::Number(b)) if a > 0.0 && b > 0.0 => {
                [channel(5, 0, a, b), None]
            }
            ("opacity", Part::Whole, false, &Value::Number(a), &Value::Number(b)) => [channel(2, 2, a, b), None],
            ("cornerRadius", Part::Whole, false, &Value::Number(a), &Value::Number(b)) => [channel(6, 0, a, b), None],
            _ => return None,
        };
        channels.iter().any(Option::is_some).then_some((*curve, channels))
    }

    pub fn curve(path: &str, from: Value, to: Value, curve: Curve, now: f64) -> Self {
        let duration = if playable(curve) { curve.playing_duration().max(0.0) } else { f64::NAN };
        let mut playback = Playback::new(now + curve.delay, duration);
        playback.fills_before = true;
        let played = Curve::new(curve.kind, duration, 0.0);
        Self::new(path, vec![from, to], playback, Sampling::Curve(played))
    }

    pub fn keyframes(
        path: &str,
        values: Vec<Value>,
        playback: Playback,
        segments: Segments,
        whole: Option<TimingCurve>,
    ) -> Self {
        Self::new(path, values, playback, Sampling::Keyframes(segments, whole))
    }

    pub fn path(&self) -> (&str, Part) {
        (&self.property, self.part)
    }

    pub fn starts(&mut self, from: Value) {
        if let Some(first) = self.values.first_mut() {
            *first = from;
        }
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }

    pub fn value_at(&self, now: f64) -> Option<Value> {
        let (from, to, fraction) = self.playback.sample(now, self.values.len(), |part| match &self.sampling {
            Sampling::Curve(curve) => Some((0, 1, curve.progress(part * curve.duration))),
            Sampling::Keyframes(segments, whole) => {
                let sample = segments.sample(whole.map_or(part, |curve| curve.value(part)))?;
                Some((sample.from, sample.to, sample.fraction))
            }
        })?;
        let mut value =
            if from == to { self.values[from].clone() } else { self.values[from].mixed(&self.values[to], fraction) };
        match (&mut value, self.held) {
            (Value::Number(shown), [Some(held), _]) => *shown = held,
            (Value::Point(shown), [x, y]) => (shown.x, shown.y) = (x.unwrap_or(shown.x), y.unwrap_or(shown.y)),
            _ => {}
        }
        Some(value)
    }

    fn finish(&mut self, finished: bool, out: &mut Vec<(u64, bool)>) {
        if let Some(token) = self.completion.take() {
            out.push((token, finished));
        }
    }
}

pub struct Shown<K> {
    pub value: Value,
    pub over_model: u32,
    pub key: K,
}

fn resting(property: &str, value: &Value) -> Value {
    match (property, value) {
        ("bounds", _) | (_, Value::Rect(_)) => Value::Rect(Rect::new(0.0, 0.0, 0.0, 0.0)),
        ("position" | "startPoint" | "endPoint", _) | (_, Value::Point(_)) => Value::Point(Point { x: 0.0, y: 0.0 }),
        (_, Value::Size(_)) => Value::Size(Size { width: 0.0, height: 0.0 }),
        (_, Value::Color(_)) => Value::Color([0.0; 4]),
        (_, Value::Numbers(values)) => Value::Numbers(vec![0.0; values.len()]),
        (_, Value::Colors(values)) => Value::Colors(vec![[0.0; 4]; values.len()]),
        _ => Value::Number(0.0),
    }
}

struct Entry<K> {
    key: K,
    run: Run,
    covered: bool,
}

#[derive(Default)]
pub struct Runs<K> {
    entries: Vec<Entry<K>>,
}

impl<K: Copy + Eq> Runs<K> {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn run_mut(&mut self, key: K) -> Option<&mut Run> {
        self.entries.iter_mut().find(|entry| entry.key == key).map(|entry| &mut entry.run)
    }

    pub fn entries(&self) -> impl Iterator<Item = (K, &Run, bool)> {
        self.entries.iter().map(|entry| (entry.key, &entry.run, entry.covered))
    }

    pub fn keys(&self) -> impl Iterator<Item = K> {
        self.entries.iter().map(|entry| entry.key)
    }

    pub fn unattended_keys(&self) -> impl Iterator<Item = K> {
        self.entries
            .iter()
            .filter(|entry| {
                let run = &entry.run;
                run.removes && run.completion.is_none() && !run.playback.repeats
            })
            .map(|entry| entry.key)
    }

    pub fn add(&mut self, key: K, mut run: Run, now: f64, out: &mut Vec<(u64, bool)>) {
        self.remove(key, out);
        if !run.playback.is_playable() || !run.values.iter().all(Value::is_finite) {
            run.finish(false, out);
            return;
        }
        self.entries.push(Entry { key, run, covered: false });
        self.advance(now, out);
    }

    pub fn remove(&mut self, key: K, out: &mut Vec<(u64, bool)>) {
        if let Some(index) = self.entries.iter().position(|entry| entry.key == key) {
            self.entries.remove(index).run.finish(false, out);
        }
    }

    pub fn remove_all(&mut self, out: &mut Vec<(u64, bool)>) {
        for mut entry in self.entries.drain(..) {
            entry.run.finish(false, out);
        }
    }

    pub fn cover(&mut self) {
        for entry in &mut self.entries {
            entry.covered = true;
        }
    }

    pub fn advance(&mut self, now: f64, out: &mut Vec<(u64, bool)>) {
        self.entries.retain_mut(|entry| {
            let remove = entry.run.removes && entry.run.playback.has_ended(now);
            if remove {
                entry.run.finish(true, out);
            }
            !remove
        });
        for entry in &mut self.entries {
            if entry.run.completion.is_some() && entry.run.playback.has_ended(now) {
                entry.run.finish(true, out);
            }
        }
    }

    pub fn transition_end(&self) -> Option<f64> {
        self.entries.iter().filter_map(|entry| entry.run.playback.transition_end()).reduce(f64::max)
    }

    pub fn next_event(&self, now: f64) -> Option<f64> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let run = &entry.run;
                run.playback.next_event(now, run.values.len(), run.completion.is_some())
            })
            .reduce(f64::min)
    }

    pub fn is_running(&self, now: f64) -> bool {
        self.entries.iter().any(|entry| entry.run.playback.is_running(now, entry.run.values.len()))
    }

    pub fn value(&self, property: &str, now: f64, model: &Value, uncovered: bool) -> Option<Value> {
        let mut shown = None;
        for entry in &self.entries {
            let run = &entry.run;
            if run.property.as_ref() == property
                && !(uncovered && entry.covered)
                && let Some(value) = run.value_at(now)
            {
                shown = Some(value.applied(shown.as_ref().unwrap_or(model), run.part, run.additive));
            }
        }
        shown
    }

    pub fn shown(&self, property: &str, now: f64, model: Option<&Value>, uncovered: bool) -> Option<Shown<K>> {
        let mut shown: Option<Shown<K>> = None;
        for entry in &self.entries {
            let run = &entry.run;
            if &*run.property != property || uncovered && entry.covered {
                continue;
            }
            let Some(value) = run.value_at(now) else { continue };
            let (under, mut over_model) = match (shown, model) {
                (Some(shown), _) => (shown.value, shown.over_model),
                (None, Some(model)) => (model.clone(), 0),
                (None, None) => (resting(property, &value), u32::MAX),
            };
            if !run.additive {
                over_model &= !run.part.covered(&under, &value);
            }
            shown = Some(Shown { value: value.applied(&under, run.part, run.additive), over_model, key: entry.key });
        }
        shown
    }
}
