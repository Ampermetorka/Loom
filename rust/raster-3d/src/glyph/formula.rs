use super::*;
use crate::views::Random;

struct Formula(Vec<(usize, usize, Vec<u8>)>);

fn image(random: &mut Random) -> Vec<u8> {
    (0..Glyph::WIDTH * Glyph::HEIGHT).map(|_| random.below(256) as u8).collect()
}

impl Formula {
    fn new(image: &[u8]) -> Self {
        let mut levels = vec![(Glyph::WIDTH, Glyph::HEIGHT, image.to_vec())];
        while let Some((width, height, pixels)) = levels.last()
            && width.max(height) > &1
        {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            let pixel = |x: usize, y: usize| u32::from(pixels[y.min(height - 1) * width + x.min(width - 1)]);
            let smaller = (0..w * h).map(|i| {
                let (x, y) = (i % w * 2, i / w * 2);
                ((pixel(x, y) + pixel(x + 1, y) + pixel(x, y + 1) + pixel(x + 1, y + 1) + 2) / 4) as u8
            });
            let next = (w, h, smaller.collect());
            levels.push(next);
        }
        Self(levels)
    }

    fn sample(&self, level: usize, [u, v]: [f32; 2]) -> f32 {
        let (width, height, pixels) = &self.0[level];
        let x = (u * *width as f32 - 0.5).clamp(0., (width - 1) as f32);
        let y = (v * *height as f32 - 0.5).clamp(0., (height - 1) as f32);
        let (i, j) = (x as usize, y as usize);
        let (dx, dy) = (x - i as f32, y - j as f32);
        let row = |j: usize| {
            let pixel = |i: usize| f32::from(pixels[j.min(height - 1) * width + i.min(width - 1)]);
            pixel(i) * (1. - dx) + pixel(i + 1) * dx
        };
        (row(j) * (1. - dy) + row(j + 1) * dy) / 255.
    }

    fn ink(&self, uv: [f32; 2], dx: [f32; 2], dy: [f32; 2]) -> f32 {
        let squared = |[x, y]: [f32; 2]| {
            let (x, y) = (x * Glyph::WIDTH as f32, y * Glyph::HEIGHT as f32);
            x * x + y * y
        };
        let (across, down) = (squared(dx), squared(dy));
        if ![uv[0], uv[1], across, down].iter().all(|v| v.is_finite()) {
            return 0.;
        }
        let texels = across.max(down).sqrt();
        let minor = across.min(down).sqrt().max(1.);
        let taps = (texels / minor).min(4.).round().max(1.);
        let lod = minor.max(texels / taps).log2().min((self.0.len() - 1) as f32);
        let axis = if across > down { dx } else { dy };
        let mut sum = 0.;
        for tap in 0..taps as usize {
            let step = (tap as f32 + 0.5) / taps - 0.5;
            let at = std::array::from_fn(|i| uv[i] + axis[i] * step);
            let near = self.sample(lod as usize, at);
            let part = lod - lod.floor();
            sum += if part > 0. { near + (self.sample(lod as usize + 1, at) - near) * part } else { near };
        }
        let a = sum / taps;
        let sharp = ((a - 0.45) * 1.6 / texels.clamp(0.04, 1.) + 0.5).clamp(0., 1.);
        sharp + ((a * 1.25).min(1.) - sharp) * (texels - 1.5).clamp(0., 1.)
    }
}

fn cell_hash(x: u32, y: u32) -> u32 {
    let h = x.wrapping_mul(0x8da6_b343).wrapping_add(y.wrapping_mul(0xd816_3841));
    let h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    let h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    h ^ h >> 15
}

#[test]
fn four_points_get_the_coverage_of_the_formula() {
    let mut random = Random(11);
    let mut images = vec![vec![0; Glyph::WIDTH * Glyph::HEIGHT]];
    images.extend((0..3).map(|_| image(&mut random)));
    let letters: Vec<_> = images.iter().map(|i| (Glyph::new(i).unwrap(), Formula::new(i))).collect();
    assert!(letters.iter().all(|(glyph, _)| glyph.0.texels.len() == 3411));
    let mut inked = 0;
    for step in 0..12_000 {
        let reach = random.number(0.0001, 1.);
        let size = 10f32.powf(random.number(-4., 2.));
        let mut found = false;
        for i in 0..4 {
            let mut uv = add([0.5; 2], random.point(reach));
            let mut dx = random.point(size);
            let mut dy = random.point(size * reach);
            let letter = random.below(4);
            if step % 50 == i {
                dy[0] = f32::INFINITY;
            }
            if step % 50 == i + 4 {
                uv[1] = f32::NAN;
            }
            if step % 50 == i + 8 {
                dx[0] = 3e30;
            }
            let (glyph, formula) = &letters[letter];
            let ink = glyph.ink(uv, dx, dy);
            let expected = if letter > 0 { formula.ink(uv, dx, dy) } else { 0. };
            assert_eq!(ink, expected, "{uv:?} {dx:?} {dy:?}");
            found |= ink > 0.;
        }
        inked += usize::from(found);
    }
    assert!(inked > 6_000, "{inked}");
}

