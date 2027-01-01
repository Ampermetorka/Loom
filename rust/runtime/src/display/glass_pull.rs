use super::finite::Tracks;
use super::motion::{Blended, FRAME};
use super::{Affine, Loop, LoopPart};
use crate::controls::{Point, tab_feedback::{Spring, Stretch}};
use loom_motion::SpringStep;
use std::collections::HashMap;

const REST: [f64; 4] = [1., 1., 0., 0.];
const UNSEEN_WAY: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassPull {
    glass: u32,
    size: [f64; 2],
    start: Option<Point>,
    from: [f64; 4],
    to: [f64; 4],
    spring: Spring,
    speed: [f64; 4],
    began: f64,
    length: f64,
}

impl GlassPull {
    pub(super) fn new(glass: u32, size: [f64; 2]) -> Self {
        Self { glass, size, start: None, from: REST, to: REST, spring: Spring::Lift, speed: [0.; 4], began: 0., length: 0. }
    }

    pub fn moves(&self, now: f64) -> bool {
        now - self.began < self.length
    }

    pub fn pressed(&self) -> ([f64; 4], f64) {
        let motion = if self.length == 0. { 0. } else if self.spring == Spring::Lift { 2. } else { 3. };
        (self.to, motion)
    }

    pub(super) fn turn_around(&self, [x, y]: [f64; 2]) -> Affine {
        let [across, down, right, below] = self.to;
        Affine::moved(-x, -y).then(Affine::scaled(across, down)).then(Affine::moved(x + right, y + below))
    }

    pub(super) fn tracks(&self, now: f64, extent: f64) -> Option<Loop> {
        let (start, length) = (self.began, self.length);
        self.moves(now).then(|| {
            let mut tracks = Tracks::default();
            for (part, (path, scale)) in [(2, extent), (3, extent), (5, 1.), (6, 1.)].into_iter().enumerate() {
                tracks.scalar(path, start, length, scale, |t| if t < length { self.sample(t)[part] } else { self.to[part] });
            }
            tracks.play(LoopPart::Turn)
        })
    }

    pub(super) fn releasing(&self, now: f64) -> bool {
        self.to == REST && self.moves(now)
    }

    fn step(&self, time: f64) -> SpringStep {
        let (mass, stiffness, damping) = self.spring.parameters();
        loom_motion::Spring {
            response: std::f64::consts::TAU * (mass / stiffness).sqrt(),
            damping: damping / (2. * (mass * stiffness).sqrt()),
        }.step(time)
    }

    fn sample(&self, elapsed: f64) -> [f64; 4] {
        if self.speed == [0.; 4] {
            return self.from.blended(self.to, self.spring.curve().progress(elapsed));
        }
        let step = self.step(elapsed);
        std::array::from_fn(|i| self.to[i] + step.apply(self.from[i] - self.to[i], self.speed[i]).0)
    }

    pub fn pose(&self, now: f64) -> [f64; 4] {
        if self.moves(now) { self.sample(now - self.began) } else { self.to }
    }

    pub fn relative(&self, time: f64, [x, y]: [f64; 2]) -> [f64; 4] {
        let [a, d, dx, dy] = self.to;
        let [b, e, tx, ty] = self.pose(time);
        let (sx, sy) = (b / a, e / d);
        [sx, sy, x * (1. - sx) + tx - dx, y * (1. - sy) + ty - dy]
    }

    pub(super) fn forward(&mut self, pose: [f64; 4], track: Option<(f64, bool)>, scale: f64) {
        let Some((now, lift)) = track else {
            self.to = pose;
            self.length = 0.;
            return;
        };
        if self.began != now || self.to != pose {
            self.turn(pose, Some(if lift { Spring::Lift } else { Spring::Drop }), now, scale);
        }
    }

    fn turn(&mut self, to: [f64; 4], spring: Option<Spring>, now: f64, scale: f64) {
        let speed = if scale > 0. && self.moves(now) && (self.to == REST || self.speed != [0.; 4]) {
            let step = self.step(now - self.began);
            std::array::from_fn(|i| step.apply(self.from[i] - self.to[i], self.speed[i]).1)
        } else { [0.; 4] };
        self.from = self.pose(now);
        self.speed = speed;
        (self.to, self.began, self.length) = (to, now, 0.);
        let Some(spring) = spring.filter(|_| self.from != to || speed != [0.; 4]) else { return };
        self.spring = spring;
        let mut length = spring.curve().duration;
        let step = if scale > 0. { FRAME * 0.5 } else { FRAME };
        let threshold = if scale > 0. { 0.1 / scale } else { UNSEEN_WAY };
        while length > 0. {
            let pose = self.sample(length - step);
            let extent = |i: usize| (pose[i] - to[i]).abs() * self.size[i] + (pose[i + 2] - to[i + 2]).abs();
            if extent(0).max(extent(1)) > threshold { break; }
            length -= step;
        }
        self.length = length.max(0.);
    }
}

