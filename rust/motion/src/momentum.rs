use crate::number::{max, min};
use std::array::from_fn;
use std::sync::LazyLock;

const ELASTIC_AMPLITUDE: f64 = 0.31;
const ELASTIC_PERIOD: f64 = 1.6;
const ELASTIC_STIFFNESS: f64 = 20.0;
const ELASTIC_SPEED_LIMIT: f64 = 20_000.0;
const MOMENTUM_CONSTANT: f64 = 1000.0;
const BOUNDS_EPSILON: f64 = 0.0001;
const SETTLED: f64 = 0.5;
const SETTLE_LIMIT: f64 = 1.5;
const SETTLE_STEPS: usize = 256;
const SPEED_PROBE: f64 = 0.001;
const FREE_FLIGHT_CAP: f64 = 2.0;
const SPEED_FLOOR: f64 = 1.0 / 8_388_608.0;
const SNAP_DISTANCE: f64 = 0.125;

static SETTLE_DECAYS: LazyLock<[f64; SETTLE_STEPS]> =
    LazyLock::new(|| from_fn(|step| elastic_decay(settle_time(step))));

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MomentumInput {
    pub origin: f64,
    pub velocity: f64,
    pub document_origin: f64,
    pub document_height: f64,
    pub clip_height: f64,
    pub constrained_min_origin: f64,
    pub tolerance: f64,
    pub deceleration_rate: f64,
    pub rounds_to_points: bool,
}

