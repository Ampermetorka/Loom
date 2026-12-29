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
