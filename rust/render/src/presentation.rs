use loom_motion::{Edges, GlidePlan};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlingCurve {
    Android,
    Exponential,
    Loom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub position: f64,
    pub velocity: f64,
    pub finished: bool,
}

#[derive(Clone, Copy, Debug)]
enum Travel {
    Spline { distance: f32, duration: f64 },
    Decay { rate: f64 },
    Cubic { duration: f64 },
    Settling,
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    start: f64,
    position: f64,
    velocity: f64,
    travel: Travel,
    target: f64,
    end: f64,
    settle: Option<GlidePlan>,
}

const STEPS: usize = 100;
const INFLECTION: f32 = 0.35;
const SPLINE: [f32; STEPS + 1] = {
    let mut table = [1.; STEPS + 1];
    let mut index = 0;
    let mut low = 0.;
    while index < STEPS {
        let at = index as f32 / STEPS as f32;
        let mut high = 1.;
        loop {
            let t = low + (high - low) * 0.5;
            let weight = 3. * t * (1. - t);
            let time = weight * ((1. - t) * (0.5 * INFLECTION) + t * (1. - (1. - INFLECTION))) + t * t * t;
            if (time - at).abs() < 0.00001 {
                table[index] = weight * ((1. - t) * 0.5 + t) + t * t * t;
                break;
            }
            if time < at { low = t; } else { high = t; }
        }
        index += 1;
    }
    table
};

fn spline(phase: f32) -> (f32, f32) {
    if phase >= 1. { return (1., 0.); }
    let i = ((phase * STEPS as f32) as usize).min(STEPS - 1);
    let left = i as f32 / STEPS as f32;
    let right = (i + 1) as f32 / STEPS as f32;
    let slope = (SPLINE[i + 1] - SPLINE[i]) / (right - left);
    (SPLINE[i] + slope * (phase - left), slope)
}

impl Motion {
    pub fn hold(time: f64, position: f64) -> Option<Self> {
        (time.is_finite() && position.is_finite()).then_some(Self {
            start: time, position, velocity: 0., travel: Travel::Settling, target: position, end: time, settle: None,
        })
    }

    pub fn fling(start: f64, position: f64, velocity: f64, edges: Edges, scale: f64, curve: FlingCurve) -> Option<Self> {
        if ![start, position, velocity, edges.furthest, edges.length, scale].into_iter().all(f64::is_finite)
            || edges.length <= 0. || edges.furthest < 0. || scale <= 0.
        {
            return None;
        }
        if curve == FlingCurve::Loom || position < 0. || position > edges.furthest {
            let plan = GlidePlan::new(start, position, velocity, edges, scale, None);
            return Self::glide(plan);
        }
        let speed = velocity.abs() as f32;
        if speed == 0. || !speed.is_finite() { return None; }
        let (travel, duration, distance) = match curve {
            FlingCurve::Android => {
                let coefficient = f64::from(0.015_f32) * (9.80665 * 39.37 * 160. * 0.84);
                let rate = 0.78_f64.ln() / 0.9_f64.ln();
                let friction = (f64::from(INFLECTION) * f64::from(speed) / coefficient).ln();
                let duration = ((friction / (rate - 1.)).exp() * 1e9).round() / 1e9;
                let distance = (coefficient * (rate / (rate - 1.) * friction).exp()) as f32;
                let distance = distance.copysign(velocity as f32);
                (Travel::Spline { distance, duration }, duration, f64::from(distance))
            }
            FlingCurve::Exponential => {
                if speed <= 10. { return None; }
                let rate = f64::from(0.998_f32.ln()) * 1000.;
                let duration = f64::from((10. / speed).ln() / 0.998_f32.ln() / 1000.);
                (Travel::Decay { rate }, duration, velocity * (rate * duration).exp_m1() / rate)
            }
            FlingCurve::Loom => unreachable!(),
        };
        let end = start + duration;
        let target = position + distance;
        if end <= start || !end.is_finite() || !target.is_finite() { return None; }
        let mut motion = Self { start, position, velocity, travel, target, end, settle: None };
        let edge = target.clamp(0., edges.furthest);
        if target != edge {
            let mut low = 0.;
            let mut high = duration;
            if edge == position {
                high = 0.;
            } else {
                for _ in 0..40 {
                    let mid = (low + high) * 0.5;
                    if (motion.moving(mid).position - edge) * velocity < 0. { low = mid; } else { high = mid; }
                }
            }
            let hit = start + high;
            motion.target = edge;
            motion.end = hit;
            let elastic = if velocity > 0. { edges.bounces_at_end } else { edges.bounces_at_start };
            if elastic {
                let speed = if high == 0. { velocity } else { motion.moving(high).velocity };
                let plan = GlidePlan::new(hit, edge, speed, edges, scale, None);
                motion.end = plan.finish();
                motion.settle = Some(plan);
            }
        }
        Some(motion)
    }