impl Default for MomentumInput {
    fn default() -> Self {
        Self {
            origin: 0.0,
            velocity: 0.0,
            document_origin: 0.0,
            document_height: 0.0,
            clip_height: 0.0,
            constrained_min_origin: 0.0,
            tolerance: 0.5,
            deceleration_rate: 0.0,
            rounds_to_points: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Momentum {
    input: MomentumInput,
    destination: f64,
    stop: f64,
    flight: f64,
    flight_destination: f64,
    displacement: f64,
    band_start: f64,
    bounces: bool,
    elastic_offset: f64,
    elastic_velocity: f64,
}

impl Momentum {
    pub fn new(input: MomentumInput) -> Self {
        let mut momentum = Self {
            input,
            destination: 0.0,
            stop: 0.0,
            flight: 0.0,
            flight_destination: 0.0,
            displacement: 0.0,
            band_start: -1.0,
            bounces: false,
            elastic_offset: 0.0,
            elastic_velocity: 0.0,
        };
        momentum.find_destination();
        momentum
    }

    pub fn input(&self) -> &MomentumInput {
        &self.input
    }

    pub fn constant(&self) -> f64 {
        if self.input.deceleration_rate > 0.0 { self.input.deceleration_rate } else { MOMENTUM_CONSTANT }
    }

    pub fn destination(&self) -> f64 {
        self.destination
    }

    pub fn duration_until_stop(&self) -> f64 {
        self.stop
    }

    pub fn free_flight_duration(&self) -> f64 {
        self.flight
    }

    pub fn free_flight_displacement(&self) -> f64 {
        self.displacement
    }

    pub fn duration_until_rubber_band(&self) -> Option<f64> {
        (self.band_start >= 0.0).then_some(self.band_start)
    }

    pub fn elastic_offset(&self) -> f64 {
        self.elastic_offset
    }

    fn time_in_band(&self, time: f64) -> Option<f64> {
        let has_begun = self.band_start >= 0.0 && (time.is_nan() || time >= self.band_start);
        has_begun.then_some(time - self.band_start)
    }

    pub fn is_rubber_banding(&self, time: f64) -> bool {
        self.time_in_band(time).is_some()
    }

    #[inline]
    pub fn position(&self, time: f64) -> f64 {
        if time < self.stop { self.moving_position(time) } else { self.destination }
    }

    pub fn speed(&self, time: f64) -> f64 {
        if let Some(elapsed) = self.time_in_band(time) {
            let start = elastic(self.elastic_offset, self.elastic_velocity, elapsed);
            let probed = elastic(self.elastic_offset, self.elastic_velocity, elapsed + SPEED_PROBE);
            return (probed - start).abs() / SPEED_PROBE;
        }
        self.constant() * 4.0 * (self.flight - time).powf(3.0)
    }

    pub fn presentation_velocity(&self, time: f64) -> f64 {
        if time >= self.stop { return 0.; }
        if let Some(elapsed) = self.time_in_band(time) {
            let slope = ELASTIC_AMPLITUDE * elastic_slope(self.elastic_velocity);
            let stretch = slope.mul_add(elapsed, -self.elastic_offset);
            return elastic_decay(elapsed) * (stretch * ELASTIC_STIFFNESS / ELASTIC_PERIOD - slope);
        }
        self.speed(time).copysign(self.flight_destination - self.input.origin)
    }

    pub fn velocity(&self, time: f64) -> f64 {
        let current = self.speed(time);
        let velocity = self.input.velocity;
        let magnitude = (velocity * velocity).sqrt();
        if magnitude > SPEED_FLOOR && current.abs() > SPEED_FLOOR { current * velocity / magnitude } else { 0.0 }
    }

    #[inline]
    pub fn moving_position(&self, time: f64) -> f64 {
        if self.displacement <= 0.0 {
            return self.rounded(self.destination);
        }
        if let Some(elapsed) = self.time_in_band(time).filter(|_| self.bounces) {
            return self.destination - self.rounded(elastic(-self.elastic_offset, self.elastic_velocity, elapsed));
        }
        let origin = self.input.origin;
        let remaining = max(self.flight - time, 0.0);
        let share = (self.displacement - self.constant() * remaining.powf(4.0)) / self.displacement;
        origin + self.rounded(share * (self.flight_destination - origin))
    }

    fn rounded(&self, value: f64) -> f64 {
        if self.input.rounds_to_points { snapped_to_point(value) } else { value }
    }

    fn stretch(&self, clip_origin: f64) -> f64 {
        let input = &self.input;
        let is_larger = input.document_height > input.clip_height + BOUNDS_EPSILON;
        let (bounds_origin, bounds_height) = if is_larger {
            (input.document_origin, input.document_height)
        } else {
            (input.constrained_min_origin, input.clip_height)
        };
        let clip_end = clip_origin + input.clip_height;
        let overlap_origin = max(clip_origin, bounds_origin);
        let overlap = min(clip_end, bounds_origin + bounds_height) - overlap_origin;
        let overlaps = overlap > 0.0;
        let (shared_origin, shared_height) = if overlaps { (overlap_origin, overlap) } else { (0.0, 0.0) };
        if bounds_height > 0.0 && clip_origin == shared_origin && input.clip_height == shared_height {
            return 0.0;
        }
        let (anchor, extent) = if overlaps { (overlap_origin, overlap) } else { (bounds_origin, bounds_height) };
        -if clip_origin < anchor { anchor - clip_origin } else { (extent + anchor) - clip_end }
    }

    fn find_destination(&mut self) {
        let MomentumInput { origin, velocity, tolerance, .. } = self.input;
        let constant = self.constant();
        let direction = 1.0_f64.copysign(velocity);
        let travel = constant * (velocity.abs() / (constant * 4.0)).powf(4.0 / 3.0);
        self.flight_destination = self.rounded(origin + direction * travel);
        self.fly();
        self.destination = self.flight_destination;

        let stretch = self.stretch(self.flight_destination);
        let is_inside = 0.0 < tolerance && stretch.abs() < tolerance;
        if !is_inside && stretch != 0.0 && !stretch.is_nan() {
            self.bounces = true;
            self.destination = self.flight_destination - stretch;
            let start = self.stretch(origin);
            if start == 0.0 {
                let distance = (self.destination - origin).abs();
                let rest = (self.displacement - distance) / constant;
                self.band_start = self.flight - rest.powf(0.25);
                let edge_speed = constant * 4.0 * (self.flight - self.band_start).powf(3.0);
                let share = (origin - self.flight_destination).abs() / self.displacement;
                self.elastic_velocity = direction * (share * edge_speed);
            } else {
                self.elastic_offset = start;
                self.elastic_velocity = velocity;
                self.band_start = 0.0;
                self.flight_destination = self.destination;
                self.fly();
            }
            if self.band_start >= 0.0 {
                self.stop = self.settling_time() + self.band_start;
            }
        }

        let keeps_rate = self.input.deceleration_rate > 0.0;
        if !keeps_rate && self.flight > FREE_FLIGHT_CAP && self.band_start < 0.0 {
            self.destination = self.moving_position(FREE_FLIGHT_CAP);
            self.aim_at_destination();
        }
    }

    fn fly(&mut self) {
        self.displacement = (self.input.origin - self.flight_destination).abs();
        self.flight = (self.displacement / self.constant()).powf(0.25);
        self.stop = self.flight;
    }

    fn settling_time(&self) -> f64 {
        let decays = &*SETTLE_DECAYS;
        let slope = elastic_slope(self.elastic_velocity);
        let (mut moving, mut width) = (0, SETTLE_STEPS);
        while width > 1 {
            width /= 2;
            let middle = moving + width;
            let reach = (settle_time(middle) * slope).mul_add(ELASTIC_AMPLITUDE, self.elastic_offset);
            let is_settled = (decays[middle] * reach).abs() < SETTLED;
            moving = if is_settled { moving } else { middle };
        }
        settle_time(moving)
    }

    fn aim_at_destination(&mut self) {
        let MomentumInput { origin, velocity, .. } = self.input;
        let constant = self.constant();
        self.flight_destination = self.destination;
        let direction = 1.0_f64.copysign(velocity);
        let free = constant * (velocity.abs() / (constant * 4.0)).powf(4.0 / 3.0);
        let travel = self.rounded(direction * free);
        let required = self.rounded(self.destination - origin);
        let distance = required.abs();
        if distance > 0.5 || distance.is_nan() {
            let turns = required != 0.0 && required.is_sign_negative() != travel.is_sign_negative();
            if turns || distance > travel.abs() {
                self.input.velocity = (required / distance) * (constant * 4.0 * self.flight.powf(3.0));
            } else {
                let magnitude = (velocity * velocity).sqrt();
                let rate = (magnitude / (distance.powf(0.75) * 4.0)).powf(4.0);
                if !rate.is_nan() {
                    self.input.deceleration_rate = rate;
                    self.input.velocity = (required / distance) * magnitude;
                }
            }
        }
        self.fly();
    }
}

fn snapped_to_point(value: f64) -> f64 {
    if value > 0.0 {
        if value < SNAP_DISTANCE { 0.0 } else { (value - 0.5).ceil() }
    } else {
        (value + 0.5).floor()
    }
}

fn elastic(offset: f64, velocity: f64, time: f64) -> f64 {
    elastic_decay(time) * (time * elastic_slope(velocity)).mul_add(ELASTIC_AMPLITUDE, offset)
}

fn elastic_decay(time: f64) -> f64 {
    (-(time * ELASTIC_STIFFNESS) / ELASTIC_PERIOD).exp()
}

fn elastic_slope(velocity: f64) -> f64 {
    let limited = if velocity < ELASTIC_SPEED_LIMIT { velocity } else { ELASTIC_SPEED_LIMIT };
    if limited < -ELASTIC_SPEED_LIMIT { ELASTIC_SPEED_LIMIT } else { -limited }
}

fn settle_time(step: usize) -> f64 {
    step as f64 * (SETTLE_LIMIT / SETTLE_STEPS as f64)
}
