const SCALE: u32 = 1 << 24;

#[derive(Default, Debug)]
pub struct Vignette {
    key: (usize, usize, f32),
    gains: Vec<u32>,
}

impl Vignette {
    pub fn used_bytes(&self) -> usize {
        self.gains.len() * size_of::<u32>()
    }

    pub fn bytes(&self) -> usize {
        self.gains.capacity() * size_of::<u32>()
    }

    pub fn apply(&mut self, strength: f32, width: usize, height: usize, pixels: &mut [u8]) -> bool {
        self.apply_rows(strength, width, height, 0, height, pixels)
    }

    pub fn apply_rows(
        &mut self,
        strength: f32,
        width: usize,
        height: usize,
        top: usize,
        bottom: usize,
        pixels: &mut [u8],
    ) -> bool {
        if !strength.is_finite()
            || strength <= 0.
            || !(1..=16_384).contains(&width)
            || !(1..=16_384).contains(&height)
            || top > bottom
            || bottom > height
            || pixels.len() != width * (bottom - top) * 4
        {
            return false;
        }
        let strength = strength.min(1.);
        let columns = width.div_ceil(2);
        let rows = height.div_ceil(2);
        if self.key != (width, height, strength) {
            if self.gains.try_reserve_exact((rows * columns).saturating_sub(self.gains.len())).is_err() {
                return false;
            }
            self.gains.resize(rows * columns, SCALE);
            for (y, row) in self.gains.chunks_exact_mut(columns).enumerate() {
                let v = ((y as f32 + 0.5) / height as f32 - 0.5) * 1.12;
                for (x, gain) in row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) / width as f32 - 0.5;
                    let d = u * u + v * v;
                    *gain = if d <= 0.09 {
                        SCALE
                    } else {
                        let t = ((d.sqrt() - 0.3) / (0.79 - 0.3)).clamp(0., 1.);
                        let k = 1. - strength * t * t * (3. - 2. * t);
                        (k * SCALE as f32).round_ties_even() as u32
                    };
                }
            }
            self.key = (width, height, strength);
        }
        fn shade(pixel: &mut [u8; 4], gain: u32) {
            for channel in &mut pixel[..3] {
                let product = *channel as u32 * gain;
                let bias = (SCALE >> 1) - 1 + ((product >> 24) & 1);
                *channel = ((product + bias) >> 24) as u8;
            }
        }
        let lines = pixels.as_chunks_mut::<4>().0.chunks_exact_mut(width);
        for (index, line) in lines.enumerate() {
            let y = top + index;
            let start = y.min(height - 1 - y) * columns;
            let row = &self.gains[start..start + columns];
            let active = row.iter().rposition(|&gain| gain != SCALE).map_or(0, |i| i + 1);
            let (left, right) = line.split_at_mut(columns);
            for (pixel, &gain) in left.iter_mut().zip(&row[..active]) {
                shade(pixel, gain);
            }
            for (pixel, &gain) in right.iter_mut().rev().zip(&row[..active]) {
                shade(pixel, gain);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_sizes_keep_alpha_and_center() {
        let mut gains = Vignette::default();
        let mut pixels = [200; 7 * 5 * 4];
        assert!(!gains.apply(f32::INFINITY, 7, 5, &mut pixels));
        assert!(!gains.apply(1., usize::MAX, 5, &mut pixels));
        assert!(gains.apply(1., 7, 5, &mut pixels));
        assert_eq!(&pixels[17 * 4..18 * 4], &[200; 4]);
        assert!(pixels[0] < 200);
        assert_eq!(pixels[0], pixels[34 * 4]);
        assert!(pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 200));
        assert_eq!(gains.bytes(), 4 * 3 * 4);
    }

    #[test]
    fn invalid_and_disabled_requests_do_not_write() {
        let original = [1, 2, 3, 4];
        for (width, height) in [(0, 1), (usize::MAX, 1), (usize::MAX, usize::MAX), (16385, 1), (2, 1)] {
            let mut pixels = original;
            assert!(!Vignette::default().apply(1., width, height, &mut pixels));
            assert_eq!(pixels, original);
        }
        for strength in [0., -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut pixels = original;
            assert!(!Vignette::default().apply(strength, 1, 1, &mut pixels), "{strength}");
            assert_eq!(pixels, original);
        }
    }

    #[test]
    fn premultiplied_colors_follow_an_independent_formula() {
        for (width, height) in [(1, 1), (3, 3), (31, 23), (64, 48), (97, 129)] {
            let color = |i: usize| {
                let (x, y) = (i % width, i / width);
                let a = (x * 19 + y * 31 + 97) % 256;
                [(x * 41 + y * 13) % (a + 1), (x * 23 + y * 7) % (a + 1), (x * 17 + y * 29) % (a + 1), a]
                    .map(|c| c as u8)
            };
            let original: Vec<u8> = (0..width * height).flat_map(color).collect();
            for strength in [0.013, 0.25, 0.5, 1.] {
                let mut pixels = original.clone();
                assert!(Vignette::default().apply(strength, width, height, &mut pixels));
                for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    let across = ((i % width) as f64 + 0.5) / width as f64 - 0.5;
                    let down = (((i / width) as f64 + 0.5) / height as f64 - 0.5) * 1.12;
                    let t = ((across.hypot(down) - 0.3) / 0.49).clamp(0., 1.);
                    let factor = 1. - f64::from(strength) * t * t * (3. - 2. * t);
                    let old = color(i);
                    assert_eq!(pixel[3], old[3]);
                    for (&new, old) in pixel[..3].iter().zip(old) {
                        let expected = (f64::from(old) * factor).round_ties_even() as u8;
                        assert!(new.abs_diff(expected) <= 1 && new <= old && new <= pixel[3], "{new} {expected} {old}");
                    }
                }
            }
        }
    }

    #[test]
    fn kept_gains_follow_the_size_and_the_strength() {
        let mut gains = Vignette::default();
        for (width, height, strength) in
            [(8, 6, 0.5), (8, 6, 0.5), (6, 8, 0.5), (6, 8, 1.), (5, 7, 1.), (31, 23, 0.25), (8, 6, 0.5)]
        {
            let original = vec![200; width * height * 4];
            let (mut kept, mut fresh) = (original.clone(), original.clone());
            assert!(gains.apply(strength, width, height, &mut kept));
            assert!(Vignette::default().apply(strength, width, height, &mut fresh));
            assert_eq!(kept, fresh, "{width} x {height}, {strength}");
            assert_ne!(kept, original);
            assert_eq!(gains.gains.len(), width.div_ceil(2) * height.div_ceil(2));
        }
    }

    #[test]
    fn split_rows_match_scalar_rounding_on_both_edges() {
        for (width, height) in [(1, 1), (18, 19), (19, 18), (37, 41)] {
            let original = (0..width * height * 4).map(|i| (i * 97) as u8).collect::<Vec<_>>();
            let mut output = original.clone();
            let mut effect = Vignette::default();
            for y in 0..height {
                let line = &mut output[y * width * 4..(y + 1) * width * 4];
                assert!(effect.apply_rows(0.7, width, height, y, y + 1, line));
                for x in 0..width {
                    let at = y.min(height - 1 - y) * width.div_ceil(2) + x.min(width - 1 - x);
                    let factor = effect.gains[at] as f64 / SCALE as f64;
                    for c in 0..4 {
                        let input = original[(y * width + x) * 4 + c];
                        let expected = if c == 3 { input } else { (input as f64 * factor).round_ties_even() as u8 };
                        assert_eq!(line[x * 4 + c], expected);
                    }
                }
            }
        }
    }
}
