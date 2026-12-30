use crate::{LoomBridgeAnswer, keep, with};
use loom_glass::wave::{WaveFields, WaveSpec};
use loom_runtime::{
    display::glass_wave::{Motion, Sample, WavePath},
    model::Frame,
};
use loom_vectors::path::{CLOSE, CUBIC, LINE, MOVE};
use std::sync::Mutex;

const SHADOW: u32 = 5;
const INK: u32 = 6;

#[repr(C)]
pub struct Look {
    rest: f64,
    maximum: f64,
    crests: f64,
    amplitude: f64,
    travel: f64,
    disc: f64,
    seed: i64,
    seeded: bool,
    flat: bool,
    animated: bool,
}

impl Look {
    fn spec(self, seed: Option<i64>) -> WaveSpec {
        WaveSpec::new(WaveFields {
            rest: Some(self.rest),
            max: Some(self.maximum),
            crests: Some(self.crests),
            amplitude: Some(self.amplitude),
            travel: Some(self.travel),
            disc: Some(self.disc),
            flat: self.flat,
            animated: Some(self.animated),
            seed: self.seeded.then_some(self.seed).or(seed),
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stage {
    level: f64,
    time: f64,
    width: f64,
    height: f64,
    first: [f64; 4],
    last: [f64; 4],
    place: [f64; 6],
    still: bool,
    active: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    opacity: f64,
    points: [f32; 6],
    kind: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct Drawing {
    first: [f64; 4],
    last: [f64; 4],
    bar: f64,
    steps: usize,
    moving: bool,
}

struct Wave {
    motion: Motion,
    seed: Option<i64>,
}

struct Trace<'a> {
    place: [f64; 6],
    steps: &'a mut [Step],
    count: usize,
}

impl Trace<'_> {
    fn put(&mut self, kind: u32, opacity: f64, points: [f32; 6]) {
        if let Some(step) = self.steps.get_mut(self.count) {
            *step = Step { opacity, points, kind };
        }
        self.count += 1;
    }

    fn go(&mut self, kind: u8, points: [[f64; 2]; 3]) {
        let [a, b, c, d, tx, ty] = self.place;
        let [[ax, ay], [bx, by], [x, y]] =
            points.map(|[x, y]| [(a * x + c * y + tx) as f32, (b * x + d * y + ty) as f32]);
        self.put(kind.into(), 0., [ax, ay, bx, by, x, y]);
    }

    fn close(&mut self) {
        self.put(CLOSE.into(), 0., [0.; 6]);
    }

    fn draw(&mut self, sample: &Sample, width: f64) {
        for (index, crest) in sample.crests.iter().enumerate() {
            if !self.crest(sample, index, crest, width, 1.) {
                continue;
            }
            self.close();
            let [from, to] = crest.range;
            let span = (to - from).max(0.001);
            let ends = [(-from / span) as f32, ((width * 2. - from) / span) as f32];
            self.put(INK, crest.opacity, [ends[0], ends[1], 0., 0., 0., 0.]);
        }
    }
}

impl WavePath for Trace<'_> {
    fn begin(&mut self, point: [f64; 2]) {
        self.go(MOVE, [[0.; 2], [0.; 2], point]);
    }

    fn line(&mut self, x: f64, y: f64) {
        self.go(LINE, [[0.; 2], [0.; 2], [x, y]]);
    }

    fn cubic(&mut self, a: [f64; 2], b: [f64; 2], end: [f64; 2]) {
        self.go(CUBIC, [a, b, end]);
    }

    fn shadow_fill(&mut self, alpha: f64) {
        self.close();
        self.put(SHADOW, alpha, [0.; 6]);
    }
}

pub fn open(captured: bool) -> LoomBridgeAnswer {
    let seed = captured.then_some(1);
    keep(|_| 0, || Some(Mutex::new(Wave { motion: Motion::default(), seed })))
}

pub fn draw(id: u64, look: Look, stage: Stage, steps: &mut [Step]) -> Option<Drawing> {
    with::<Mutex<Wave>, _>(id, |wave| {
        let mut wave = wave.lock().ok()?;
        let Wave { motion, seed } = &mut *wave;
        let Stage { level, time, width, height, first, last, place, still, active } = stage;
        let frame = Frame { width, height, ..Frame::default() };
        let moving = motion.update(look.spec(*seed), level, [first, last], time, (still, active), frame);
        let sample = &motion.sample;
        if let Some(bar) = sample.flat_bar(frame) {
            let [first, last] = bar.colors;
            return Some(Drawing { first, last, bar: bar.frame.height, steps: 0, moving });
        }
        let room = steps.len();
        let mut trace = Trace { place, steps, count: 0 };
        trace.draw(sample, width);
        let steps = if trace.count <= room { trace.count } else { 0 };
        let [first, last] = sample.colors;
        Some(Drawing { first, last, bar: 0., steps, moving })
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(change: impl FnOnce(&mut Look)) -> Look {
        let mut look = Look {
            rest: f64::NAN,
            maximum: f64::NAN,
            crests: f64::NAN,
            amplitude: f64::NAN,
            travel: f64::NAN,
            disc: f64::NAN,
            seed: 7,
            seeded: true,
            flat: false,
            animated: true,
        };
        change(&mut look);
        look
    }

    fn stage(time: f64) -> Stage {
        Stage {
            level: 1.,
            time,
            width: 200.,
            height: 90.,
            first: [1., 0., 0., 0.2],
            last: [0., 0., 1., 0.8],
            place: [1., 0., 0., 1., 0., 0.],
            still: false,
            active: true,
        }
    }

    fn kinds(steps: &[Step]) -> Vec<u32> {
        steps.iter().filter(|step| step.kind > CLOSE.into()).map(|step| step.kind).collect()
    }

    #[test]
    fn a_bar_is_a_soft_shadow_and_three_crests_and_fills_the_whole_buffer() {
        let id = open(false).id;
        let mut steps = [Step::default(); 189];
        let drawing = draw(id, look(|_| {}), stage(0.), &mut steps).unwrap();
        assert_eq!((drawing.steps, drawing.bar, drawing.moving), (189, 0., true));
        assert_eq!(kinds(&steps), [[SHADOW; 9].as_slice(), &[INK; 3]].concat());
        let inks: Vec<_> = steps.iter().filter(|step| step.kind == INK).collect();
        assert_eq!(inks.iter().map(|step| step.opacity).collect::<Vec<_>>(), [0.35, 0.55, 1.]);
        assert!(inks.iter().all(|step| step.points[..2] == [0., 2.]));
        assert_eq!(steps.iter().filter(|step| step.kind == u32::from(MOVE)).count(), 12);

        let drawing = draw(id, look(|_| {}), stage(0.), &mut steps[..188]).unwrap();
        assert_eq!((drawing.steps, drawing.moving), (0, true));
        assert!(crate::free(id));
        assert!(draw(id, look(|_| {}), stage(0.), &mut steps).is_none());
    }

    #[test]
    fn every_point_is_placed_on_the_canvas() {
        let mut plain = [Step::default(); 189];
        let mut turned = plain;
        draw(open(false).id, look(|_| {}), stage(0.), &mut plain).unwrap();
        let place = [0., 2., -2., 0., 30., 40.];
        draw(open(false).id, look(|_| {}), Stage { place, ..stage(0.) }, &mut turned).unwrap();
        for (a, b) in plain.iter().zip(&turned).filter(|(a, _)| [MOVE, LINE, CUBIC].map(u32::from).contains(&a.kind)) {
            let [.., x, y] = a.points;
            let [.., u, v] = b.points;
            assert!((u - (30. - 2. * y)).abs() < 1e-3 && (v - (40. + 2. * x)).abs() < 1e-3);
        }
    }

    #[test]
    fn a_disc_has_no_shadow_and_a_flat_bar_has_no_outline() {
        let mut steps = [Step::default(); 189];
        let drawing = draw(open(false).id, look(|look| look.disc = 60.), stage(0.), &mut steps).unwrap();
        assert_eq!(drawing.steps, 33);
        assert_eq!(kinds(&steps), [INK; 3]);
        let drawing = draw(open(false).id, look(|look| look.flat = true), stage(0.), &mut steps).unwrap();
        assert_eq!((drawing.steps, drawing.bar, drawing.moving), (0, 35., false));
        assert_eq!([drawing.first, drawing.last], [[1., 0., 0., 1.], [0.5, 0., 0.5, 1.]]);
    }

    #[test]
    fn a_captured_wave_repeats_without_a_seed() {
        let shape = |captured| {
            let id = open(captured).id;
            let mut steps = [Step::default(); 189];
            for time in [0., 0.05, 0.1] {
                draw(id, look(|look| look.seeded = false), stage(time), &mut steps).unwrap();
            }
            steps
        };
        assert_eq!(shape(true), shape(true));
        assert_ne!(shape(false), shape(false));
    }
}
