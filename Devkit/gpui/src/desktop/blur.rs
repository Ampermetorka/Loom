use std::{f32::consts::PI, ops::Range};

pub const REACH: f32 = 3.;
const CELLS_PER_SIGMA: f32 = 4.;
const MAX_CELLS: f32 = 512.;
const WHOLE: f32 = 8_388_608.;

pub const SOURCE_SIDE: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub frame: [f32; 2],
    pub picture: [f32; 4],
}

pub struct Blurred {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Shape {
    pub fn new(frame: [f32; 2], picture: [f32; 4], sigma: f32) -> Option<Self> {
        let rounded = |v: f32| (v / sigma * 256.).round() / 256.;
        let shape = Self { frame: frame.map(rounded), picture: picture.map(rounded) };
        let sizes = [shape.frame[0], shape.frame[1], shape.picture[2], shape.picture[3]];
        let drawable = sigma > 0. && sizes.iter().all(|v| *v > 0.) && shape.picture.iter().chain(&shape.frame).all(|v| v.is_finite());
        (drawable && shape.frame[0].max(shape.frame[1]) + 2. * REACH <= 2. * MAX_CELLS).then_some(shape)
    }
}

pub fn reduce(source: &[[u8; 4]], size: (u32, u32), premultiplied: bool) -> (u32, u32, Vec<u8>) {
    reduce_to(SOURCE_SIDE, source, size, premultiplied)
}

pub fn reduce_to(most: u32, source: &[[u8; 4]], size: (u32, u32), premultiplied: bool) -> (u32, u32, Vec<u8>) {
    if size.0 > 0 && size.1 > 0 && size.0.max(size.1) <= most {
        let pixels = &source[..size.0 as usize * size.1 as usize];
        let out = if premultiplied {
            pixels.as_flattened().to_vec()
        } else {
            pixels.iter().map(|pixel| {
                let a = u32::from(pixel[3]);
                let channel = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
                [channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), pixel[3]]
            }).collect::<Vec<_>>().into_flattened()
        };
        return (size.0, size.1, out);
    }
    if premultiplied { reduce_pixels::<true>(most, source, size) } else { reduce_pixels::<false>(most, source, size) }
}

fn reduce_pixels<const PREMULTIPLIED: bool>(most: u32, source: &[[u8; 4]], size: (u32, u32)) -> (u32, u32, Vec<u8>) {
    let shrink = |side: u32| ((u64::from(side) * u64::from(most) / u64::from(size.0.max(size.1).max(most))) as u32).max(1);
    let (width, height) = (shrink(size.0), shrink(size.1));
    let span = |index: u32, count: u32, side: u32| {
        let at = |i: u32| (u64::from(i) * u64::from(side) / u64::from(count)) as usize;
        at(index)..at(index + 1)
    };
    let columns: Vec<_> = (0..width).map(|x| span(x, width, size.0)).collect();
    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    let mut sums = vec![[0_u32; 4]; width as usize];
    for y in 0..height {
        let rows = span(y, height, size.1);
        sums.fill([0; 4]);
        for row in rows.clone() {
            let pixels = &source[row * size.0 as usize..];
            for (column, sum) in columns.iter().zip(&mut sums) {
                for pixel in &pixels[column.clone()] {
                    if PREMULTIPLIED {
                        for (total, channel) in sum.iter_mut().zip(pixel) {
                            *total += u32::from(*channel);
                        }
                    } else {
                        let alpha = u32::from(pixel[3]);
                        for (total, channel) in sum.iter_mut().zip(&pixel[..3]) {
                            *total += (u32::from(*channel) * alpha + 127) / 255;
                        }
                        sum[3] += alpha;
                    }
                }
            }
        }
        for (sum, column) in sums.iter().zip(&columns) {
            let count = rows.len() as u32 * column.len() as u32;
            out.extend(sum.map(|total| ((total + count / 2) / count.max(1)) as u8));
        }
    }
    (width, height, out)
}

fn overlap(low: f32, high: f32, index: usize) -> f32 {
    (high.min(index as f32 + 1.) - low.max(index as f32)).max(0.)
}

fn kernel(sigma: f32) -> Vec<f32> {
    let radius = (sigma * REACH).ceil() as i32;
    let weight = |i: i32| (-((i * i) as f32) / (2. * sigma * sigma)).exp() / ((2. * PI).sqrt() * sigma);
    let weights: Vec<f32> = (-radius..=radius).map(weight).collect();
    let sum: f32 = weights.iter().sum();
    weights.iter().map(|w| w / sum).collect()
}

