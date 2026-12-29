use super::*;
use crate::math::cross;
use crate::views::{Random, look_at, perspective, product};
use crate::{Renderer, lane::average};

fn turned(at: [f32; 3], degrees: [f32; 3], size: [f32; 3]) -> Matrix {
    let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|v| (v * (std::f32::consts::PI / 180.)).sin_cos());
    let sides = [
        [cy * cz, cy * sz, -sy],
        [sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy],
        [cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy],
    ];
    let column = |i: usize| {
        let [x, y, z] = scale(sides[i], size[i]);
        [x, y, z, 0.]
    };
    [column(0), column(1), column(2), [at[0], at[1], at[2], 1.]]
}

#[test]
fn a_picture_is_read_by_the_formula_of_one_pixel() {
    let mut random = Random(41);
    for _ in 0..200 {
        let (width, height) = (1 + random.below(9), 1 + random.below(9));
        let rgba: Vec<u8> = (0..width * height * 4).map(|_| random.below(256) as u8).collect();
        let picture = Texture::new(width, height, rgba.clone()).unwrap();
        for step in 0..400 {
            let mut uv = [random.number(-0.3, 1.3), random.number(-0.3, 1.3)];
            let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30][random.below(4)];
            match step % 16 {
                0 => uv[0] = odd,
                8 => uv[1] = if odd == 1e30 { -odd } else { odd },
                _ => {}
            }
            let expected: [f32; 4] = std::array::from_fn(|channel| {
                if !uv.iter().all(|v| v.is_finite()) {
                    return 0.;
                }
                let at = |v: f32, side: usize| (v * side as f32 - 0.5).clamp(0., (side - 1) as f32);
                let (x, y) = (at(uv[0], width), at(uv[1], height));
                let (left, top) = (x as usize, y as usize);
                let (across, down) = (x - left as f32, y - top as f32);
                let row = |y: usize| {
                    let color =
                        |x: usize| f32::from(rgba[(y.min(height - 1) * width + x.min(width - 1)) * 4 + channel]);
                    color(left) * (1. - across) + color(left + 1) * across
                };
                (row(top) * (1. - down) + row(top + 1) * down) / 255.
            });
            assert_eq!(picture.at_extent(uv, [width as f32, height as f32]), expected, "{uv:?}");
        }
    }
}

#[test]
fn a_bevel_bends_by_the_formula_and_leaves_pixels_of_other_sides() {
    let mut random = Random(43);
    let (mut kept, mut dropped) = (0, 0);
    for _ in 0..200 {
        let turn = random.point(180.);
        let size: [f32; 3] = std::array::from_fn(|_| random.number(0.2, 2.));
        let bend = Bend::new(turned(random.point(1.), turn, size), random.number(0.01, 0.6));
        let eye = random.point(4.);
        for _ in 0..200 {
            let at: [f32; 3] = random.point(1.);
            let reach = [at[0] * size[0] * 0.5, at[1] * size[1] * 0.5, at[2].abs() * size[0] * 0.5];
            let point = add(bend.centre, interpolate(bend.sides, reach));
            let offset = sub(point, bend.centre);
            let local = bend.sides.map(|side| dot(offset, side));
            let out: [f32; 3] = std::array::from_fn(|i| local[i] - local[i].clamp(-bend.core[i], bend.core[i]));
            let length = dot(out, out).sqrt();
            let n = if length > 1e-6 { out.map(|v| v / length) } else { [0., 0., 1.] };
            let view = unit(sub(eye, point));
            let own = n[2] + dot(bend.sides[2], view) + 0.008;
            let others = [(n[0], bend.sides[0]), (n[1], bend.sides[1])]
                .into_iter()
                .flat_map(|(facing, side)| [(facing, side), (-facing, scale(side, -1.))])
                .filter(|(facing, _)| *facing > 0.0005)
                .map(|(facing, side)| facing + dot(side, view) - own)
                .collect::<Vec<_>>();
            if others.iter().any(|v| v.abs() < 1e-4) {
                continue;
            }
            let found = bend.normal(point, eye);
            assert_eq!(found.is_some(), others.iter().all(|&v| v < 0.));
            let Some(found) = found else {
                dropped += 1;
                continue;
            };
            kept += 1;
            let gap = sub(found, interpolate(bend.sides, n));
            assert!(dot(gap, gap).sqrt() < 1e-5, "{found:?}");
        }
    }
    assert!(kept > 1000 && dropped > 1000, "{kept} {dropped}");
}

