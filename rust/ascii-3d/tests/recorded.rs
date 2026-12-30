#![forbid(unsafe_code)]
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod noise;
mod random;
mod swift;

use loom_ascii_3d::{Analyzer, Cell, Composer, Config, Frame, Glyphs, Image, Masks};
use noise::{Noise, atlas};
use random::Random;
use std::fmt::Display;
use swift::Swift;

const COMMIT: &str = "d39f8946b03dd0a544263b80e981093441acbe01";
const TABLES: [u64; 3] = [0xa5c113d, 173, 598];
const IMAGES: u64 = 1731;

fn cells(cells: &[Cell]) -> Vec<u8> {
    let bytes = |c: &Cell| [c.ink[0], c.ink[1], c.ink[2], c.glyph, c.paper[0], c.paper[1], c.paper[2], c.mode];
    cells.iter().flat_map(bytes).collect()
}

fn check_table(
    swift: &mut Swift,
    name: impl Display,
    analyzer: &mut Analyzer,
    frame: &Frame<'_>,
    glyphs: Glyphs,
) -> [Vec<Cell>; 2] {
    let refused = frame.validate().is_err();
    let mut coarse = vec![Cell::default(); if refused { 0 } else { frame.cols * frame.rows }];
    let table = analyzer.analyze(frame, glyphs, Some(glyphs), &mut coarse);
    assert_eq!(table.is_err(), refused, "{name}");
    let (edges, detail) = table.map_or_else(|_| (Vec::new(), Vec::new()), |t| (t.edges.to_vec(), t.detail.to_vec()));
    swift.check(format!("{name}, edges"), &edges);
    swift.check(format!("{name}, cells"), &cells(&coarse));
    swift.check(format!("{name}, divided cells"), &cells(&detail));
    if !refused {
        let mut streamed = vec![Cell::default(); coarse.len()];
        analyzer.analyze_cells(frame, glyphs, &mut streamed).expect("cells alone");
        assert_eq!(streamed, coarse, "{name}, cells alone");
        let rows = analyzer.analyze_detail(frame, glyphs, Some(glyphs), &mut streamed).expect("one pass");
        assert_eq!(rows, detail, "{name}, divided cells of one pass");
        assert_eq!(streamed, coarse, "{name}, cells of one pass");
    }
    [coarse, detail]
}

