use super::*;
use crate::views::{look_at, ortho, perspective, product};
use crate::{GrassBlade, Matrix};

const WIDTH: usize = 200;
const HEIGHT: usize = 120;
const SIZE: [f32; 2] = [WIDTH as f32, HEIGHT as f32];
const LETTERS: &[u8; 6] = b"/|,_#x";

fn mask(letter: u8) -> Glyph {
    let ink = |u: f32, v: f32| match letter {
        b'/' => (u - 0.85 + v * 0.75).abs() < 0.05 && v > 0.14 && v < 0.84,
        b'|' => (u - 0.5).abs() < 0.06 && v > 0.1 && v < 0.92,
        b',' => (u - 0.5).abs() < 0.06 && v > 0.66 && v < 0.86,
        b'_' => v > 0.97 || u < 0.03 && v < 0.02,
        b'#' => (u * 3.).fract() < 0.2 || (v * 4.).fract() < 0.2,
        _ => true,
    };
    let pixel = |i: usize| {
        let (x, y) = ((i % Glyph::WIDTH) as f32 + 0.5, (i / Glyph::WIDTH) as f32 + 0.5);
        if ink(x / Glyph::WIDTH as f32, y / Glyph::HEIGHT as f32) { 255 } else { 0 }
    };
    Glyph::new(&(0..Glyph::WIDTH * Glyph::HEIGHT).map(pixel).collect::<Vec<u8>>()).unwrap()
}

fn numbers(mut state: u32) -> impl FnMut(f32, f32) -> f32 {
    move |low, high| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + (high - low) * (state >> 8) as f32 / 16_777_216.
    }
}

fn card(origin: [f32; 3], across: [f32; 3], down: [f32; 3], view_proj: Matrix) -> Option<Card> {
    let shape = Shape { origin, across, down, tint: [1.; 3], surface: 0, key: 0, share: 1. };
    Card::project(shape, &View { view_proj, ..Default::default() }, [WIDTH, HEIGHT]).map(|(card, _)| card)
}

fn drawn(card: &Card, glyph: &Glyph, x: usize, y: usize) -> bool {
    let at = add(add(card.base, scale(card.dy, y as f32)), scale(card.dx, x as f32));
    let center = add(at, scale(add(card.dx, card.dy), 0.5));
    glyph.covers([center[0] / center[2], center[1] / center[2]], card.filter)
        && SAMPLES.iter().any(|&[sx, sy]| {
            let [u, v, q, _] = add(at, add(scale(card.dx, sx), scale(card.dy, sy)));
            u >= 0. && u < q && v >= 0. && v < q
        })
}

fn columns(card: &Card, glyph: &Glyph, y: usize) -> Range<usize> {
    let row = add(card.base, scale(card.dy, y as f32));
    Rows::new(card, SIZE).columns(card, row, glyph.spans(card.filter.level))
}

fn within(columns: &Range<usize>, card: &Card) -> bool {
    columns.is_empty() || columns.start >= card.left && columns.end <= card.right
}

#[test]
fn rows_hold_every_pixel_of_a_blade() {
    let mut number = numbers(1);
    let glyphs = LETTERS.map(mask);
    let around = product(perspective(1.2, SIZE[0] / SIZE[1], 0.05, 100.), look_at([0., 0.5, 0.], [1., 0.4, -4.]));
    let above = product(ortho(5., 3., 0.05, 100.), look_at([3., 9., 3.], [0.; 3]));
    let (mut found, mut across, mut visited, mut boxes) = ([0, 0], 0, 0, 0);
    for i in 0..1200 {
        let (glyph, is_above) = (&glyphs[i % glyphs.len()], i % 7 == 0);
        let reach = if i % 5 == 0 { 0.6 } else { 6. };
        let size = [0.05, 0.6, 1.5, 4.][i / 6 % 4];
        let root = [number(-reach, reach), number(-0.2, 0.2), number(-reach, reach)];
        let turn = number(-3.2, 3.2);
        let side = scale([turn.cos(), 0., turn.sin()], size * 0.625);
        let down = scale([number(-0.6, 0.6), number(-1.1, 0.2), number(-0.6, 0.6)], size);
        let Some(card) = card(sub(root, down), side, down, if is_above { above } else { around }) else { continue };
        across += usize::from(card.right - card.left == WIDTH && card.bottom - card.top == HEIGHT);
        for y in card.top..card.bottom {
            let columns = columns(&card, glyph, y);
            assert!(within(&columns, &card), "blade {i}");
            visited += columns.len();
            boxes += card.right - card.left;
            for x in (card.left..card.right).filter(|&x| drawn(&card, glyph, x, y)) {
                found[usize::from(is_above)] += 1;
                assert!(columns.contains(&x), "blade {i}, {x}, {y}");
            }
        }
    }
    assert!(found[0] > 10_000 && found[1] > 5000 && across > 20, "{found:?} {across}");
    assert!(visited * 4 < boxes, "{visited} of {boxes}");
}

#[test]
fn rows_of_a_card_on_its_side_stay_inside_its_box() {
    let glyph = mask(b'|');
    let mut projection = crate::IDENTITY;
    (projection[0][0], projection[1][1], projection[2][2]) = (2. / SIZE[0], 2. / SIZE[1], 0.001);
    for tilt in [0., 1e-16, -1e-16, 1e-20, -1e-20, 1e-38, -1e-38, 1., 1e20, -1e20, f32::INFINITY, f32::NAN] {
        let Some(card) = card([40., 30., 0.], [0., -50., 0.], [-80., 80. * tilt, 0.], projection) else {
            assert!(!tilt.is_finite(), "{tilt}");
            continue;
        };
        let mut found = 0;
        for y in card.top..card.bottom {
            let columns = columns(&card, &glyph, y);
            assert!(within(&columns, &card), "row {y}, tilt {tilt}");
            for x in (card.left..card.right).filter(|&x| drawn(&card, &glyph, x, y)) {
                found += 1;
                assert!(columns.contains(&x), "{x}, {y}, tilt {tilt}");
            }
        }
        assert!(tilt.abs() > 1. || found > 100, "{found}, tilt {tilt}");
    }
}

