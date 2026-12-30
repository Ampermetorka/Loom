//! What is left of a row's motion once no finger holds it, worked out at once for a host that plays it by itself.

use super::{Loop, LoopPart, finite::Tracks};
use loom_motion::{
    ButtonFrame, SwipeLayout, SwipeMotion,
    swipe_scene::{FRAME_RATE, HORIZON},
};

#[derive(Clone)]
pub(super) struct Shape {
    pub offset: f64,
    pub surface: f64,
    pub distance: f64,
    pub buttons: Vec<ButtonFrame>,
}

impl Shape {
    pub fn of(layout: &SwipeLayout, motion: &SwipeMotion) -> Self {
        let header = layout.header(motion);
        Self {
            offset: header.offset,
            surface: header.surface_opacity,
            distance: header.distance,
            buttons: (0..layout.buttons.len()).map(|i| layout.button_frame(motion, i, header.distance)).collect(),
        }
    }
}

pub(super) struct Settle {
    changes: u64,
    start: f64,
    end: f64,
    frames: Vec<Shape>,
}

impl Settle {
    pub fn plan(layout: &SwipeLayout, motion: &SwipeMotion, changes: u64, start: f64) -> (Self, SwipeMotion) {
        let mut motion = motion.clone();
        let mut frames = vec![Shape::of(layout, &motion)];
        while !motion.is_at_rest() && frames.len() <= HORIZON {
            motion.advance(1. / FRAME_RATE);
            frames.push(Shape::of(layout, &motion));
        }
        let end = start + (frames.len() - 1).max(1) as f64 / FRAME_RATE;
        (Self { changes, start, end, frames }, motion)
    }

    pub fn is_current(&self, changes: u64, now: f64) -> bool {
        self.changes == changes && now < self.end
    }

    pub fn end(&self) -> f64 {
        self.end
    }

    /// When the rest of the motion starts, how long it takes, and how far from its end the row is on the way.
    pub fn offsets(&self) -> (f64, f64, Vec<f64>) {
        let end = self.rest().offset;
        (self.start, self.end - self.start, self.frames.iter().map(|shape| shape.offset - end).collect())
    }

    pub fn rest(&self) -> &Shape {
        &self.frames[self.frames.len() - 1]
    }

    pub fn ever(&self, test: impl Fn(&Shape) -> bool) -> bool {
        self.frames.iter().any(test)
    }

    fn varies<const N: usize>(&self, value: &impl Fn(&Shape) -> [f64; N]) -> bool {
        let rest = value(self.rest());
        self.frames.iter().any(|shape| value(shape).iter().zip(rest).any(|(a, b)| (a - b).abs() > 1e-3))
    }

    fn between<const N: usize>(&self, time: f64, value: &impl Fn(&Shape) -> [f64; N]) -> [f64; N] {
        let at = time * FRAME_RATE;
        let low = (at.max(0.) as usize).min(self.frames.len() - 1);
        let high = (low + 1).min(self.frames.len() - 1);
        let (a, b, part) = (value(&self.frames[low]), value(&self.frames[high]), (at - low as f64).clamp(0., 1.));
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
    }

    /// A track for the value, unless it stays where it rests.
    fn add<const N: usize>(&self, tracks: &mut Tracks, path: u8, scale: f64, value: impl Fn(&Shape) -> [f64; N]) {
        if self.varies(&value) {
            tracks.sample(path, self.start, self.end - self.start, scale, |time| self.between(time, &value));
        }
    }

    pub fn play(&self, part: LoopPart, fill: impl FnOnce(&mut Track<'_>)) -> Option<Loop> {
        let mut track = Track { settle: self, tracks: Tracks::default() };
        fill(&mut track);
        (!track.tracks.rows.is_empty()).then(|| track.tracks.play(part))
    }

    /// The bounds and the position of a layer that cuts its content to a rectangle.
    pub fn cut(&self, rect: impl Fn(&Shape) -> [f64; 4]) -> Option<Loop> {
        if !self.varies(&rect) {
            return None;
        }
        let duration = self.end - self.start;
        let mut keys = Tracks::default();
        keys.sample(0, self.start, duration, 1., |time| self.between(time, &rect));
        let mut tracks = Tracks { end: keys.end, ..Tracks::default() };
        for (path, values) in [(20, 4), (21, 2)] {
            tracks.rows.push([7., path.into(), (keys.rows.len() - 1) as f64, self.start, duration, 0., 1.]);
            for key in &keys.rows[1..] {
                tracks.rows.push([8., key[1], 1., 0., 0., 1., 1.]);
                let mut row = [0.; 7];
                row[1..=values].copy_from_slice(&key[2..2 + values]);
                tracks.rows.push(row);
            }
        }
        Some(tracks.play(LoopPart::Mask))
    }
}

pub(super) struct Track<'a> {
    settle: &'a Settle,
    tracks: Tracks,
}

impl Track<'_> {
    pub fn add<const N: usize>(&mut self, path: u8, scale: f64, value: impl Fn(&Shape) -> [f64; N]) {
        self.settle.add(&mut self.tracks, path, scale, value);
    }
}