#[test]
fn tables_are_the_same_as_in_swift() {
    let mut swift = Swift::new(include_bytes!("swift/tables.zlib"), &format!("{COMMIT} {TABLES:?}\n"));
    let mut analyzer = Analyzer::default();
    let mut check = |name: String, frame: &Frame<'_>, glyphs| {
        check_table(&mut swift, name, &mut analyzer, frame, glyphs);
    };
    let mut random = Random(TABLES[0]);
    for k in 0..3000 {
        let (cols, rows) = (1 + random.below(8), 1 + random.below(6));
        let aligned = k % 3 == 0;
        let width = if aligned { cols * 6 } else { cols + random.below(32) };
        let height = if aligned { rows * 8 } else { rows + random.below(24) };
        let mut noise = Noise::new(&mut random, [cols, rows], [width, height]);
        let cell = [2 + random.below(18), 2 + random.below(26)];
        let fine_level = 1 + random.below(4);
        let time = random.unit() * 32.;
        let (background, fog_color) = (random.below(1 << 24) as u32, random.below(1 << 24) as u32);
        if k % 5 != 0 {
            for (i, info) in noise.info.iter_mut().enumerate() {
                info[1] = (if k % 3 == 1 { k % 8 } else { (i / width + i % width / 3 + k) % 8 }) as u8;
                if k % 13 == 0 {
                    info[0] = 255;
                }
            }
        }
        if k % 7 == 0 {
            let gray = if k % 14 == 0 { 15 } else { 241 };
            noise.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[..3].fill(gray));
        }
        let mut config = Config { edges: k % 4 != 0, ..Config::default() };
        let palette: [u32; 16];
        if !aligned {
            config.animate = random.below(2) == 1;
            config.edge_threshold = random.unit().max(0.02);
            config.stars = random.unit() * 0.25;
            config.shade = random.unit();
            config.exposure = 0.05 + random.unit() * 3.;
            config.glow = random.unit() * 4.;
            config.quiet = random.unit();
            config.focus = random.unit();
            config.ground_dim = random.unit();
            config.hue_shift = random.unit();
            config.aerial = random.unit();
            if k % 2 == 0 {
                (config.fog, config.horizon) = (Some([2., 18.]), Some(0xff8040));
            }
            if k % 5 == 1 {
                (config.outline, config.outline_color) = (random.unit(), Some(0xbada55));
            }
            if k % 5 == 2 {
                palette = std::array::from_fn(|_| random.below(1 << 24) as u32);
                config.palette = &palette;
            }
        }
        let fine_rects = &[[0., 0., cols as f32, rows as f32]];
        let mut frame = Frame { cell, fine_level, fine_rects, time, background, fog_color, config, ..noise.frame() };
        if k % 2 == 0 {
            (frame.sets, frame.tints) = (&[[1., 0., 0., 1.]], &[]);
        }
        let none = Glyphs { ramp: 1, water: 1, grass: 1, stars: 1 };
        check(format!("random table {k}"), &frame, if k % 23 == 0 { none } else { Glyphs::default() });
    }

    let mut random = Random(TABLES[1]);
    for width in [1, 3, 4, 5, 31, 16384] {
        let mut noise = Noise::new(&mut random, [width, 1], [width, 1]);
        for (i, depth) in noise.depth.iter_mut().enumerate().step_by(4) {
            *depth = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY][i / 4 % 3];
        }
        let frame = Frame { cell: [32, 48], time: f32::NAN, ..noise.frame() };
        check(format!("row of {width}"), &frame, Glyphs::default());
    }
    for k in 0..10 {
        let mut noise = Noise::new(&mut random, [1, 1], [2, 1]);
        if k == 9 {
            noise.pixels.push(0);
        }
        let mut frame = noise.frame();
        match k {
            0 => (frame.width, frame.pixels, frame.depth, frame.info) = (0, &[], &[], &[]),
            1 => frame.height = 0,
            2 => frame.width = 16385,
            3 => frame.rows = 1000000,
            4 => frame.cols = 0,
            5 => frame.info = &frame.info[..1],
            6 => frame.depth = &[],
            7 => frame.cell[1] = 0,
            8 => (frame.config.edges, frame.depth) = (false, &[]),
            _ => {}
        }
        check(format!("unusual frame {k}"), &frame, Glyphs::default());
    }

    let mut random = Random(TABLES[2]);
    for k in 0..256 {
        let [w, h] = [1 + random.below(30), 1 + random.below(16)];
        let grid = [1 + random.below(w), 1 + random.below(h)];
        let mut noise = Noise::new(&mut random, grid, [w, h]);
        let (ramp, water, grass) = (1 + random.below(24), 1 + random.below(8), 1 + random.below(8));
        for i in 0..noise.info.len() {
            let (row, x) = (i / w, i % w);
            if row % 6 != 0 {
                noise.pixels.copy_within((i - w) * 4..(i - w) * 4 + 4, i * 4);
            }
            noise.info[i][1] = k as u8 % 8;
            noise.info[i][2] = 255;
            if k % 9 == 0 {
                noise.info[i][0] = 255;
            }
            if k % 7 == 0 {
                noise.depth[i] = 0.4 + x as f32 * 0.01 + row as f32 * 0.004142;
            }
        }
        let outline = if k % 5 == 0 { 0.75 } else { 0. };
        let config = Config { edges: k % 2 == 0, outline, stars: 0.25, ..Config::default() };
        let frame = Frame { sets: &[], tints: &[], config, ..noise.frame() };
        let grass = grass - usize::from(grass > 3);
        let glyphs = Glyphs { ramp: ramp as u8, water: water as u8, grass: grass as u8, stars: 2 };
        check(format!("custom letters {k}"), &frame, glyphs);
    }

    let one = Frame { width: 1, height: 1, cols: 1, rows: 1, tints: &[[0.; 4]], ..Frame::default() };
    let pair = Frame { width: 2, pixels: &[255, 0, 0, 255, 0, 0, 255, 255], info: &[[0; 4]; 2], ..one.clone() };
    let green = Frame { pixels: &[0, 255, 0, 255], depth: &[0.25], info: &[[128, 3, 0, 189]], ..one.clone() };
    let red = Frame { pixels: &[128, 0, 0, 255], depth: &[1.], info: &[[255, 0, 0, 128]], ..one.clone() };
    let white = Frame { pixels: &[255; 4], depth: &[0.6875], info: &[[73, 0, 0, 197]], ..one.clone() };
    let pink = Frame { pixels: &[234, 25, 132, 255], depth: &[0.5], info: &[[42, 0, 0, 128]], ..one };
    let shifted = |hue_shift| Frame { config: Config { hue_shift, ..Config::default() }, ..pink.clone() };
    let samples = [Frame { depth: &[0.5; 2], ..pair }, green, red, white, shifted(f32::NAN), shifted(0.375)];
    for (i, frame) in samples.iter().enumerate() {
        check(format!("sample {i}"), frame, Glyphs::default());
    }
    swift.finish();
}

