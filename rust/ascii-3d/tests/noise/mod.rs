use crate::random::Random;
use loom_ascii_3d::Frame;

pub const LETTERS: &str = " .:-=+*#%@|/-\\ .-~=≈ .,;!|·+* .,";

impl Random {
    pub fn byte(&mut self) -> u8 {
        self.below(256) as u8
    }
}

pub struct Noise {
    pub size: [usize; 2],
    pub grid: [usize; 2],
    pub pixels: Vec<u8>,
    pub depth: Vec<f32>,
    pub info: Vec<[u8; 4]>,
}

impl Noise {
    pub fn new(random: &mut Random, grid: [usize; 2], size: [usize; 2]) -> Self {
        let mut noise = Self { size, grid, pixels: Vec::new(), depth: Vec::new(), info: Vec::new() };
        let smooth = random.below(3) == 0;
        for y in 0..size[1] {
            for x in 0..size[0] {
                let block = (x / 5 + y / 3) % 3;
                if random.below(4) == 0 {
                    noise.depth.push(random.unit());
                    noise.info.push([random.byte(), random.below(8) as u8, random.below(3) as u8, random.byte()]);
                    noise.pixels.extend([random.byte(), random.byte(), random.byte(), 255]);
                } else {
                    noise.depth.push(if smooth { 0.5 + x as f32 * 0.001 } else { [0.2, 0.6, 1.][block] });
                    noise.info.push([random.byte(), block as u8, random.below(3) as u8, block as u8 * 90]);
                    noise.pixels.extend([block as u8 * 100, 80, block as u8 * 60, 255]);
                }
            }
        }
        noise
    }

    pub fn frame(&self) -> Frame<'_> {
        Frame {
            width: self.size[0],
            height: self.size[1],
            cols: self.grid[0],
            rows: self.grid[1],
            pixels: &self.pixels,
            info: &self.info,
            depth: &self.depth,
            sets: &[[1., 0., 0., 1.], [0.7, 0.4, 1., 1.], [1.6, 0., 0., 1.]],
            tints: &[[0.; 4], [0.6, 0.1, -0.1, 0.7], [0.; 4]],
            ..Frame::default()
        }
    }
}

pub fn atlas(slot: [usize; 2], alpha: impl Fn(usize, usize) -> u8) -> Vec<u8> {
    LETTERS
        .chars()
        .flat_map(|letter| (0..slot[0] * slot[1]).map(move |i| (i, letter as usize)))
        .map(|(i, code)| alpha(i, code))
        .collect()
}
