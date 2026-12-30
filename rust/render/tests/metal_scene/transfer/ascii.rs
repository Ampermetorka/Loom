use super::*;
use loom_render::scene_pictures::{Trust as SceneTrust, letter};

fn strokes(c: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    letter(c, [w, h], || {
        let mut pixels = vec![0; w * h];
        for y in 0..h {
            for x in 0..w {
                let middle = x == w / 2 || y == h / 2;
                let mark = match c {
                    '.' | ',' | '·' => x == w / 2 && y == h * 3 / 4,
                    '-' => y == h / 2,
                    '|' => x == w / 2,
                    _ => middle || (x >= w / 4 && x < w * 3 / 4 && y >= h / 4 && y < h * 3 / 4),
                };
                if mark {
                    pixels[y * w + x] = 255;
                }
            }
        }
        Some(pixels)
    })
}

fn pixels(source: &str, [w, h]: [usize; 2]) -> Arc<[u8]> {
    let bytes = compiled(source);
    let page = open(&bytes, w as f64, h as f64);
    let mut pictures = ready();
    pictures.glyph_mask = Some(strokes);
    pictures.pipelines = Some(waiting(!metal::ASCII).1);
    if !source.contains("}.ascii(") {
        pictures.pipelines = None;
    }
    pictures
        .prepare_frame(&page.snapshot().unwrap(), 2., true)
        .unwrap();
    let [image] = pictures.images() else {
        panic!("missing fallback image")
    };
    assert_eq!([image.width, image.height], [2 * w, 2 * h]);
    image.pixels.clone()
}

fn draw(source: &str, [w, h]: [usize; 2], trust: Trust) -> Arc<Draw> {
    let bytes = compiled(source);
    let page = Page::open_bytes(
        &bytes,
        trust,
        &[],
        &[],
        sized(w as f64, h as f64),
        &mut Lines,
    )
    .unwrap();
    let mut pictures = ready();
    pictures.glyph_mask = Some(strokes);
    pictures.prepare(&page.snapshot().unwrap(), 2.).unwrap();
    let draw = list(&pictures);
    assert_ne!(draw.pipelines() & metal::ASCII, 0);
    draw.clone()
}

fn target(draw: &Draw, name: &str) -> Option<[usize; 2]> {
    draw.commands().iter().find_map(|command| match command {
        Command::Target { slot, size, .. } if format!("{slot:?}") == name => Some(*size),
        _ => None,
    })
}

fn texture_bytes(draw: &Draw) -> usize {
    let targets: usize = draw
        .commands()
        .iter()
        .filter_map(|command| match command {
            Command::Target {
                slot,
                size: [w, h],
                format,
                samples,
                ..
            } if format!("{slot:?}") != "Shadow" => {
                let pixel = if *format as u8 == 10 { 1 } else { 4 };
                Some(w * h * pixel * usize::from(*samples))
            }
            _ => None,
        })
        .sum();
    targets
        + draw
            .resources()
            .iter()
            .filter(|r| matches!(r, Resource::Sheet(_)))
            .map(|r| r.upload().unwrap().bytes.len())
            .sum::<usize>()
}

fn varying_cells(pixels: &[u8], width: usize, height: usize, threshold: u8) -> usize {
    let mut count = 0;
    for cy in 0..height / 20 {
        for cx in 0..width / 12 {
            let (mut lo, mut hi) = (255, 0);
            for y in cy * 20..cy * 20 + 20 {
                for x in cx * 12..cx * 12 + 12 {
                    let g = pixels[4 * (y * width + x) + 1];
                    lo = lo.min(g);
                    hi = hi.max(g);
                }
            }
            count += usize::from(hi - lo > threshold);
        }
    }
    count
}

#[test]
fn the_ascii_box_draws_with_and_without_a_native_pipeline() {
    let source = r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 1, 4], target: [0, 0.5, 0]), background: "#000000", shadows: false) {
    Light(.ambient, intensity: 1)
    Mesh(.box).size([2, 1.2, 1]).position([0, 0.6, 0]).material(.unlit("#ffffff"))
}.ascii(cell: [6, 10]).frame(width: 200, height: 120)"##;
    let size = [200, 120];
    let native = draw(source, size, Trust::App);
    assert!(target(&native, "Ink").is_some());
    let image = pixels(source, size);
    assert!(image.iter().filter(|&&b| b > 200).count() > 100);
    assert!(image.chunks_exact(4).filter(|p| p[1] > 200).count() > 100);
}

