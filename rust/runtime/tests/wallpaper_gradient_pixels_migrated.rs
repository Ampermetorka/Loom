#![forbid(unsafe_code)]

use loom_runtime::{
    display::{Pattern, Pixels},
    model::Frame,
};

const COLORS: [[f32; 3]; 4] = [
    [0.5, 0.6, 0.5],
    [1.0, 0.96, 0.77],
    [0.2, 0.43, 0.33],
    [0.98, 0.89, 0.49],
];

fn gradient_pixels(
    width: usize,
    height: usize,
    row_bytes: usize,
    colors: &[[f32; 3]],
    positions: &[[f64; 2]],
    flip_vertical: bool,
) -> Vec<u8> {
    let mut bytes = vec![0u8; row_bytes * height];
    let points: Vec<([f32; 2], [f32; 3])> = colors
        .iter()
        .zip(positions.iter())
        .map(|(&c, &p)| ([p[0] as f32, (1.0 - p[1]) as f32], c))
        .collect();
    Pixels::gradient(&mut bytes, [width, height], row_bytes, &points, false, flip_vertical);
    bytes
}

#[test]
fn one_color_fills_every_pixel_and_leaves_the_row_padding_empty() {
    let bytes = gradient_pixels(2, 2, 12, &[[1.0, 0.5, 0.0]], &[[0.5, 0.5]], false);
    assert_eq!(bytes.len(), 24);
    for row in 0..2 {
        for x in 0..2 {
            let pixel = &bytes[(row * 12 + x * 4)..(row * 12 + x * 4 + 4)];
            assert_eq!(pixel[0], 0);
            assert!((i32::from(pixel[1]) - 127).abs() <= 1);
            assert!((i32::from(pixel[2]) - 255).abs() <= 1);
            assert_eq!(pixel[3], 255);
        }
        assert_eq!(&bytes[(row * 12 + 8)..(row * 12 + 12)], &[0, 0, 0, 0]);
    }
}

#[test]
fn missing_colors_and_components_are_black() {
    assert_eq!(
        gradient_pixels(1, 1, 4, &[], &[], false),
        [0, 0, 0, 255]
    );
    let red = gradient_pixels(1, 1, 4, &[[1.0, 0.0, 0.0]], &[[0.5, 0.5]], false);
    assert_eq!([red[0], red[1], red[3]], [0, 0, 255]);
    assert!((i32::from(red[2]) - 255).abs() <= 1);
}

#[test]
fn four_points_match_the_scalar_path() {
    let positions = Pixels::phase(3);
    let vector = gradient_pixels(16, 8, 64, &COLORS, &positions, false);
    let mut five_colors = COLORS.to_vec();
    five_colors.push([1.0, 1.0, 1.0]);
    let mut five_positions = positions.to_vec();
    five_positions.push([50.0, 50.0]);
    let scalar = gradient_pixels(16, 8, 64, &five_colors, &five_positions, false);
    assert_eq!(vector.len(), scalar.len());
    for (a, b) in vector.iter().zip(scalar.iter()) {
        assert!((i32::from(*a) - i32::from(*b)).abs() <= 1);
    }
}

#[test]
fn vertical_flip_reverses_the_rows() {
    let positions = Pixels::phase(0);
    let plain = gradient_pixels(4, 3, 16, &COLORS, &positions, false);
    let flipped = gradient_pixels(4, 3, 16, &COLORS, &positions, true);
    assert_ne!(plain, flipped);
    for row in 0..3 {
        assert_eq!(
            &plain[(row * 16)..(row * 16 + 16)],
            &flipped[((2 - row) * 16)..((2 - row) * 16 + 16)]
        );
    }
}

#[test]
fn canvas_clamps_bounded_dimensions_and_rejects_empty() {
    assert_eq!(Pixels::canvas([300.0, 20_000.0]), Some([300.0, 16384.0]));
    assert_eq!(Pixels::canvas([0.0, 10.0]), None);
    assert_eq!(Pixels::canvas([f64::NAN, 10.0]), None);
    assert_eq!(Pixels::canvas([-1.0, 10.0]), None);
}

#[test]
fn can_animate_and_tile_frames_share_exact_boundary_rules() {
    assert!(Pixels::animates(0.5));
    assert!(!Pixels::animates(0.001));
    assert!(!Pixels::animates(f64::INFINITY));
    assert!(!Pixels::animates(f64::NAN));
    let frame = Frame { x: 10.0, y: 20.0, width: 600.0, height: 300.0 };
    let image = [100.0, 200.0];
    let top_pattern = Pattern {
        name: None,
        size: None,
        tiled: true,
        blends: false,
        opacity: 1.0,
        from_bottom: false,
    };
    assert_eq!(
        top_pattern.tiles(image, frame),
        [10.0, 260.0, 510.0].map(|x| Frame { x, y: 20.0, width: 250.0, height: 500.0 })
    );
    let bottom_pattern = Pattern { from_bottom: true, ..top_pattern };
    assert_eq!(
        bottom_pattern.tiles(image, frame),
        [10.0, 260.0, 510.0].map(|x| Frame { x, y: -180.0, width: 250.0, height: 500.0 })
    );
}

