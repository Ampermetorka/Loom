use crate::number::{max, min};

pub const SUBTICKS: i64 = 240;
pub const MAX_FRAME_SECONDS: f64 = 0.1;
pub const MAX_TIME_SCALE: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct FixedClock {
    pub paused: bool,
    hz: i64,
    max_steps: i64,
    time_scale: f64,
    pending: i64,
    steps: i64,
    dropped: i64,
    carry: f64,
    elapsed_at_rate_change: f64,
    steps_at_rate_change: i64,
}

impl Default for FixedClock {
    fn default() -> Self {
        Self::new(120, 4)
    }
}

impl FixedClock {
    pub fn new(hz: i64, max_steps: i64) -> Self {
        Self {
            paused: false,
            hz: hz.clamp(1, 1000),
            max_steps: max_steps.max(1),
            time_scale: 1.0,
            pending: 0,
            steps: 0,
            dropped: 0,
            carry: 0.0,
            elapsed_at_rate_change: 0.0,
            steps_at_rate_change: 0,
        }
    }

    pub fn hz(&self) -> i64 {
        self.hz
    }

    pub fn max_steps(&self) -> i64 {
        self.max_steps
    }

    pub fn time_scale(&self) -> f64 {
        self.time_scale
    }

    pub fn pending(&self) -> i64 {
        self.pending
    }

    pub fn steps(&self) -> i64 {
        self.steps
    }

    pub fn dropped(&self) -> i64 {
        self.dropped
    }

    #[inline]
    pub fn dt(&self) -> f64 {
        1.0 / self.hz as f64
    }

    #[inline]
    pub fn time(&self) -> f64 {
        self.elapsed_at_rate_change + (self.steps - self.steps_at_rate_change) as f64 / self.hz as f64
    }

    #[inline]
    pub fn alpha(&self) -> f32 {
        (self.pending as f64 / SUBTICKS as f64) as f32
    }

    pub fn set_max_steps(&mut self, value: i64) {
        self.max_steps = value.max(1);
    }

    pub fn set_hz(&mut self, value: i64) {
        let hz = value.clamp(1, 1000);
        if hz == self.hz {
            return;
        }
        self.elapsed_at_rate_change = self.time();
        self.steps_at_rate_change = self.steps;
        self.hz = hz;
        self.pending = 0;
        self.carry = 0.0;
    }

    pub fn set_time_scale(&mut self, value: f64) {
        self.time_scale = if value.is_finite() { max(0.0, min(MAX_TIME_SCALE, value)) } else { 1.0 };
    }

    pub fn reset(&mut self) {
        self.pending = 0;
        self.carry = 0.0;
        self.steps = 0;
        self.dropped = 0;
        self.elapsed_at_rate_change = 0.0;
        self.steps_at_rate_change = 0;
    }

    #[inline]
    pub fn advance(&mut self, frame_seconds: f64) -> i64 {
        if self.paused || !frame_seconds.is_finite() || frame_seconds <= 0.0 || self.time_scale <= 0.0 {
            return 0;
        }
        let seconds = min(frame_seconds, MAX_FRAME_SECONDS);
        let raw = seconds * self.time_scale * self.hz as f64 * SUBTICKS as f64 + self.carry;
        let below = raw.floor();
        let part = raw - below;
        let whole = if 1.0 - part < 1e-6 {
            self.carry = 0.0;
            below + 1.0
        } else {
            self.carry = if part < 1e-6 { 0.0 } else { part };
            below
        };
        self.pending += whole as i64;
        let due = self.pending / SUBTICKS;
        self.pending %= SUBTICKS;
        let steps = due.min(self.max_steps);
        self.dropped += due - steps;
        self.steps += steps;
        steps
    }

    pub fn ticks_every(hz: i64, tick_hz: f64) -> i64 {
        if !tick_hz.is_finite() || tick_hz <= 0.0 {
            return i64::MAX;
        }
        let hz = hz.max(1) as f64;
        let steps = hz / tick_hz;
        let whole = steps.floor();
        if whole >= 1.0 && hz / whole == tick_hz {
            return whole as i64;
        }
        (steps.ceil() as i64).max(1)
    }
}