#[test]
fn ascii_cells_have_ink_and_paper_at_double_scale() {
    let source = r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 3, 6], target: [0, 0.5, 0]), background: "#101420") {
    Light(.ambient, intensity: 0.4)
    Light(.directional, intensity: 1.1, direction: [-0.5, -1, -0.4])
    Mesh(.plane).size([20, 1, 20]).color("#6f8f45").ascii(.grass)
    Mesh(.box).size([1.6, 1.6, 1.6]).position([0, 0.8, 0]).color("#d8c7a4")
    Mesh(.box).size([0.6, 0.6, 0.1]).position([0, 0.9, 0.81]).material(.unlit("#ffcc66")).ascii(.glow)
}.ascii(cell: [6, 10], stars: 0.1).frame(width: 240, height: 160)"##;
    let size = [240, 160];
    let plain = source.replace(".ascii(cell: [6, 10], stars: 0.1)", "");
    let image = pixels(source, size);
    assert!(image != pixels(&plain, size));
    let native = draw(source, size, Trust::App);
    assert_eq!(target(&native, "Ink"), Some([40, 16]));
    let numbers = native
        .commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Buffer {
                index: 0, offset, ..
            } => Some(*offset),
            _ => None,
        })
        .unwrap();
    assert_eq!([8, 12].map(|i| number(&native, numbers + i)), [12., 20.]);
    let count = varying_cells(&image, 480, 320, 40);
    assert!(count > 100, "{count} two-tone cells");
    assert!(texture_bytes(&native) <= 8 << 20);
}

#[test]
fn ascii_targets_fit_the_untrusted_texture_budget() {
    let source = r##"Scene3D(background: "#000000") { Mesh(.box) }.ascii(cell: [4, 6]).frame(width: 1400, height: 900)"##;
    let native = draw(source, [1400, 900], Trust::Untrusted);
    assert!(texture_bytes(&native) <= SceneTrust::Untrusted.limits().texture_bytes);
    assert!(target(&native, "Ink").unwrap()[0] > 0);
}

const DEFAULT_CAMERA: &str = "position: [0, 1, 4], target: [0, 0.5, 0]";
const FAR: &str = "position: [0, 2, 14], target: [0, 0.5, 0]";
const CELLS: &str = ".ascii(cell: [6, 10])";
const IVORY: &str = "#f2efe8";

fn box_source(node: &str, scene: &str, camera: &str, color: &str) -> String {
    format!(
        r##"
Scene3D(camera: .perspective(fov: 40, {camera}), background: "#000000", shadows: false) {{
    Light(.ambient, intensity: 0.7)
    Light(.directional, intensity: 0.8, direction: [-0.5, -1, -0.4])
    Mesh(.box).size([2, 1.2, 1]).position([0, 0.6, 0]).rotation([0, 30, 0]).color("{color}"){node}
}}{scene}.frame(width: 200, height: 120)"##
    )
}

fn box_pixels(node: &str, scene: &str) -> Arc<[u8]> {
    pixels(&box_source(node, scene, DEFAULT_CAMERA, IVORY), [200, 120])
}

fn fine_cells(source: &str) -> usize {
    let native = draw(source, [200, 120], Trust::App);
    native
        .commands()
        .iter()
        .find_map(|command| match command {
            Command::Scissor { width, height, .. } => Some(width * height),
            _ => None,
        })
        .unwrap_or(0)
}

#[test]
fn crisp_cells_are_flat_and_levels_quantise_each_channel() {
    let smooth = box_pixels(
        ".ascii(.standard)",
        r#".ascii(cell: [6, 10], ramp: " ", edges: false)"#,
    );
    assert!(varying_cells(&smooth, 400, 240, 1) > 10);
    let crisp = box_pixels(
        ".ascii(.standard)",
        r#".ascii(cell: [6, 10], ramp: " ", edges: false, crisp: true)"#,
    );
    assert_eq!(varying_cells(&crisp, 400, 240, 1), 0);
    let quantised = box_pixels(
        ".ascii(.standard)",
        r#".ascii(cell: [6, 10], ramp: " ", edges: false, crisp: true, levels: 4)"#,
    );
    let values: std::collections::BTreeSet<_> = quantised
        .chunks_exact(400 * 4)
        .flat_map(|row| row[..396 * 4].chunks_exact(4).map(|p| p[1]))
        .collect();
    assert!(values.len() <= 4, "{values:?}");
    for (levels, expected) in [(500, 64.), (1, 0.)] {
        let scene = format!(".ascii(crisp: true, levels: {levels})");
        let native = draw(
            &box_source(".ascii(.standard)", &scene, DEFAULT_CAMERA, IVORY),
            [200, 120],
            Trust::App,
        );
        let offset = native
            .commands()
            .iter()
            .rev()
            .find_map(|command| match command {
                Command::Buffer {
                    index: 0, offset, ..
                } => Some(*offset),
                _ => None,
            })
            .unwrap();
        assert_eq!(number(&native, offset + 14 * 16 + 8), 1.);
        assert_eq!(number(&native, offset + 14 * 16 + 12), expected);
    }
}

