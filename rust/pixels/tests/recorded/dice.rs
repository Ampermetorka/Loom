use loom_pixels::Image;

struct Dice(u64);

impl Dice {
    fn bits(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn next(&mut self, count: u64) -> u64 {
        (self.bits() >> 33) % count
    }

    fn part(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

pub struct Source {
    pub pixels: Vec<u8>,
    pub row: usize,
    width: usize,
    height: usize,
}

impl Source {
    pub fn new([kind, state, width, height, row]: [u64; 5]) -> Self {
        let pixels = if kind == 1 { noise(state, width * height) } else { levels(state, height, row) };
        Self { pixels, row: row as usize, width: width as usize, height: height as usize }
    }

    pub fn image(&self) -> Image<'_> {
        Image::new(&self.pixels, self.width, self.height, self.row).unwrap()
    }
}

fn noise(state: u64, count: u64) -> Vec<u8> {
    let mut dice = Dice(state);
    let mut pixels = Vec::new();
    for _ in 0..count {
        let bits = dice.bits();
        let alpha = if bits & 3 == 0 { (bits >> 8) as u8 } else { 255 };
        pixels.extend([16, 24, 32].map(|shift| alpha.min((bits >> shift) as u8)));
        pixels.push(alpha);
    }
    pixels
}

fn levels(state: u64, height: u64, row: u64) -> Vec<u8> {
    let mut dice = Dice(state);
    let kind = dice.next(5);
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..row / 4 {
            let alpha = match kind {
                0 => 255,
                1 => (x + y) % 3 * 127,
                _ => dice.next(256),
            };
            let limit = if kind == 2 { 256 } else { alpha + 1 };
            pixels.extend([0; 3].map(|_| dice.next(limit) as u8));
            pixels.push(alpha as u8);
        }
    }
    pixels
}

pub fn bytes([state, count]: [u64; 2]) -> Vec<u8> {
    let mut dice = Dice(state);
    let kind = dice.next(6);
    let mut byte = || match kind {
        0 => 0,
        1 => 255,
        2 => dice.next(3) as u8 * 127,
        _ => (dice.bits() >> 24) as u8,
    };
    (0..count).map(|_| byte()).collect()
}

pub fn floats([state, count, has_odd]: [u64; 3]) -> Vec<f32> {
    let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 3.0, 1e30, 1e-40, -0.0];
    let mut dice = Dice(state);
    (0..count)
        .map(|_| {
            let is_odd = has_odd == 1 && dice.next(100) < 2;
            if is_odd { odd[dice.next(8) as usize] } else { dice.part() as f32 }
        })
        .collect()
}

pub fn mask([state, count]: [u64; 2]) -> Vec<f32> {
    let mut dice = Dice(state);
    dice.bits();
    (0..count).map(|_| dice.next(9) as f32 / 8.0).collect()
}