#[test]
fn rows_of_the_largest_numbers_stay_inside_their_box() {
    let glyph = mask(b'|');
    let mut card = card([-1., 1., 0.], [2., 0., 0.], [0., -2., 0.], crate::IDENTITY).unwrap();
    assert_eq!([card.left, card.right], [0, WIDTH]);
    let largest = f32::MAX / SIZE[0] * 0.9999;
    card.dy = [0.; 4];
    for size in [largest, largest / 2., 1e-30] {
        for step in 0..60 {
            let edge = SIZE[0] - 2. + step as f32 * 0.1;
            card.base = [-edge * 0.4 * size, 0., 0., 0.];
            card.dx = [0.4 * size, size, size, 0.];
            let columns = Rows::new(&card, SIZE).columns(&card, card.base, glyph.spans(0));
            assert!(within(&columns, &card), "size {size}, edge {edge}");
        }
    }
}

#[test]
fn cutting_the_rows_of_blades_keeps_the_picture() {
    let mut number = numbers(4);
    let blades = (0..8 * 8 * 14).map(|i| GrassBlade {
        root: [number(-4., 4.), 0., number(-4., 4.)],
        height: 0.7 * number(0.65, 1.35),
        color: 0xff00_ff00 | number(0., 128.) as u32,
        glyph: u32::from(LETTERS[i % LETTERS.len()]) | (number(0., 255.) as u32) << 24,
    });
    let mut scene = Scene::default();
    scene.detail.time = 0.3;
    scene.detail.masks = vec![None; 256];
    LETTERS.iter().for_each(|&letter| scene.detail.masks[usize::from(letter)] = Some(mask(letter)));
    scene.detail.grass = vec![GrassField { blades: blades.collect(), sway: 2., ..Default::default() }];
    scene.detail.pushers = vec![[1., 1., 2.]];
    for (eye, target) in [([0.2, 0.3, 0.1], [1., 0.3, -3.]), ([0., 2., 6.], [0.; 3]), ([0.5, 7., 0.4], [0.; 3])] {
        scene.view.eye = eye;
        scene.view.view_proj = product(perspective(1., SIZE[0] / SIZE[1], 0.05, 100.), look_at(eye, target));
        let mut frame = Frame::default();
        (frame.width, frame.height) = (WIDTH, HEIGHT);
        let mut cards = Cards::default();
        cards.prepare(&scene.detail, &scene.view, WIDTH, HEIGHT).unwrap();
        let area = WIDTH * HEIGHT.next_multiple_of(BAND);
        let pictures = [true, false].map(|cuts| {
            if !cuts {
                cards.cards.iter_mut().for_each(|card| card.rows = None);
            }
            let cut = cards.cards.iter().filter(|card| card.rows.is_some()).count();
            assert!(if cuts { cut > 20 } else { cut == 0 }, "{cut} from {eye:?}");
            let (mut depth, mut samples) = (vec![[1.; 4]; area], vec![[0; 4]; area]);
            let (mut plain, mut info) = (vec![1.; area], vec![[255, 0, 0, 128]; area]);
            let mut pixels = vec![0; area * 4];
            for top in (0..HEIGHT).step_by(BAND) {
                let part = top * WIDTH..(top + BAND) * WIDTH;
                cards.draw(&scene, &frame, top, &mut depth[part.clone()], &mut samples[part.clone()]);
                let colors = &mut pixels[part.start * 4..part.end * 4];
                cards.draw_ascii(&scene, &frame, top, &mut plain[part.clone()], &mut info[part], colors);
            }
            let is_green = |pixel: &[u8; 4]| pixel[1] > pixel[0].max(pixel[2]) && pixel[3] == 255;
            let drawn = |near: &[f32; 4], colors: &[u32; 4]| {
                near.iter().zip(colors).any(|(&z, color)| z != 1. && is_green(&color.to_le_bytes()))
            };
            assert!(depth.iter().zip(&samples).filter(|&(z, colors)| drawn(z, colors)).count() > 1000);
            let pairs = plain.iter().zip(pixels.as_chunks::<4>().0);
            assert!(pairs.filter(|&(&z, pixel)| z != 1. && is_green(pixel)).count() > 1000);
            (depth, samples, plain, info, pixels)
        });
        assert!(pictures[0] == pictures[1], "from {eye:?}");
    }
}

#[test]
fn huge_particles_stop_at_the_overdraw_limit() {
    let mut detail = Details { masks: vec![Some(mask(b'x')); 256], ..Default::default() };
    let mut number = numbers(5);
    let particle = |_| ParticleCard {
        centre: [number(-0.05, 0.05), number(-0.05, 0.05), number(-0.05, 0.05)],
        across: [5., 0., 0.],
        along: [0., 5., 0.],
        color: [1.; 3],
        code: b'x',
        lit: false,
        narrow: false,
    };
    detail.particles = (0..100).map(particle).collect();
    let eye = [0., 0., 10.];
    let view = View { eye, view_proj: product(ortho(1., 1., 0.1, 100.), look_at(eye, [0.; 3])), ..Default::default() };
    let mut cards = Cards::default();
    cards.prepare(&detail, &view, 2048, 2048).unwrap();
    assert_eq!(cards.cards.len(), 32);
}