#[test]
fn images_are_the_same_as_in_swift() {
    let mut swift = Swift::new(include_bytes!("swift/images.zlib"), &format!("{COMMIT} [{IMAGES}]\n"));
    let mut random = Random(IMAGES);
    let (mut analyzer, mut composer) = (Analyzer::default(), Composer::default());
    for k in 0..500 {
        let (cols, rows) = (1 + random.below(8), 1 + random.below(5));
        let mut noise = Noise::new(&mut random, [cols, rows], [cols * 5, rows * 7]);
        let cell = [4 + random.below(12), 6 + random.below(12)];
        let config = Config {
            crisp: k % 2 == 0,
            levels: if k % 3 == 1 { 2 + random.below(63) as u8 } else { 0 },
            vignette: if k % 5 == 0 { 0. } else { random.unit() },
            ..Config::default()
        };
        let fine_level = 1 + random.below(4);
        for (i, info) in noise.info.iter_mut().enumerate() {
            info[1] = ((i / (cols * 5) / 7 + i % (cols * 5) / 5 + k) % 8) as u8;
        }
        let fine_rects = &[[0., 0., cols as f32, rows as f32]];
        let frame = Frame { cell, config, fine_level, fine_rects, ..noise.frame() };
        let small = cell.map(|side| (side / fine_level).max(2));
        let ink = |i: usize, code: usize| (i * 13 + code * 7) as u8;
        let (large, fine) = (atlas(cell, ink), atlas(small, ink));
        let [coarse, detail] =
            check_table(&mut swift, format!("table of image {k}"), &mut analyzer, &frame, Glyphs::default());
        let image = Image {
            frame: &frame,
            atlas: Masks { slot: cell, alpha: &large },
            coarse: &coarse,
            fine: (fine_level > 1).then_some(Masks { slot: small, alpha: &fine }),
            detail: &detail,
        };
        let width = cols * cell[0] - random.below(cell[0]);
        let height = rows * cell[1] - random.below(cell[1]);
        let mut pixels = vec![0; width * height * 4];
        composer.compose(&image, width, height, &mut pixels).expect("an image");
        for (row, pixels) in pixels.chunks(width * 4 * cell[1]).enumerate() {
            swift.check(format!("image {k}, {width} wide, row {row} of the letters"), pixels);
        }
    }
    swift.finish();
}