fn add(sums: &mut [[f32; 4]], cells: &[[f32; 4]], weight: f32) {
    for (sum, cell) in sums.as_flattened_mut().iter_mut().zip(cells.as_flattened()) {
        *sum += cell * weight;
    }
}

fn smooth_rows(cells: &mut [[f32; 4]], width: usize, lit: Range<usize>, kernel: &[f32]) {
    let radius = kernel.len() / 2;
    let mut sums = vec![[0.; 4]; width];
    for cells in cells.chunks_exact_mut(width) {
        sums.fill([0.; 4]);
        for (i, weight) in kernel.iter().enumerate() {
            let from = lit.start.max(i.saturating_sub(radius));
            if let (Some(sums), Some(cells)) = (sums.get_mut(from + radius - i..), cells.get(from..lit.end)) {
                add(sums, cells, *weight);
            }
        }
        cells.copy_from_slice(&sums);
    }
}

fn smooth_columns(cells: &[[f32; 4]], width: usize, lit: Range<usize>, kernel: &[f32], mut done: impl FnMut(&[[f32; 4]])) {
    let radius = kernel.len() / 2;
    let mut sums = vec![[0.; 4]; width];
    for y in 0..cells.len() / width {
        sums.fill([0.; 4]);
        for (i, weight) in kernel.iter().enumerate() {
            if let Some(row) = (y + i).checked_sub(radius).filter(|row| lit.contains(row)) {
                add(&mut sums, &cells[row * width..][..width], *weight);
            }
        }
        done(&sums);
    }
}

fn nearest(v: f32) -> f32 {
    let even = v + WHOLE - WHOLE;
    even + if v - even >= 0.5 { 1. } else { 0. }
}

