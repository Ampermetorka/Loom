use super::{
    shade::Content,
    shader::{Arguments, positive},
};
use std::array::from_fn;

const FINEST: f32 = 32.;
const TAILS: f32 = 3.;

pub fn finest(arguments: &Arguments) -> f32 {
    let [radius, sigma, ..] = arguments[0];
    FINEST / radius.abs().max(sigma).max(f32::MIN_POSITIVE)
}

fn spread(plane: &[u8], columns: usize, reach: usize) -> Vec<u8> {
    let (width, rows) = (columns + 2 * reach, plane.len() / columns);
    let mut levels = vec![vec![0; width * rows]];
    for (padded, row) in levels[0].chunks_exact_mut(width).zip(plane.chunks_exact(columns)) {
        padded[reach..reach + columns].copy_from_slice(row);
    }
    let half = |down: usize| (reach * (reach + 1) - down * down).isqrt();
    while 2 << (levels.len() - 1) <= 2 * reach + 1 {
        let (known, step) = (&levels[levels.len() - 1], 1 << (levels.len() - 1));
        let mut next = known.clone();
        for (next, known) in next.chunks_exact_mut(width).zip(known.chunks_exact(width)) {
            for (next, further) in next.iter_mut().zip(&known[step..]) {
                *next = (*next).max(*further);
            }
        }
        levels.push(next);
    }
    let mut out = vec![0; plane.len()];
    for (y, out) in out.chunks_exact_mut(columns).enumerate() {
        for from in y.saturating_sub(reach)..(y + reach + 1).min(rows) {
            let half = half(from.abs_diff(y));
            let level = (2 * half + 1).ilog2() as usize;
            let row = &levels[level][from * width..][..width];
            let (left, right) = (&row[reach - half..], &row[reach + half + 1 - (1 << level)..]);
            for ((out, left), right) in out.iter_mut().zip(left).zip(right) {
                *out = (*out).max(*left).max(*right);
            }
        }
    }
    out
}

fn grown(plane: &[u8], columns: usize, radius: f32) -> Vec<f32> {
    let part = radius.fract();
    let [near, far] = [radius.floor(), radius.ceil()].map(|reach| spread(plane, columns, reach as usize));
    near.iter().zip(&far).map(|(near, far)| f32::from(*near) * (1. - part) + f32::from(*far) * part).collect()
}

fn shrunk(plane: &[u8], columns: usize, radius: f32) -> Vec<f32> {
    let (margin, rows) = (radius.ceil() as usize, plane.len() / columns);
    let width = columns + 2 * margin;
    let mut holes = vec![255; width * (rows + 2 * margin)];
    for (holes, row) in holes.chunks_exact_mut(width).skip(margin).zip(plane.chunks_exact(columns)) {
        for (hole, alpha) in holes[margin..].iter_mut().zip(row) {
            *hole = 255 - alpha;
        }
    }
    let holes = grown(&holes, width, radius);
    holes.chunks_exact(width).skip(margin).take(rows).flat_map(|row| row[margin..margin + columns].iter().map(|hole| 255. - hole)).collect()
}

fn add(sums: &mut [f32], row: &[f32], share: f32) {
    for (sum, v) in sums.iter_mut().zip(row) {
        *sum += v * share;
    }
}

fn soften(plane: &[f32], columns: usize, sigma: f32) -> Vec<f32> {
    let reach = (TAILS * sigma).ceil() as usize;
    let weights: Vec<_> = (0..=2 * reach).map(|i| (-0.5 * ((i as f32 - reach as f32) / sigma).powi(2)).exp()).collect();
    let total: f32 = weights.iter().sum();
    let shares = || weights.iter().map(|weight| weight / total).enumerate();
    let mut across = vec![0.; plane.len()];
    for (sums, row) in across.chunks_exact_mut(columns).zip(plane.chunks_exact(columns)) {
        for (i, share) in shares() {
            let (skip, start) = (reach.saturating_sub(i), i.saturating_sub(reach));
            if let (Some(sums), Some(row)) = (sums.get_mut(skip..), row.get(start..)) {
                add(sums, row, share);
            }
        }
    }
    let mut out = vec![0.; plane.len()];
    for (y, sums) in out.chunks_exact_mut(columns).enumerate() {
        for (i, share) in shares() {
            if let Some(row) = (y + i).checked_sub(reach).and_then(|from| across.get(from * columns..)?.get(..columns)) {
                add(sums, row, share);
            }
        }
    }
    out
}