#[test]
fn bottom_tiles_mirror_top_tiles() {
    let bounds = Frame { x: 0., y: 0., width: 100., height: 100. };
    let mut pattern = Pattern { name: None, size: None, tiled: true, blends: false, opacity: 1., from_bottom: false };
    let top = pattern.tiles([40., 40.], bounds);
    pattern.from_bottom = true;
    let bottom = pattern.tiles([40., 40.], bounds);
    assert!(!top.is_empty());
    assert_eq!(top.len(), bottom.len());
    for (a, b) in top.iter().zip(bottom) {
        assert!((b.x - a.x).abs() <= 0.001);
        assert!((b.y - (bounds.height - (a.y + a.height))).abs() <= 0.001);
        assert_eq!((b.width, b.height), (a.width, a.height));
    }
}

#[test]
fn wallpaper_motion_padded_pixels_and_reduce_motion() {
    let mut animator = Pixels::animator();
    let size = [240.0, 120.0];
    let (first, first_moving) = animator(&COLORS, 0, 0.5, size, Some(0.0)).unwrap();
    assert!(!first_moving);
    assert_eq!([first.width, first.height], [18, 10]);
    let (_, morphed_moving) = animator(&COLORS, 1, 0.5, size, Some(1.0)).unwrap();
    assert!(morphed_moving);
    let (_, stopped_moving) = animator(&COLORS, 2, 0.5, size, None).unwrap();
    assert!(!stopped_moving);
    let (_, non_finite_moving) = animator(&COLORS, 3, f64::INFINITY, size, Some(2.0)).unwrap();
    assert!(!non_finite_moving);
}

fn swirl_colors() -> [[f32; 3]; 4] {
    [[127., 163., 129.], [255., 245., 197.], [51., 111., 85.], [251., 227., 125.]]
        .map(|rgb| rgb.map(|c| c / 255.))
}

#[test]
fn every_phase_places_two_three_and_four_colors() {
    const CORNERS: [[[u32; 4]; 8]; 3] = [
        [
            [0xfef4c4, 0xbbc9a1, 0xf7efc0, 0xa0b892],
            [0xf9f1c2, 0xc2cea4, 0xc8d2a7, 0x86a785],
            [0xf0ebbd, 0xcad3a9, 0x85a784, 0x7fa381],
            [0xc4cfa6, 0xdddfb3, 0x97b28d, 0xadc099],
            [0xa0b892, 0xf7efc0, 0xbbc9a1, 0xfef4c4],
            [0x86a785, 0xc8d2a7, 0xc2cea4, 0xf9f1c2],
            [0x7fa381, 0x85a784, 0xcad3a9, 0xf0ebbd],
            [0xadc099, 0x97b28d, 0xdddfb3, 0xc4cfa6],
        ],
        [
            [0x4a7e61, 0x84a582, 0xeeeabb, 0xa0b892],
            [0x8fab87, 0x6c9575, 0xb6c69e, 0x83a683],
            [0xc3cea4, 0x42795d, 0x81a482, 0x6a9575],
            [0xc0cca3, 0x88a784, 0x85a683, 0x40775c],
            [0xa0b892, 0xeeeabb, 0x84a582, 0x4a7e61],
            [0x83a683, 0xb6c69e, 0x6c9575, 0x8fab87],
            [0x6a9575, 0x81a482, 0x42795d, 0xc3cea4],
            [0x40775c, 0x85a683, 0x88a784, 0xc0cca3],
        ],
        [
            [0x749668, 0xeada7d, 0xeee9b9, 0xa8bc90],
            [0x92ad87, 0xacb778, 0xbec99a, 0xb7c080],
            [0xc3cea4, 0x4a7d5e, 0x88a882, 0xccc97a],
            [0xc1cca2, 0x94ad83, 0xacba81, 0xa0af6d],
            [0xa8bc90, 0xeee9b9, 0xeada7d, 0x749668],
            [0xb7c080, 0xbec99a, 0xacb778, 0x92ad87],
            [0xccc97a, 0x88a882, 0x4a7d5e, 0xc3cea4],
            [0xa0af6d, 0xacba81, 0x94ad83, 0xc1cca2],
        ],
    ];
    for (count, phases) in (2..).zip(CORNERS) {
        for (phase, corners) in (0..).zip(phases) {
            let bytes = gradient_pixels(32, 32, 128, &swirl_colors()[..count], &Pixels::phase(phase), false);
            for ([x, y], ink) in [[8, 8], [24, 8], [8, 24], [24, 24]].into_iter().zip(corners) {
                let pixel = &bytes[y * 128 + x * 4..][..4];
                let [_, red, green, blue] = ink.to_be_bytes();
                let near = pixel.iter().zip([blue, green, red, 255]).all(|(a, b)| a.abs_diff(b) <= 1);
                assert!(near, "{count} colors, phase {phase}, {x} {y}: {pixel:?}");
            }
        }
    }
}