#[test]
fn panels_are_laid_over_each_other_sample_by_sample() {
    const SIDE: usize = 24;
    const SNAP: f32 = 1. / 256.;
    let mut random = Random(47);
    let mut renderer = Renderer::default();
    let mut scene = Scene::default();
    scene.view.eye = [0., 0., 3.];
    scene.view.view_proj = product(perspective(1., 1., 0.05, 100.), look_at(scene.view.eye, [0.; 3]));
    let (mut edges, mut hidden, mut laid) = (0, 0, 0);
    for round in 0..64 {
        let texels = (0..64).flat_map(|_| {
            let alpha = [0, 90, 255, 255][random.below(4)];
            [random.below(alpha + 1), random.below(alpha + 1), random.below(alpha + 1), alpha].map(|v| v as u8)
        });
        let picture = Texture::new(8, 8, texels.collect()).unwrap();
        let turn = [random.signed(80.), random.signed(80.), random.signed(180.)];
        let far = turned([0.; 3], turn, [random.number(1., 3.), random.number(1., 3.), 1.]);
        let nearer = if round % 4 == 1 {
            turned([12., 0., 1.], [0.; 3], [40., 40., 1.])
        } else {
            turned([0.1, 0.05, 0.4], turn, [1., 1.3, 1.])
        };
        let panels = [far, nearer].map(|world| Panel { world, ..Panel::new(picture.clone()) });
        scene.detail.panels = panels.to_vec();
        scene.view.background = random.next() as u32 | 0xff00_0000;
        let hit = |panel: &Panel, x: f32, y: f32| {
            let reach = 0.5_f32.tan();
            let ray = [(x / 12. - 1.) * reach, (1. - y / 12.) * reach, -1.];
            let [across, down, _, middle] = panel.world.map(xyz);
            let normal = cross(across, down);
            let away = dot(sub(middle, scene.view.eye), normal) / dot(ray, normal);
            let place = sub(add(scene.view.eye, scale(ray, away)), middle);
            (away, [dot(place, across) / dot(across, across), dot(place, down) / dot(down, down)])
        };
        for ascii in [false, true] {
            scene.view.ascii = ascii;
            let image = renderer.draw(&scene, SIDE, SIDE).unwrap();
            let spots: &[[f32; 2]] =
                if ascii { &[[0.5; 2]] } else { &[[0.375, 0.125], [0.875, 0.375], [0.125, 0.625], [0.625, 0.875]] };
            for (i, &pixel) in image.pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = ((i % SIDE) as f32, (i / SIDE) as f32);
                let mut samples = vec![(f32::INFINITY, scene.view.background); spots.len()];
                let (mut unsure, mut slack) = (false, 1.);
                for panel in &panels {
                    let away = hit(panel, x + 0.5, y + 0.5).0;
                    let [texel, right, below] = [[0., 0.], [SNAP, 0.], [0., SNAP]].map(|[dx, dy]| {
                        let [u, v] = hit(panel, x + 0.5 + dx, y + 0.5 + dy).1;
                        picture.at_extent([u + 0.5, 0.5 - v], [8.; 2])
                    });
                    let step = |i: usize| (right[i] - texel[i]).abs().max((below[i] - texel[i]).abs());
                    slack += (0..4).map(step).fold(0., f32::max) * 255.;
                    let mut covered = 0;
                    for (spot, sample) in spots.iter().zip(&mut samples) {
                        let (z, at) = hit(panel, x + spot[0], y + spot[1]);
                        let inside = at.iter().fold(0.5, |least, v| (0.5 - v.abs()).min(least));
                        unsure |= inside.abs() < 1e-3 || (z - sample.0).abs() < 1e-3 || inside > 0. && away <= 0.;
                        if inside > 0. {
                            covered += 1;
                            hidden += usize::from(z > sample.0);
                            if z < sample.0 && texel[3] >= 0.004 {
                                let under = sample.1.to_le_bytes().map(|v| f32::from(v) * (1. - texel[3]));
                                let color = std::array::from_fn(|i| (texel[i] * 255. + under[i] + 0.5) as u8);
                                *sample = (z, u32::from_le_bytes(color));
                            }
                        }
                    }
                    edges += usize::from(covered > 0 && covered < spots.len());
                }
                if unsure {
                    continue;
                }
                let color = if ascii { samples[0].1 } else { average(std::array::from_fn(|s| samples[s].1)) };
                laid += usize::from(color != scene.view.background);
                let expected = color.to_le_bytes();
                let gap = (0..4).map(|i| pixel[i].abs_diff(expected[i])).max().unwrap();
                assert!(f32::from(gap) <= slack, "{round} {x} {y} {pixel:?} {expected:?} {slack}");
            }
        }
    }
    assert!(edges > 1000 && hidden > 500 && laid > 20_000, "{edges} {hidden} {laid}");
}