#[test]
fn a_surface_gets_the_letters_of_the_formula() {
    let mut random = Random(5);
    let mut detail = Details { letters: vec![None; 256], ..Default::default() };
    let mut formulas = std::collections::HashMap::new();
    for code in b"ABDEFGH" {
        let image = image(&mut random);
        detail.letters[usize::from(*code)] = Glyph::card(&image, false);
        formulas.insert(*code, Formula::new(&image));
    }
    let cell = [0.1, 0.15];
    let codes = b"ABCDEFGH".to_vec();
    detail.glyphs =
        vec![GlyphMaterial { codes, cell, fill: 0.2, grain: 0.6, sparse: 0.3, ink: 1., ..Default::default() }];
    let surface = Surface { glyph: Some(0), ..Surface::new(0, 0, 0) };
    let mut inks = std::collections::HashSet::new();
    for step in 0..4_000u32 {
        let reach = if step % 9 == 0 { 5e8 } else { 3. };
        let card = if step % 11 == 0 { step.wrapping_mul(0x9e37_79b9) | 1 } else { 0 };
        let corners: [Projected; 3] = std::array::from_fn(|_| Projected {
            local: random.point(reach),
            local_normal: random.point(1.),
            card,
            ..Default::default()
        });
        let triangle = GlyphTriangle::new(&detail, corners.each_ref(), &surface).unwrap();
        let size = 10f32.powf(random.number(-4., 0.));
        let (wx, wy) = (random.point(size), random.point(size));
        let mixed = |part: fn(&Projected) -> [f32; 3], w: [f32; 3]| -> [f32; 3] {
            let [a, b, c] = corners.each_ref().map(part);
            std::array::from_fn(|i| a[i] * w[0] + b[i] * w[1] + c[i] * w[2])
        };
        let marks = |share: [f32; 3], dx: [f32; 3], dy: [f32; 3]| {
            let point = mixed(|v| v.local, share);
            let n = mixed(|v| v.local_normal, share);
            let [x, y, z] = n.map(f32::abs);
            let turned = |v: f32, forward: bool| if forward { v } else { -v };
            let plane = |v: [f32; 3]| {
                let [u, w] = if card != 0 {
                    return [v[0], v[1]];
                } else if y >= x && y >= z {
                    [v[0], turned(v[2], n[1] >= 0.)]
                } else if x >= z {
                    [turned(-v[2], n[0] >= 0.), -v[1]]
                } else {
                    [turned(v[0], n[2] >= 0.), -v[1]]
                };
                [u / cell[0], w / cell[1]]
            };
            let gradient = |d: [f32; 3]| {
                let end = mixed(|v| v.local, d);
                plane(std::array::from_fn(|i| end[i] - point[i] * (d[0] + d[1] + d[2])))
            };
            let mut uv = plane(point);
            let corner = uv.map(f32::floor);
            let near = corner.iter().all(|v| (-2f64.powi(31)..2f64.powi(31)).contains(&f64::from(*v)));
            let mut hash = card;
            if card == 0 && near {
                hash = cell_hash(corner[0] as i32 as u32, corner[1] as i32 as u32);
                uv = std::array::from_fn(|i| uv[i] - corner[i]);
            }
            let grain = 1. + ((hash >> 24) as f32 / 255. - 0.5) * 0.6;
            let code = b'A' + (((hash & 65_535) * 8) >> 16) as u8;
            if card == 0 && !near {
                (0., 1.)
            } else if card == 0 && ((hash >> 16) & 255) as f32 / 255. < 0.3 {
                (0., grain)
            } else {
                (formulas.get(&code).map_or(0., |letter| letter.ink(uv, gradient(dx), gradient(dy))), grain)
            }
        };
        for sum in [1., 2., 0.5, if step % 5 == 0 { 0. } else { 1. }] {
            let shares = random.point(1.);
            let inverse = if sum > 0. { 1. / sum } else { 0. };
            let (dx, dy) = (scale(wx, inverse), scale(wy, inverse));
            let (ink, grain) = marks(shares, dx, dy);
            assert_eq!(triangle.marks(shares, dx, dy, None, [0.; 3], [0.; 3]), (ink, grain), "{step}");
            let base = [1., 0.5, 0.25];
            let point = GlyphPoint {
                shares,
                sum,
                wx,
                wy,
                base,
                occlusion: 1.,
                world: [0.; 3],
                normal: [0., 1., 0.],
                turned: false,
            };
            let expected = base.map(|v| v * grain * (0.2 + (1. - 0.2) * ink));
            assert_eq!(triangle.color(&View::default(), None, point), expected, "{step}, sum {sum}");
            inks.insert(ink.to_bits());
        }
    }
    assert!(inks.len() > 1_000, "{}", inks.len());
}

#[test]
fn a_mask_fails_closed_and_blurs_stripes_at_a_distance() {
    assert!(Glyph::new(&[255]).is_err());
    let stripes: Vec<u8> = (0..Glyph::WIDTH * Glyph::HEIGHT).map(|i| if i % 2 == 0 { 0 } else { 255 }).collect();
    let mask = Glyph::new(&stripes).unwrap();
    let still = [0.; 2];
    assert_eq!(mask.ink(still, still, still), 0.);
    assert_eq!(mask.ink([1., 1.], still, still), 1.);
    assert!((mask.ink(still, [1., 0.], [0., 1.]) - 0.625).abs() < 0.01);
    assert_eq!(mask.ink(still, still, [0., 4. / Glyph::HEIGHT as f32]), 0.);
    assert_eq!(mask.ink([f32::NAN, 0.], still, still), 0.);
    assert_eq!(mask.ink(still, still, [0., f32::INFINITY]), 0.);
}