#[test]
fn a_swirl_copies_its_edge_around_the_shared_pixels() {
    let colors = swirl_colors();
    let (picture, moving) = Pixels::animator()(&colors, 3, 0.5, [240., 120.], Some(0.)).unwrap();
    assert!(!moving);
    assert_eq!((picture.width, picture.height, picture.bgra.len()), (18, 10, 720));
    let inner = gradient_pixels(16, 8, 64, &colors, &Pixels::phase(3), false);
    for y in 0..10 {
        for x in 0..18 {
            let dst = (y * 18 + x) * 4;
            let src = ((y.clamp(1, 8) - 1) * 16 + x.clamp(1, 16) - 1) * 4;
            assert_eq!(picture.bgra[dst..dst + 4], inner[src..src + 4]);
        }
    }
}

#[test]
fn a_phase_morph_ends_on_its_own_picture() {
    let colors = swirl_colors();
    let mut paint = Pixels::animator();
    let size = [200., 200.];
    let mut frame = |phase, time| paint(&colors, phase, 0.5, size, Some(time)).unwrap();
    let (first, a) = frame(0, 10.);
    let (start, b) = frame(1, 11.);
    let (middle, c) = frame(1, 11.1);
    let (end, d) = frame(1, 11.5);
    let still = Pixels::animator()(&colors, 1, 0.5, size, Some(0.)).unwrap().0;
    assert_eq!([a, b, c, d], [false, true, true, false]);
    assert_eq!(start, first);
    assert_ne!(middle, first);
    assert_ne!(middle, still);
    assert_eq!(end, still);
    assert!(!paint(&colors, 2, 0., size, Some(12.)).unwrap().1);
    assert!(!paint(&colors, 3, 0.5, [200., 100.], Some(13.)).unwrap().1);
}

#[test]
fn retargeting_starts_at_the_current_swirl_and_resizing_keeps_its_clock() {
    let colors = swirl_colors();
    let mut paint = Pixels::animator();
    let mut frame = |phase, time, size| paint(&colors, phase, 0.5, size, Some(time)).unwrap().0;
    let square = [200., 200.];
    let wide = [300., 100.];
    frame(0, 0., square);
    frame(1, 1., square);
    let middle = frame(1, 1.1, square);
    assert_eq!(frame(2, 1.1, square), middle);
    let resized = frame(2, 1.2, wide);
    assert_ne!(resized.height, middle.height);
    let end = frame(2, 1.6, wide);
    assert_ne!(resized, end);
    assert_eq!(end, Pixels::animator()(&colors, 2, 0.5, wide, Some(0.)).unwrap().0);
}

#[test]
fn a_skipped_last_frame_settles_before_a_resize_or_another_turn() {
    let colors = swirl_colors();
    let square = [200., 200.];
    for size in [square, [300., 100.]] {
        let mut paint = Pixels::animator();
        paint(&colors, 0, 0.5, square, Some(0.)).unwrap();
        assert!(paint(&colors, 1, 0.5, square, Some(1.)).unwrap().1);
        let (next, moving) = paint(&colors, 2, 0.5, size, Some(2.)).unwrap();
        assert_eq!(moving, size == square);
        let phase = if size == square { 1 } else { 2 };
        assert_eq!(next, Pixels::animator()(&colors, phase, 0.5, size, Some(2.)).unwrap().0);
        let (end, moving) = paint(&colors, 2, 0.5, size, Some(2.5)).unwrap();
        assert!(!moving);
        assert_eq!(end, Pixels::animator()(&colors, 2, 0.5, size, Some(2.5)).unwrap().0);
    }
}

#[test]
fn a_pattern_blends_only_over_several_light_colors_and_tiles_from_the_bottom() {
    let pattern = Pattern::new(4, false, 50.);
    assert!(pattern.blends);
    assert_eq!(pattern.opacity, 0.5);
    assert_eq!(Pattern::new(4, false, -30.).opacity as f32, 0.3);
    for plain in [Pattern::new(1, false, 50.), Pattern::new(0, false, 50.), Pattern::new(4, true, 50.)] {
        assert!(!plain.blends);
        assert_eq!(plain.opacity, 1.);
    }
    let frame = Frame { x: 0., y: 0., width: 600., height: 300. };
    let image = [100., 200.];
    assert_eq!(pattern.tiles(image, frame), [0., 250., 500.].map(|x| Frame { x, y: -200., width: 250., height: 500. }));
    let square = Pattern { size: Some([200., 200.]), ..pattern };
    assert_eq!(square.tiles(image, frame), [0., 500.].map(|x| Frame { x, y: -200., width: 500., height: 500. }));
    assert_eq!(Pattern::new(0, false, 50.).tiles(image, frame), [Frame { x: 0., y: -350., width: 600., height: 1200. }]);
}