    pub fn glide(plan: GlidePlan) -> Option<Self> {
        let start = plan.anchor_time();
        let end = plan.finish();
        let position = plan.anchor();
        let velocity = plan.momentum().input().velocity;
        let target = plan.rest();
        if end <= start || ![start, position, velocity, target, end].into_iter().all(f64::is_finite) { return None; }
        Some(Self { start, position, velocity, travel: Travel::Settling, target, end, settle: Some(plan) })
    }

    pub fn to(start: f64, position: f64, velocity: f64, target: f64, duration: f64) -> Option<Self> {
        let end = start + duration;
        if end <= start || ![start, position, velocity * duration, target - position, end].into_iter().all(f64::is_finite) { return None; }
        Some(Self { start, position, velocity, travel: Travel::Cubic { duration }, target, end, settle: None })
    }

    pub fn end_time(&self) -> f64 { self.end }

    pub fn target(&self) -> f64 { self.target }

    pub fn within(&self, edges: Edges, scale: f64) -> Option<Self> {
        match self.travel {
            Travel::Spline { .. } => Self::fling(self.start, self.position, self.velocity, edges, scale, FlingCurve::Android),
            _ => Some(*self),
        }
    }

    pub fn impact(&self) -> f64 {
        match self.travel {
            Travel::Spline { duration, .. } if self.settle.is_none() && self.end < self.start + duration => self.moving(self.end - self.start).velocity,
            _ => 0.,
        }
    }

    pub fn sample(&self, time: f64) -> Sample {
        if time >= self.end {
            return Sample { position: self.target, velocity: 0., finished: true };
        }
        if !(time > self.start) {
            return Sample { position: self.position, velocity: self.velocity, finished: false };
        }
        if let Some(plan) = &self.settle && time >= plan.anchor_time() {
            let position = plan.offset(time);
            let velocity = plan.momentum().presentation_velocity(time - plan.anchor_time());
            return Sample { position, velocity, finished: false };
        }
        self.moving(time - self.start)
    }