pub fn blur(source: &[[u8; 4]], size: (u32, u32), premultiplied: bool, shape: Shape) -> Option<Blurred> {
    let Shape { frame: [w, h], picture: [px, py, pw, ph] } = shape;
    let (columns, rows) = (size.0 as usize, size.1 as usize);
    if columns == 0 || rows == 0 || source.len() < columns * rows {
        return None;
    }
    let reach = REACH;
    let cell = (1. / CELLS_PER_SIGMA).max((w.max(h) + 2. * reach) / MAX_CELLS);
    let (width, height) = (((w + 2. * reach) / cell).ceil() as usize, ((h + 2. * reach) / cell).ceil() as usize);
    let (step_x, step_y) = ((w + 2. * reach) / width as f32, (h + 2. * reach) / height as f32);
    let (scale_x, scale_y) = (columns as f32 / pw, rows as f32 / ph);
    let span = |index: usize, step: f32, limit: f32, start: f32, length: f32, scale: f32, count: usize| {
        let low = (index as f32 * step - reach).max(0.).max(start);
        let high = ((index as f32 + 1.) * step - reach).min(limit).min(start + length);
        (high > low).then(|| {
            let (low, high) = ((low - start) * scale, ((high - start) * scale).min(count as f32));
            (low, high, (high - low) / (step * scale))
        })
    };
    let mut weights = Vec::new();
    let mut across = Vec::with_capacity(width);
    for x in 0..width {
        let Some((left, right, part)) = span(x, step_x, w, px, pw, scale_x, columns) else { continue };
        let (first, from) = (left as usize, weights.len());
        weights.extend((first..(right.ceil() as usize).min(columns)).map(|sx| overlap(left, right, sx)));
        across.push((x, first, from..weights.len(), part));
    }
    let lit = across.first().map_or(0, |first| first.0)..across.last().map_or(0, |last| last.0 + 1);
    let mut cells = vec![[0.; 4]; width * height];
    let mut lines = 0..0;
    for y in 0..height {
        let Some((top, bottom, part_y)) = span(y, step_y, h, py, ph, scale_y, rows) else { continue };
        lines = if lines.is_empty() { y } else { lines.start }..y + 1;
        for (x, first, part, part_x) in &across {
            let (mut sum, mut total) = ([0.; 4], 0.);
            for sy in top as usize..(bottom.ceil() as usize).min(rows) {
                let row = overlap(top, bottom, sy);
                for (pixel, column) in source[sy * columns + first..].iter().zip(&weights[part.clone()]) {
                    let weight = row * column;
                    let pixel = pixel.map(f32::from);
                    let alpha = if premultiplied { 1. } else { pixel[3] / 255. };
                    for (i, part) in [alpha, alpha, alpha, 1.].into_iter().enumerate() {
                        sum[i] += pixel[i] * part * weight;
                    }
                    total += weight;
                }
            }
            if total > 0. {
                cells[y * width + x] = sum.map(|v| v / total * part_x * part_y);
            }
        }
    }
    smooth_rows(&mut cells[lines.start * width..lines.end * width], width, lit, &kernel(1. / step_x));
    let mut pixels = vec![0; cells.len() * 4];
    let mut rows = pixels.as_chunks_mut::<4>().0.iter_mut();
    smooth_columns(&cells, width, lines, &kernel(1. / step_y), |row| {
        for (cell, pixel) in row.iter().zip(&mut rows) {
            let alpha = nearest(cell[3]).min(255.);
            *pixel = cell.map(|v| (nearest(v).min(alpha) + WHOLE).to_bits() as u8);
        }
    });
    Some(Blurred { width: width as u32, height: height as u32, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(b: &Blurred, x: f32, y: f32, sigma: f32) -> [u8; 4] {
        let reach = REACH * sigma;
        let across = |v: f32, count: u32| (((v + reach) / (100. + 2. * reach) * count as f32) as u32).min(count - 1);
        let i = (across(y, b.height) * b.width + across(x, b.width)) as usize * 4;
        [b.pixels[i], b.pixels[i + 1], b.pixels[i + 2], b.pixels[i + 3]]
    }

    #[test]
    fn a_flat_picture_keeps_its_color_and_fades_at_the_edge() {
        let source = vec![[200, 100, 50, 255]; 64];
        let shape = Shape::new([100., 100.], [0., 0., 100., 100.], 10.).unwrap();
        let b = blur(&source, (8, 8), false, shape).unwrap();
        assert_eq!(at(&b, 50., 50., 10.), [200, 100, 50, 255]);
        let edge = at(&b, 0.1, 50., 10.)[3];
        assert!((110..=145).contains(&edge), "{edge}");
        assert!(at(&b, -28., 50., 10.)[3] < 4);
        assert!(at(&b, 20., 50., 10.)[3] > 245);
    }

    #[test]
    fn whole_rows_add_up_like_single_cells() {
        let cell = |i: usize| [i * 37 % 256, i * 91 % 211, i * 53 % 199, i * 17 % 256].map(|v| v as f32 / 1.7);
        for (width, height, sigma, lit, lines) in [(40, 23, 4., 0..40, 0..23), (7, 5, 4., 2..6, 1..4), (1, 9, 1.3, 0..1, 8..9), (30, 1, 2.6, 20..30, 0..1), (50, 9, 4., 0..3, 0..2), (9, 9, 4., 0..0, 0..0)] {
            let filled = |i: usize| lit.contains(&(i % width)) && lines.contains(&(i / width));
            let cells: Vec<_> = (0..width * height).map(|i| if filled(i) { cell(i) } else { [0.; 4] }).collect();
            let kernel = kernel(sigma);
            let radius = kernel.len() / 2;
            let sum = |x: usize, y: usize, across: bool| {
                kernel.iter().enumerate().fold([0.; 4], |sum: [f32; 4], (i, weight)| {
                    let (sx, sy) = if across { ((x + i).checked_sub(radius), Some(y)) } else { (Some(x), (y + i).checked_sub(radius)) };
                    let Some((sx, sy)) = sx.zip(sy).filter(|(sx, sy)| *sx < width && *sy < height) else { return sum };
                    std::array::from_fn(|c| sum[c] + cells[sy * width + sx][c] * weight)
                })
            };
            let all = |across: bool| (0..width * height).map(|i| sum(i % width, i / width, across)).collect::<Vec<_>>();
            let (mut across, mut down) = (cells.clone(), Vec::new());
            smooth_rows(&mut across, width, lit.clone(), &kernel);
            smooth_columns(&cells, width, lines.clone(), &kernel, |row| down.extend_from_slice(row));
            assert_eq!(across, all(true));
            assert_eq!(down, all(false));
        }
    }

    #[test]
    fn halves_are_rounded_up() {
        for v in [0., 0.25, 0.499_999_97, 0.5, 0.75, 1.499_999_9, 1.5, 126.5, 127.499_99, 254.5, 255., 255.000_02] {
            assert_eq!(nearest(v), v.round(), "{v}");
        }
    }

    #[test]
    fn two_halves_meet_softly_and_the_crop_is_kept() {
        let source: Vec<_> = (0..256).map(|i| if i % 16 < 8 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
        let whole = Shape::new([100., 100.], [0., 0., 100., 100.], 5.).unwrap();
        let b = blur(&source, (16, 16), false, whole).unwrap();
        let middle = at(&b, 50., 50., 5.);
        assert!((100..=155).contains(&middle[0]) && (100..=155).contains(&middle[2]), "{middle:?}");
        assert_eq!(at(&b, 25., 50., 5.), [255, 0, 0, 255]);
        let cropped = blur(&source, (16, 16), false, Shape::new([100., 100.], [-200., -100., 300., 300.], 5.).unwrap()).unwrap();
        assert_eq!(at(&cropped, 50., 50., 5.), [0, 0, 255, 255]);
    }

    #[test]
    fn clear_pixels_do_not_darken_their_neighbors() {
        let source: Vec<_> = (0..256).map(|i| if i % 16 < 8 { [255, 255, 255, 255] } else { [0, 0, 0, 0] }).collect();
        let b = blur(&source, (16, 16), false, Shape::new([100., 100.], [0., 0., 100., 100.], 5.).unwrap()).unwrap();
        for pixel in b.pixels.as_chunks::<4>().0 {
            assert!(pixel[0].abs_diff(pixel[3]) <= 1, "{pixel:?}");
        }
    }

    #[test]
    fn the_result_stays_small_and_bad_shapes_are_refused() {
        let source = vec![[1, 2, 3, 255]; 4];
        let shape = Shape::new([900., 40.], [0., 0., 900., 40.], 1.).unwrap();
        let b = blur(&source, (2, 2), false, shape).unwrap();
        assert!(b.width <= 513 && b.height <= 513);
        assert!(blur(&source, (3, 2), false, shape).is_none());
        for (frame, sigma) in [([90., 40.], 0.), ([90., 40.], f32::NAN), ([0., 5.], 1.), ([f32::INFINITY, 5.], 1.), ([9000., 5.], 1.)] {
            assert_eq!(Shape::new(frame, [0., 0., 90., 40.], sigma), None);
        }
    }

    #[test]
    fn a_scaled_view_asks_for_the_same_blur() {
        let shape = Shape::new([380., 380.], [-10., 0., 400., 380.], 44.);
        for scale in [0.5, 1.03, 2., 2.7] {
            assert_eq!(Shape::new([380. * scale; 2], [-10. * scale, 0., 400. * scale, 380. * scale], 44. * scale), shape);
        }
    }

    #[test]
    fn unscaled_images_keep_only_the_requested_pixels() {
        let source = [[255, 100, 0, 128], [3, 5, 7, 0], [1, 2, 3, 4]];
        assert_eq!(reduce(&source, (2, 1), true), (2, 1, vec![255, 100, 0, 128, 3, 5, 7, 0]));
        assert_eq!(reduce(&source, (2, 1), false), (2, 1, vec![128, 50, 0, 128, 0, 0, 0, 0]));
    }

    #[test]
    fn odd_dimensions_keep_the_last_block_and_alpha_rounding() {
        let source: Vec<_> = (0..513 * 2).map(|i| {
            if i % 513 == 512 { [0, 0, 0, 0] } else if i < 513 { [100, 0, 50, 128] } else { [0, 50, 60, 64] }
        }).collect();
        for (premultiplied, interior, edge) in [(true, [50, 25, 55, 96], [25, 13, 28, 48]), (false, [25, 7, 20, 96], [13, 3, 10, 48])] {
            let (width, height, result) = reduce(&source, (513, 2), premultiplied);
            assert_eq!((width, height, result.len()), (512, 1, 512 * 4));
            assert!(result[..511 * 4].as_chunks::<4>().0.iter().all(|pixel| *pixel == interior));
            assert_eq!(result[511 * 4..], edge);
        }
    }

    #[test]
    fn requested_reduction_limit_controls_both_paths() {
        let source = [[255, 0, 0, 128], [0, 200, 0, 128], [0, 0, 100, 255], [0, 0, 0, 0]];
        assert_eq!(reduce_to(2, &source, (2, 2), true), (2, 2, source.as_flattened().to_vec()));
        assert_eq!(reduce_to(1, &source, (2, 2), true), (1, 1, vec![64, 50, 25, 128]));
        assert_eq!(reduce_to(1, &source, (2, 2), false), (1, 1, vec![32, 25, 25, 128]));
    }

    #[test]
    fn a_large_picture_is_reduced_evenly() {
        let source: Vec<_> = (0..1500 * 700).map(|i| if i % 1500 < 750 { [200, 0, 0, 200] } else { [0, 0, 100, 255] }).collect();
        let (width, height, pixels) = reduce(&source, (1500, 700), true);
        assert_eq!((width, height, pixels.len()), (512, 238, 512 * 238 * 4));
        assert_eq!(pixels[..4], [200, 0, 0, 200]);
        assert_eq!(pixels[511 * 4..512 * 4], [0, 0, 100, 255]);
        assert_eq!(reduce(&source[..6], (3, 2), true).2, source[..6].as_flattened());
        assert_eq!(reduce(&[[255, 100, 0, 128]], (1, 1), false).2, [128, 50, 0, 128]);
    }
}