#[test]
fn a_tint_desaturates_the_smallest_hero_cells() {
    let two = box_source(".ascii(.hero, detail: 2)", CELLS, FAR, IVORY);
    let four = box_source(".ascii(.hero, detail: 4)", CELLS, FAR, "#d04020");
    assert!(fine_cells(&four) > 0);
    let size = [200, 120];
    let image = pixels(&four, size);
    assert!(pixels(&two, size) != image);
    let tinted = box_source(
        r##".ascii(.hero, detail: 4, tint: "#f2efe6", tintMix: 1)"##,
        CELLS,
        FAR,
        "#d04020",
    );
    let chroma = |bytes: &[u8]| {
        let (mut total, mut count) = (0., 0);
        for p in bytes.chunks_exact(4) {
            let hi = *p[..3].iter().max().unwrap();
            let lo = *p[..3].iter().min().unwrap();
            if hi > 90 {
                total += f64::from(hi - lo) / f64::from(hi);
                count += 1;
            }
        }
        total / f64::from(count.max(1))
    };
    assert!(chroma(&pixels(&tinted, size)) < chroma(&image) * 0.8);
    let mut sets = loom_raster_3d::AsciiSets::default();
    assert_ne!(sets.bits([1., 0., 0., 1.], [0.9, 0., 0., 0.7]), 0);
}

#[test]
fn detail_only_subdivides_small_nodes() {
    let detail = ".ascii(.hero, detail: 2)";
    let far = box_source(detail, CELLS, FAR, IVORY);
    let fine = fine_cells(&far);
    assert!(fine > 0 && fine <= loom_ascii_3d::MAX_FINE_CELLS, "{fine}");
    let coarse = box_source(".ascii(.hero)", CELLS, FAR, IVORY);
    assert_eq!(fine_cells(&coarse), 0);
    assert!(pixels(&far, [200, 120]) != pixels(&coarse, [200, 120]));
    let near = box_source(
        detail,
        CELLS,
        "position: [0, 0.8, 1.6], target: [0, 0.5, 0]",
        IVORY,
    );
    assert_eq!(fine_cells(&near), 0);
}

#[test]
fn unsupported_symbols_leave_empty_edge_slots_but_no_gaps_in_the_ramp() {
    let source = r##"Scene3D(background: "#000000") { Mesh(.box) }.ascii(cell: [6, 10], ramp: " .:😀#🬀@", edgeGlyphs: "|😀-\\").frame(width: 200, height: 120)"##;
    let bytes = compiled(source);
    let page = open(&bytes, 200., 120.);
    let mut pictures = ready();
    pictures.glyph_mask = Some(|c, [w, h], _| letter(c, [w, h], || Some(vec![c as u8; w * h])));
    pictures.prepare(&page.snapshot().unwrap(), 2.).unwrap();
    let sheet = list(&pictures)
        .resources()
        .iter()
        .find(|r| matches!(r, Resource::Sheet(_)))
        .unwrap()
        .upload()
        .unwrap();
    let slots: Vec<_> = sheet
        .bytes
        .chunks_exact(12 * 20)
        .map(|slot| slot[0])
        .collect();
    assert_eq!(&slots[..5], &[0, b'.', b':', b'#', b'@']);
    assert_eq!(&slots[5..9], &[b'|', 0, b'-', b'\\']);
    assert!(slots.len() <= 64);
}

