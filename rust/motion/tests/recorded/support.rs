use loom_motion::{Point, Rect};

pub struct Random {
    state: u64,
    pub level: u64,
}

impl Random {
    pub fn new(seed: u64) -> Self {
        let state = seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        Self { state, level: (state ^ (state >> 31)) % 6 }
    }

    fn next(&mut self) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state
    }

    pub fn below(&mut self, limit: usize) -> usize {
        ((self.next() >> 16) % limit as u64) as usize
    }

    pub fn chance(&mut self, of: usize) -> bool {
        self.below(of) == 0
    }

    pub fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / 9_007_199_254_740_992.0
    }

    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.share()
    }

    pub fn pick(&mut self, values: &[f64]) -> f64 {
        values[self.below(values.len())]
    }

    pub fn number(&mut self, low: f64, high: f64) -> f64 {
        let value = self.between(low, high);
        if self.level == 0 && self.chance(5) {
            return self.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300, 5e-324, -0.0, 1e17]);
        }
        if self.level == 1 && self.chance(4) {
            return self.pick(&[0.0, low, high, -high, high * 1000.0, value.round(), 1e-7, -1.0]);
        }
        value
    }
}

pub struct Clock {
    pub now: f64,
    kind: usize,
}

impl Clock {
    pub fn new(random: &mut Random) -> Self {
        Self { now: random.between(0.0, 100_000.0), kind: random.below(5) }
    }

    pub fn tick(&mut self, random: &mut Random) -> f64 {
        let before = self.now;
        self.now += match self.kind {
            0 => 1.0 / 60.0,
            1 => 1.0 / 120.0,
            2 => (1 + random.below(6)) as f64 / 60.0,
            3 => random.between(0.0, 0.05),
            _ if random.chance(12) => random.pick(&[0.0, -0.01, 0.4, 1.5]),
            _ => 1.0 / 120.0,
        };
        self.now - before
    }
}

pub struct Record {
    pub hash: u64,
    pub values: usize,
    pub frames: usize,
    pub rests: usize,
    pub restless: usize,
    pub endless: usize,
    pub shortened: usize,
}

impl Record {
    pub fn new() -> Self {
        Self { hash: 0xCBF2_9CE4_8422_2325, values: 0, frames: 0, rests: 0, restless: 0, endless: 0, shortened: 0 }
    }

    pub fn frame(&mut self) {
        self.frames += 1;
    }

    pub fn rest(&mut self, is_still: bool) {
        if is_still {
            self.rests += 1;
        } else {
            self.restless += 1;
        }
    }

    pub fn endless(&mut self) {
        self.endless += 1;
    }

    pub fn shorten(&mut self) {
        self.shortened += 1;
    }

    pub fn number(&mut self, value: f64) {
        let bits = if value.is_nan() { 0x7FF8_0000_0000_0000 } else { value.to_bits() };
        self.hash = mixed(self.hash, bits);
        self.values += 1;
    }

    pub fn numbers(&mut self, values: &[f64]) {
        for value in values {
            self.number(*value);
        }
    }

    pub fn flag(&mut self, value: bool) {
        self.number(if value { 1.0 } else { 0.0 });
    }

    pub fn count(&mut self, value: usize) {
        self.number(value as f64);
    }

    pub fn maybe(&mut self, value: Option<f64>) {
        self.number(value.unwrap_or(-77.5));
    }

    pub fn point(&mut self, value: Point) {
        self.numbers(&[value.x, value.y]);
    }

    pub fn rect(&mut self, value: &Rect) {
        self.point(value.origin);
        self.numbers(&[value.size.width, value.size.height]);
    }

    pub fn maybe_rect(&mut self, value: Option<&Rect>) {
        match value {
            Some(value) => self.rect(value),
            None => self.number(-77.5),
        }
    }
}

fn mixed(hash: u64, bits: u64) -> u64 {
    let hash = (hash ^ bits).wrapping_mul(0x0000_0100_0000_01B3);
    hash ^ (hash >> 29)
}

#[cfg(target_os = "linux")]
pub fn digest(values: &[f64]) -> String {
    let hash = values.iter().fold(0xCBF2_9CE4_8422_2325, |hash, value| mixed(hash, value.to_bits()));
    format!("{} {hash:x}", values.len())
}

pub fn same(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(a, b)| a == b || a.is_nan() && b.is_nan())
}
