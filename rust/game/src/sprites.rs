use crate::{
    Frame, atlas,
    number::{max, min},
};
use loom_strings::equal;
use std::sync::Arc;

pub const MIN_HOLD: f64 = 0.001;
pub const MAX_HOLD: f64 = 3600.0;
pub const MAX_CLIPS: usize = 64;
pub const MAX_FRAMES_PER_CLIP: usize = 256;
pub const MAX_EVENTS_PER_CLIP: usize = 32;
const MAX_FRAMES_PER_ORIGIN: u32 = 65_536;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteEvent {
    pub frame: i32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpriteClip {
    pub name: String,
    pub frames: Vec<i32>,
    pub fps: f32,
    pub holds: Arc<[f64]>,
    pub repeats: bool,
    pub next: Option<String>,
    pub events: Vec<SpriteEvent>,
}

impl SpriteClip {
    pub fn new(name: &str, frames: &[i32], fps: f32) -> Self {
        Self {
            name: name.into(),
            frames: if frames.is_empty() { vec![0] } else { frames.to_vec() },
            fps: if fps.is_finite() { max(0.0, min(240.0, fps)) } else { 10.0 },
            holds: Arc::default(),
            repeats: true,
            next: None,
            events: Vec::new(),
        }
    }

    pub fn with_holds(mut self, holds: &[f64]) -> Self {
        let fits = holds.len() == self.frames.len() && holds.iter().all(|hold| hold.is_finite() && *hold > 0.0);
        let kept = if fits { holds } else { &[] };
        self.holds = kept.iter().map(|&hold| hold.clamp(MIN_HOLD, MAX_HOLD)).collect();
        self
    }

    pub fn is_animated(&self) -> bool {
        !self.holds.is_empty() || self.fps > 0.0
    }

    pub fn hold(&self, index: usize) -> f64 {
        let even = || if self.fps > 0.0 { 1.0 / f64::from(self.fps) } else { 0.0 };
        self.holds.get(index).copied().unwrap_or_else(even)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpriteSheet {
    pub image: String,
    pub frame_width: i64,
    pub frame_height: i64,
    pub columns: i64,
    pub margin: i64,
    pub spacing: i64,
    pub clips: Vec<SpriteClip>,
}

impl SpriteSheet {
    pub fn new(image: &str, [frame_width, frame_height]: [i64; 2], columns: i64, mut clips: Vec<SpriteClip>) -> Self {
        clips.truncate(MAX_CLIPS);
        Self {
            image: image.into(),
            frame_width: frame_width.max(1),
            frame_height: frame_height.max(1),
            columns: columns.max(1),
            margin: 0,
            spacing: 0,
            clips,
        }
    }

    pub fn with_gaps(mut self, margin: i64, spacing: i64) -> Self {
        (self.margin, self.spacing) = (margin.max(0), spacing.max(0));
        self
    }

    pub fn clip_index(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|clip| equal(&clip.name, name))
    }

    pub fn source_rect(&self, frame: i32) -> Frame {
        let size = [self.frame_width, self.frame_height];
        atlas::frame(frame.max(0).into(), self.columns, size, self.margin, self.spacing).unwrap_or_default()
    }

    fn clip(&self, clip: i64) -> Option<&SpriteClip> {
        self.clips.get(usize::try_from(clip).ok()?)
    }
}

#[derive(Clone, Debug, Default)]
struct HoldTime {
    seconds: f64,
    correction: f64,
}

impl HoldTime {
    fn add(&mut self, hold: f64) {
        let sum = self.seconds + hold;
        self.correction += if self.seconds >= hold { (self.seconds - sum) + hold } else { (hold - sum) + self.seconds };
        self.seconds = sum;
    }

    fn boundary(&self) -> f64 {
        self.seconds + self.correction
    }
}

#[derive(Clone, Debug)]
struct FrameClock {
    seconds: f64,
    error: f64,
    frame_start: f64,
    frame_end: HoldTime,
    frames: u32,
    clip_start: f64,
    rate: f32,
    holds: Arc<[f64]>,
}

impl FrameClock {
    fn start(clip: &SpriteClip, index: usize, seconds: f64) -> Self {
        let frame_end = clip.hold(index);
        let frame_start = if frame_end.is_finite() { 0.0 } else { f64::NAN };
        let frame_end = HoldTime { seconds: frame_end, correction: 0.0 };
        Self { seconds, error: 0.0, frame_start, frame_end, frames: 0, clip_start: 0.0, rate: clip.fps, holds: clip.holds.clone() }
    }

    fn matches(&self, clip: &SpriteClip) -> bool {
        self.rate == clip.fps && (Arc::ptr_eq(&self.holds, &clip.holds) || self.holds == clip.holds)
    }

    fn add(&mut self, dt: f64) {
        let increment = dt - self.error;
        let sum = self.seconds + increment;
        self.error = (sum - self.seconds) - increment;
        self.seconds = sum;
    }

    fn enter(&mut self, clip: &SpriteClip, index: usize) {
        self.frame_start = self.frame_end.boundary();
        if clip.holds.is_empty() {
            self.frame_end = HoldTime {
                seconds: self.clip_start + f64::from(self.frames + 1) / f64::from(clip.fps),
                correction: 0.0,
            };
        } else {
            self.frame_end.add(clip.hold(index));
        }
    }
}

#[derive(Clone, Debug)]
pub struct SpriteAnimator {
    pub speed: f32,
    clip: i64,
    index: usize,
    time: f64,
    finished: bool,
    clock: Option<FrameClock>,
}

impl PartialEq for SpriteAnimator {
    fn eq(&self, other: &Self) -> bool {
        (self.clip, self.index, self.finished) == (other.clip, other.index, other.finished)
            && (self.time, self.speed) == (other.time, other.speed)
    }
}

impl Default for SpriteAnimator {
    fn default() -> Self {
        Self::new(0)
    }
}

impl SpriteAnimator {
    pub fn new(clip: i64) -> Self {
        Self { speed: 1.0, clip, index: 0, time: 0.0, finished: false, clock: None }
    }

    pub fn clip(&self) -> i64 {
        self.clip
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn frame(&self, sheet: &SpriteSheet) -> i32 {
        let frames = sheet.clip(self.clip).map_or(&[][..], |clip| &clip.frames);
        frames.get(self.index).or(frames.last()).copied().unwrap_or(0)
    }

    pub fn play(&mut self, clip: i64, restart: bool) {
        if restart || clip != self.clip {
            *self = Self { speed: self.speed, ..Self::new(clip) };
        }
    }

    pub fn seek(&mut self, seconds: f64, sheet: &SpriteSheet) {
        let Some(clip) = sheet.clip(self.clip).filter(|clip| clip.is_animated() && !clip.frames.is_empty()) else {
            return;
        };
        if !seconds.is_finite() {
            return;
        }
        let seconds = max(0.0, seconds);
        self.clock = None;
        if !clip.holds.is_empty() {
            self.seek_holds(seconds, clip);
            return;
        }
        let (rate, count) = (f64::from(clip.fps), clip.frames.len());
        let nearest = (seconds * rate).round();
        let raw = if seconds < nearest / rate { nearest - 1.0 } else { nearest };
        let last = (count - 1) as f64;
        let exact = raw.abs() < i64::MAX as f64;
        self.index = if !clip.repeats {
            min(last, raw) as usize
        } else if exact {
            (raw as i64 % count as i64) as usize
        } else {
            min(last, (seconds % (count as f64 / rate) * rate).floor()) as usize
        };
        self.time = if exact { min(1.0 / rate, max(0.0, seconds - raw / rate)) } else { seconds % (1.0 / rate) };
        self.finished = !clip.repeats && raw >= count as f64;
    }

    fn seek_holds(&mut self, seconds: f64, clip: &SpriteClip) {
        let mut total = HoldTime::default();
        for &hold in clip.holds.iter() {
            total.add(hold);
        }
        let last = clip.holds.len() - 1;
        let time = if clip.repeats { seconds % total.boundary() } else { seconds };
        if time.next_up() >= total.boundary() {
            self.index = if clip.repeats { 0 } else { last };
            self.time = 0.0;
            self.finished = !clip.repeats;
            return;
        }
        let mut end = HoldTime::default();
        let mut start = 0.0;
        self.index = 0;
        for &hold in clip.holds.iter().take(last) {
            end.add(hold);
            if time.next_up() < end.boundary() {
                break;
            }
            start = end.seconds;
            self.index += 1;
        }
        self.time = max(0.0, time - start);
        self.finished = false;
    }

    pub fn advance(
        &mut self,
        dt: f64,
        sheet: &SpriteSheet,
        mut event: impl FnMut(i64, &str),
        mut ended: impl FnMut(i64),
    ) -> bool {
        let Some(mut clip) = sheet.clip(self.clip) else { return false };
        let elapsed = dt * f64::from(max(0.0, self.speed));
        let runs = dt > 0.0 && dt.is_finite() && !self.finished;
        if !runs || elapsed <= 0.0 || !elapsed.is_finite() || !(self.time + elapsed).is_finite() {
            return false;
        }
        if !clip.is_animated() || clip.frames.is_empty() {
            self.time += elapsed;
            self.clock = None;
            return false;
        }
        let before = (self.clip, self.index);
        let fits = |clock: &&mut FrameClock| clock.matches(clip) && clock.frames < MAX_FRAMES_PER_ORIGIN;
        let clock = match self.clock.as_mut().filter(fits) {
            Some(clock) => clock,
            None => self.clock.insert(FrameClock::start(clip, self.index, self.time)),
        };
        clock.add(elapsed);
        self.time = max(0.0, clock.seconds - clock.frame_start);
        for _ in 0..2 * MAX_FRAMES_PER_CLIP {
            if !clip.is_animated() || clip.frames.is_empty() {
                self.clock = None;
                return before != (self.clip, self.index);
            }
            let end = clock.frame_end.boundary();
            if clock.seconds.next_up() < end || end.is_nan() {
                break;
            }
            clock.frames += 1;
            self.time = max(0.0, clock.seconds - end);
            if self.index + 1 < clip.frames.len() {
                self.index += 1;
            } else if clip.repeats {
                self.index = 0;
            } else {
                ended(self.clip);
                let next = clip.next.as_ref().and_then(|name| sheet.clip_index(name));
                let Some(next) = next.filter(|&next| next as i64 != self.clip) else {
                    self.finished = true;
                    self.time = 0.0;
                    break;
                };
                clip = &sheet.clips[next];
                self.clip = next as i64;
                self.index = 0;
                clock.frames = 0;
                clock.clip_start = end;
                clock.rate = clip.fps;
                clock.holds = clip.holds.clone();
            }
            if clip.is_animated() {
                clock.enter(clip, self.index);
            }
            fire(clip, self.clip, self.index, &mut event);
        }
        if self.time == 0.0 {
            self.clock = None;
        }
        before != (self.clip, self.index)
    }

    pub fn start(&self, sheet: &SpriteSheet, mut event: impl FnMut(i64, &str)) {
        if let Some(clip) = sheet.clip(self.clip).filter(|_| self.index == 0 && self.time == 0.0) {
            fire(clip, self.clip, 0, &mut event);
        }
    }
}

fn fire(clip: &SpriteClip, number: i64, index: usize, event: &mut impl FnMut(i64, &str)) {
    for found in clip.events.iter().filter(|event| i64::from(event.frame) == index as i64) {
        event(number, &found.name);
    }
}