#[test]
fn node_exposure_fill_and_edges_only_affect_the_ascii_picture() {
    let normal = ".ascii(.standard)";
    let tamed = ".ascii(.standard, exposure: 0.45)";
    let mean = |p: &[u8]| p.iter().map(|&v| f64::from(v)).sum::<f64>() / p.len() as f64;
    let full = box_pixels(normal, CELLS);
    assert!(mean(&box_pixels(tamed, CELLS)) < mean(&full) * 0.9);
    assert!((mean(&box_pixels(tamed, "")) - mean(&box_pixels(normal, ""))).abs() <= 0.01);
    let bright = |p: &[u8]| p.chunks_exact(4).filter(|pixel| pixel[1] > 120).count() as f64;
    assert!(bright(&box_pixels(".ascii(.standard, fill: 1)", CELLS)) > bright(&full) * 1.5);
    let ink = |node| {
        varying_cells(
            &box_pixels(node, r#".ascii(cell: [6, 10], ramp: " ")"#),
            400,
            240,
            40,
        )
    };
    let (with, without) = (ink(normal), ink(".ascii(.standard, edges: false)"));
    assert!(
        without > 4 && without < with,
        "{without} without, {with} with"
    );
}

#[test]
fn quiet_ground_keeps_the_hero_and_its_outline() {
    let source = r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 3, 6], target: [0, 0.5, 0]), background: "#101420", shadows: false) {
    Light(.ambient, intensity: 0.5)
    Light(.directional, intensity: 1.0, direction: [-0.5, -1, -0.4])
    Mesh(.plane).size([20, 1, 20]).color("#6f8f45").ascii(.grass)
    Mesh(.box).size([1.6, 1.6, 1.6]).position([0, 0.8, 0]).color("#d8c7a4").ascii(.hero)
}.ascii(cell: [6, 10]OPTIONS).frame(width: 240, height: 160)"##;
    let ink = |options: &str| {
        varying_cells(
            &pixels(&source.replace("OPTIONS", options), [240, 160]),
            480,
            320,
            40,
        )
    };
    let busy = ink("");
    let calm = ink(", quiet: 1, groundDim: 0.6");
    assert!(calm < busy * 3 / 4 && calm > 20, "busy {busy}, calm {calm}");
    let bare = ink(", quiet: 1, groundDim: 0.6, edges: false");
    let outlined = ink(", quiet: 1, groundDim: 0.6, outline: 1, edges: false");
    assert!(outlined > bare, "outlined {outlined}, bare {bare}");
}

#[test]
fn heavier_letters_cover_more_of_their_slices_and_water_keeps_the_bold_flag() {
    fn hash(c: char, [w, h]: [usize; 2], bold: bool) -> Option<Vec<u8>> {
        if c != '#' {
            return strokes(c, [w, h], bold);
        }
        let mut pixels = vec![0; w * h];
        let width = if bold { 3 } else { 2 };
        for y in 0..h {
            for x in 0..w {
                let vertical = x.abs_diff(w / 3) < width || x.abs_diff(2 * w / 3) < width;
                let horizontal = y.abs_diff(h / 3) < width || y.abs_diff(2 * h / 3) < width;
                if vertical || horizontal {
                    pixels[y * w + x] = 255;
                }
            }
        }
        Some(pixels)
    }
    let bytes = compiled(
        r##"
Scene3D(background: "#000000") {
    Mesh(.box).position([-1.5, 0, 0]).material(.glyphs("#ffffff", alphabet: "#"))
    Mesh(.box).position([-0.5, 0, 0]).material(.glyphs("#ffffff", alphabet: "#", weight: "bold"))
    Mesh(.box).position([0.5, 0, 0]).material(.glyphs("#ffffff", alphabet: "#", weight: "heavy"))
    Mesh(.box).position([1.5, 0, 0]).material(.water("#ffffff", weight: "bold"))
}.frame(width: 240, height: 180)
"##,
    );
    let page = open(&bytes, 240., 180.);
    let mut pictures = ready();
    pictures.glyph_mask = Some(hash);
    pictures.prepare(&page.snapshot().unwrap(), 2.).unwrap();
    let draw = list(&pictures);
    let [table, count] = buffer(draw, 3, false);
    assert_eq!(count, 4);
    let mut weights = (0..count)
        .map(|i| number(draw, table + i * 80 + 28))
        .collect::<Vec<_>>();
    weights.sort_by(f32::total_cmp);
    assert_eq!(weights, [0., 1., 2., 5.]);
    let sheet = draw
        .resources()
        .iter()
        .find(|r| matches!(r, Resource::Sheet(_)))
        .unwrap()
        .upload()
        .unwrap();
    assert_eq!(sheet.shape, [10, 40, 64, 94 * 3, 7]);
    let coverage = |weight: usize| {
        let start = (weight * 94 + usize::from(b'#' - 33)) * 3411;
        sheet.bytes[start..start + 40 * 64]
            .iter()
            .map(|&v| u32::from(v))
            .sum::<u32>()
    };
    let [regular, bold, heavy] = [0, 1, 2].map(coverage);
    assert!(regular > 0);
    assert!(bold > regular * 11 / 10);
    assert!(heavy > bold);
}