    fn moving(&self, time: f64) -> Sample {
        let (delta, velocity) = match self.travel {
            Travel::Spline { distance, duration } => {
                let (progress, slope) = spline((time / duration) as f32);
                (f64::from(distance * progress), f64::from(distance * slope) / duration)
            }
            Travel::Decay { rate } => {
                let loss = (time * rate).exp_m1();
                (self.velocity * loss / rate, self.velocity * (loss + 1.))
            }
            Travel::Cubic { duration } => {
                let t = time / duration;
                let from = 1. - t;
                let d = self.target - self.position;
                (d * t * t * (3. - 2. * t) + self.velocity * time * from * from,
                 d * 6. * t * from / duration + self.velocity * from * (1. - 3. * t))
            }
            Travel::Settling => unreachable!(),
        };
        Sample { position: self.position + delta, velocity, finished: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(elastic: bool) -> Edges {
        Edges { furthest: 6000., length: 800., bounces_at_start: elastic, bounces_at_end: elastic }
    }

    #[test]
    fn the_release_predicts_the_target_and_every_later_frame() {
        fn portable<T: Copy + Send + Sync>() {}
        portable::<Motion>();
        let flight = Motion::fling(100., 34., 2400., bounds(true), 2., FlingCurve::Android).unwrap();
        assert_eq!(flight.target(), 34. + 888.48828125);
        assert!((flight.end_time() - 101.057724159).abs() < 1e-9);
        assert_eq!(flight.sample(99.), Sample { position: 34., velocity: 2400., finished: false });
        let direct = flight.sample(100.5);
        for hz in [60, 90, 120] {
            let mut last = 34.;
            for tick in 1..=2 * hz {
                let sample = flight.sample(100. + f64::from(tick) / f64::from(hz));
                assert!(sample.position >= last && sample.velocity >= 0.);
                last = sample.position;
                if tick == hz / 2 { assert_eq!(sample, direct); }
            }
            assert_eq!(last, flight.target());
        }
        assert_eq!(flight.sample(flight.end_time()), Sample { position: flight.target(), velocity: 0., finished: true });
    }

    #[test]
    fn the_same_record_includes_the_flight_and_return_at_either_edge() {
        for curve in [FlingCurve::Android, FlingCurve::Exponential, FlingCurve::Loom] {
            for velocity in [-3600., 3600.] {
                let (start, edge) = if velocity < 0. { (100., 0.) } else { (5900., 6000.) };
                let hard = Motion::fling(4., start, velocity, bounds(false), 2., curve).unwrap();
                let soft = Motion::fling(4., start, velocity, bounds(true), 2., curve).unwrap();
                assert_eq!(hard.target(), edge);
                assert_eq!(soft.target(), edge);
                assert!(soft.end_time() > hard.end_time());
                let samples = (0..180).map(|i| soft.sample(4. + f64::from(i) / 120.));
                assert!(samples.clone().any(|s| (s.position - edge) * velocity > 0.));
                assert!(samples.clone().any(|s| s.velocity * velocity < 0.));
                assert!(samples.last().unwrap().finished);
                for i in 0..180 {
                    let sample = hard.sample(4. + f64::from(i) / 120.);
                    assert!((0. ..=6000.).contains(&sample.position));
                }
            }
        }
    }

    #[test]
    fn a_flight_keeps_the_speed_it_reaches_an_edge_with_and_follows_a_moved_edge() {
        let track = bounds(false);
        for (from, velocity, edge) in [(300., -3600., 0.), (5700., 3600., 6000.)] {
            let flight = Motion::fling(4., from, velocity, track, 2., FlingCurve::Android).unwrap();
            assert_eq!(flight.target(), edge);
            let before = flight.sample(flight.end_time() - 1e-6);
            assert!((flight.impact() - before.velocity).abs() < 1.);
            assert!(flight.impact() * velocity > 0. && flight.impact().abs() < velocity.abs());
        }
        let near = Motion::fling(4., 5700., 3600., track, 2., FlingCurve::Android).unwrap();
        let far = near.within(Edges { furthest: 9000., ..track }, 2.).unwrap();
        assert_eq!(far.impact(), 0.);
        assert!(far.target() > 6000.);
        assert_eq!(far.sample(4.05), near.sample(4.05));
        assert_eq!(far.within(track, 2.).unwrap().target(), 6000.);
    }

    #[test]
    fn interruption_uses_the_displayed_speed_including_on_the_way_back() {
        let first = Motion::fling(7., 0., -2400., bounds(true), 2., FlingCurve::Android).unwrap();
        let at = first.sample(7.15);
        assert!(at.position < 0. && at.velocity > 0.);
        let redirect = Motion::to(7.15, at.position, at.velocity, 90., 0.4).unwrap();
        assert_eq!(redirect.sample(7.15), at);
        assert!((redirect.sample(7.150001).velocity - at.velocity).abs() < 0.01);
        assert_eq!(redirect.sample(8.).position, 90.);
        let resized = Motion::fling(7.15, at.position, at.velocity, Edges { furthest: 80., ..bounds(true) }, 2., FlingCurve::Android).unwrap();
        assert_eq!(resized.sample(7.15), at);
        assert_eq!(resized.target(), 0.);
        assert!(Motion::fling(0., 0., f64::NAN, bounds(false), 2., FlingCurve::Loom).is_none());
        assert!(Motion::fling(0., 0., 100., bounds(true), 0., FlingCurve::Android).is_none());
    }
}
