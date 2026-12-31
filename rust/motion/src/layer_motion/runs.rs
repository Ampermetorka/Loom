//! Ordered animations of a single layer. Completion tokens are returned to the
//! caller after the state change, so callbacks can safely install another run.

pub use super::playback::Playback;
pub use super::values::{Part, Value, key_path};
use crate::{Curve, CurveKind, Segments, TimingCurve};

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

pub struct Run {
    property: Box<str>,
    part: Part,
    values: Vec<Value>,
    sampling: Sampling,
    pub playback: Playback,
    pub additive: bool,
    pub removes: bool,
    pub completion: Option<u64>,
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
        }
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
        if from == to {
            Some(self.values[from].clone())
        } else {
            Some(self.values[from].mixed(&self.values[to], fraction))
        }
    }

    fn finish(&mut self, finished: bool, out: &mut Vec<(u64, bool)>) {
        if let Some(token) = self.completion.take() {
            out.push((token, finished));
        }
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
    pub fn entries(&self) -> impl Iterator<Item = (K, &Run, bool)> {
        self.entries.iter().map(|entry| (entry.key, &entry.run, entry.covered))
    }

    pub fn retain(&mut self, keep: impl Fn(K) -> bool, out: &mut Vec<(u64, bool)>) {
        self.entries.retain_mut(|entry| {
            let remains = keep(entry.key);
            if !remains {
                entry.run.finish(false, out);
            }
            remains
        });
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
        // Removed entries report before retained fills, in insertion order within each group.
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

    pub fn last(&self, property: &str, now: f64) -> Option<Value> {
        self.entries
            .iter()
            .rev()
            .filter(|entry| entry.run.property.as_ref() == property)
            .find_map(|entry| entry.run.value_at(now))
    }
}