pub fn draw(content: &Content<'_>, arguments: &Arguments) -> Vec<u8> {
    let density = (content.density[0] * content.density[1]).sqrt();
    let [radius, sigma, gain, bias] = arguments[0];
    let [radius, sigma] = [radius.abs(), sigma].map(|v| (v * density).clamp(0., 2. * FINEST));
    let plane: Vec<_> = content.pixels.iter().map(|pixel| pixel[3]).collect();
    let plane = if radius <= 0. {
        plane.iter().map(|alpha| f32::from(*alpha)).collect()
    } else if arguments[0][0] > 0. {
        grown(&plane, content.columns, radius)
    } else {
        shrunk(&plane, content.columns, radius)
    };
    let plane = if sigma > 0.01 { soften(&plane, content.columns, sigma) } else { plane };
    let ([r, g, b, a], inverted, gain) = (arguments[1], arguments[2][0] > 0., positive(gain, 1.));
    let mut out = Vec::with_capacity(plane.len() * 4);
    for alpha in plane {
        let cover = (alpha / 255. * gain + bias).clamp(0., 1.);
        let cover = a * if inverted { 1. - cover } else { cover };
        let [r, g, b, a]: [u8; 4] = from_fn(|i| ([r, g, b, 1.][i] * cover * 255. + 0.5) as u8);
        out.extend([r.min(a), g.min(a), b.min(a), a]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 41;
    const WHITE: [f32; 4] = [1.; 4];

    fn alphas(look: [f32; 4], tint: [f32; 4], invert: f32, inside: impl Fn(usize, usize) -> bool) -> Vec<[u8; 4]> {
        let pixels: Vec<_> = (0..SIDE * SIDE).map(|i| if inside(i % SIDE, i / SIDE) { [0, 90, 0, 255] } else { [0; 4] }).collect();
        let content = Content { pixels: &pixels, columns: SIDE, rows: SIDE, origin: [0.; 2], density: [2.; 2] };
        let mut arguments = [[0.; 4]; 8];
        arguments[..3].copy_from_slice(&[look, tint, [invert, 0., 0., 0.]]);
        draw(&content, &arguments).as_chunks::<4>().0.to_vec()
    }

    fn square(x: usize, y: usize) -> bool {
        (15..26).contains(&x) && (15..26).contains(&y)
    }

    fn area(shown: &[[u8; 4]]) -> f32 {
        shown.iter().map(|pixel| f32::from(pixel[3]) / 255.).sum()
    }

    #[test]
    fn a_radius_grows_and_shrinks_the_outline() {
        let at = |shown: &[[u8; 4]], x: usize, y: usize| shown[y * SIDE + x][3];
        let grown = alphas([4., 0., 0., 0.], WHITE, 0., square);
        assert_eq!([6, 7, 33, 34].map(|x| at(&grown, x, 20)), [0, 255, 255, 0]);
        assert_eq!((at(&grown, 9, 9), at(&grown, 8, 8)), (255, 0));
        let half = alphas([0.25, 0., 0., 0.], WHITE, 0., square);
        assert_eq!([13, 14, 15].map(|x| at(&half, x, 20)), [0, 128, 255]);
        let shrunk = alphas([-2., 0., 0., 0.], WHITE, 0., square);
        assert_eq!([18, 19, 21, 22].map(|x| at(&shrunk, x, 20)), [0, 255, 255, 0]);
        assert_eq!(area(&alphas([-3., 0., 0., 0.], WHITE, 0., square)), 0.);
        let full = alphas([-1., 0., 0., 0.], WHITE, 0., |_, _| true);
        assert_eq!([1, 2, 38, 39].map(|x| at(&full, x, 20)), [0, 255, 255, 0]);
    }

    #[test]
    fn a_large_disc_is_round() {
        let shown = alphas([8., 0., 0., 0.], WHITE, 0., |x, y| (x, y) == (20, 20));
        let wanted = std::f32::consts::PI * 16.5 * 16.5;
        assert!((area(&shown) - wanted).abs() < 0.03 * wanted, "{} {wanted}", area(&shown));
    }

    #[test]
    fn a_blur_keeps_the_area_and_a_threshold_restores_the_edge() {
        let soft = alphas([0., 1., 0., 0.], WHITE, 0., square);
        assert!((area(&soft) - 121.).abs() < 1., "{}", area(&soft));
        assert!((90..165).contains(&soft[20 * SIDE + 15][3]));
        let cut = alphas([0., 1., 255., 0.5 - 0.5 * 255.], WHITE, 0., square);
        assert!(cut[20 * SIDE + 15][3] == 255 && cut[20 * SIDE + 14][3] == 0 && cut[15 * SIDE + 15][3] == 0);
    }

    #[test]
    fn the_silhouette_takes_one_color_and_can_be_inverted() {
        let tint = [1., 0.5, 0., 0.5];
        let shown = alphas([0.; 4], tint, 0., square);
        assert_eq!((shown[20 * SIDE + 20], shown[0]), ([128, 64, 0, 128], [0; 4]));
        let inverted = alphas([0.; 4], tint, 1., square);
        assert_eq!((inverted[20 * SIDE + 20], inverted[0]), ([0; 4], [128, 64, 0, 128]));
    }

    #[test]
    fn a_large_radius_lowers_the_resolution() {
        let look = |radius: f32, sigma: f32| finest(&[[radius, sigma, 0., 0.], [0.; 4], [0.; 4], [0.; 4], [0.; 4], [0.; 4], [0.; 4], [0.; 4]]);
        assert_eq!((look(-64., 8.), look(2., 64.)), (0.5, 0.5));
        assert!(look(0., 0.) > 1e6);
    }
}