#[derive(Default)]
pub(super) struct GlassPulls {
    direct: Vec<GlassPull>,
    carried: Vec<(u32, u32)>,
    pub(super) forwarded: HashMap<u32, GlassPull>,
}

impl GlassPulls {
    pub fn is_empty(&self) -> bool {
        self.direct.is_empty() && self.forwarded.is_empty()
    }

    pub fn elements(&self) -> impl Iterator<Item = u32> {
        self.direct.iter().map(|pull| pull.glass).chain(self.carried.iter().map(|&(element, _)| element)).chain(self.forwarded.keys().copied())
    }

    pub fn holds(&self) -> bool {
        self.direct.iter().any(|pull| pull.start.is_some())
    }

    pub fn follows_pointer(&self) -> bool {
        !self.direct.is_empty()
    }

    pub fn stop(&mut self) {
        self.direct.clear();
        self.carried.clear();
    }

    pub fn forget(&mut self, glass: u32) {
        self.direct.retain(|pull| pull.glass != glass);
        self.carried.retain(|&(element, by)| element != glass && by != glass);
        self.forwarded.remove(&glass);
    }

    pub fn press(&mut self, glass: u32, carried: &[u32], size: [f64; 2], start: Point, now: f64) {
        self.release(now);
        self.carried.retain(|&(_, by)| by != glass);
        self.carried.extend(carried.iter().map(|&element| (element, glass)));
        let at = self.direct.iter().position(|pull| pull.glass == glass).unwrap_or_else(|| {
            self.direct.push(GlassPull::new(glass, size));
            self.direct.len() - 1
        });
        let pull = &mut self.direct[at];
        (pull.start, pull.size) = (Some(start), size);
        pull.turn(stretched(size, Point::default()), Some(Spring::Lift), now, 0.);
    }

    pub fn drag(&mut self, point: Point, now: f64) {
        for pull in &mut self.direct {
            if let Some(start) = pull.start {
                let to = stretched(pull.size, Point { x: point.x - start.x, y: point.y - start.y });
                pull.turn(to, None, now, 0.);
            }
        }
    }

    pub fn release(&mut self, now: f64) {
        for pull in &mut self.direct {
            if pull.start.take().is_some() {
                pull.turn(REST, Some(Spring::Drop), now, 0.);
            }
        }
    }

    pub fn ends(&self, now: f64) -> bool {
        self.direct.iter().any(|pull| pull.to == REST && !pull.moves(now))
    }

    pub fn settle(&mut self, now: f64) {
        self.direct.retain(|pull| pull.to != REST || pull.moves(now));
        self.carried.retain(|&(_, by)| self.direct.iter().any(|pull| pull.glass == by));
        self.forwarded.retain(|_, pull| pull.to != REST || pull.moves(now));
    }

    pub fn look(&self, glass: u32, now: f64) -> Option<([f64; 4], bool)> {
        if let Some(pull) = self.forwarded.get(&glass) {
            return Some((pull.to, false));
        }
        self.direct(glass).map(|pull| (pull.pose(now), pull.moves(now)))
    }

    pub fn direct(&self, element: u32) -> Option<&GlassPull> {
        let glass = self.carried.iter().find(|&&(carried, _)| carried == element).map_or(element, |&(_, by)| by);
        self.direct.iter().find(|pull| pull.glass == glass)
    }
}

fn stretched([x, y]: [f64; 2], delta: Point) -> [f64; 4] {
    let Stretch { scale, translation } = Stretch::tracking(Point { x, y }, delta, 4.);
    [scale.x, scale.y, translation.x, translation.y]
}

#[test]
fn catching_a_released_pane_preserves_position_and_velocity() {
    let mut pull = GlassPull::new(0, [40., 40.]);
    let drag = [1.13, 1.09, 3., -9.];
    pull.forward(drag, None, 2.);
    pull.forward(REST, Some((1., false)), 2.);
    for (time, target, lift) in [(1.04, drag, true), (1.08, REST, false)] {
        let h = 1e-7;
        let (before, at) = (pull.pose(time - h), pull.pose(time));
        pull.forward(target, Some((time, lift)), 2.);
        let after = pull.pose(time + h);
        for i in 0..4 {
            assert!((pull.pose(time)[i] - at[i]).abs() < 1e-12);
            assert!((after[i] + before[i] - 2. * at[i]).abs() / h < 1e-3);
        }
    }
    assert!(!pull.moves(3.));
    assert_eq!(pull.pose(3.), REST);
}
