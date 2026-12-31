use loom_vectors::effect_pixels::apply;
use loom_vectors::geometry::Transform;
use loom_vectors::vector::digest;
use loom_vectors::vector_effect::{VectorEffect, VectorEffectBudget, VectorShadow};

const WIDTH: usize = 61;
const HEIGHT: usize = 47;

fn image() -> Vec<u8> {
    let mut seed = 12_345u64;
    let mut next = |count: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % count
    };
    let mut image = vec![0; WIDTH * HEIGHT * 4];
    for _ in 0..3 {
        let (left, top) = (next(WIDTH), next(HEIGHT));
        let (width, height) = (1 + next(WIDTH / 3), 1 + next(HEIGHT / 3));
        let alpha = 40 + next(215);
        let color = [next(256).min(alpha), next(256).min(alpha), next(256).min(alpha), alpha].map(|value| value as u8);
        for row in image.as_chunks_mut::<{ WIDTH * 4 }>().0.iter_mut().skip(top).take(height) {
            row.as_chunks_mut().0.iter_mut().skip(left).take(width).for_each(|pixel| *pixel = color);
        }
    }
    image
}

fn shadow(dx: f32, dy: f32, blur: f32, color: u32) -> VectorShadow {
    VectorShadow { dx, dy, blur, color, ..VectorShadow::default() }
}

fn scaled(scale: f64) -> Transform {
    Transform { a: scale, d: scale, ..Transform::IDENTITY }
}

#[test]
fn pixels_stay_exactly_as_the_first_version_drew_them() {
    let blur = |blur| VectorEffect { blur, ..VectorEffect::default() };
    let shadows = |shadows: &[VectorShadow]| VectorEffect { shadows: shadows.into(), ..VectorEffect::default() };
    let inner = |shadow| VectorShadow { is_inner: true, ..shadow };
    let solid = |shadow| VectorShadow { is_solid: true, ..shadow };
    let figma = [
        solid(VectorShadow { is_cut_out: true, ..shadow(1.0, -4.0, 2.0, 0xff00_0066) }),
        solid(inner(shadow(0.0, 3.0, 1.5, 0xff00_00ff))),
    ];
    let cases = [
        ("blur 1", blur(1.0), [0x7764_3fdb_d4da_0142, 0x063d_ab1e_9dc4_1342]),
        ("blur 3", blur(3.0), [0xd7a3_f78b_22f1_960f, 0x00fd_b057_2a4f_844c]),
        (
            "blur 10 linear",
            VectorEffect { is_linear: true, ..blur(10.0) },
            [0x7c10_4b32_3aa1_863d, 0xa722_7e4f_03f1_26ce],
        ),
        ("blur 2", blur(2.0), [0xf412_de08_6e00_7fc1, 0x9223_5514_f49c_3466]),
        ("drop", shadows(&[shadow(3.0, 5.0, 4.0, 0xa0)]), [0x6036_a975_4570_0914, 0x6494_c33d_d409_0e98]),
        ("figma", VectorEffect { blur: 1.0, ..shadows(&figma) }, [0x05d3_ccf7_dee3_6c13, 0xa9d2_4ad7_f7d8_ba8c]),
        (
            "two",
            shadows(&[shadow(6.0, 6.0, 20.0, 0x1020_30c0), inner(shadow(-4.0, 2.0, 9.0, 0xffff_00ff))]),
            [0xbb3d_ad49_a136_9e32, 0x7aed_16b9_695e_5dc3],
        ),
        (
            "fraction",
            VectorEffect { draws_source: false, ..shadows(&[shadow(-2.5, 7.25, 0.7, 0xff80)]) },
            [0xc3f0_a587_3a6f_0b43, 0x5346_d87d_ef02_d21f],
        ),
        (
            "big",
            VectorEffect { blur: 40.0, ..shadows(&[shadow(2.0, 2.0, 60.0, 0xff)]) },
            [0x9037_5c13_7991_b9e5, 0x29fd_c696_aa72_d395],
        ),
    ];
    for (name, effect, digests) in cases {
        for (scale, expected) in [1.0, 2.5].into_iter().zip(digests) {
            let mut pixels = vec![7; WIDTH * HEIGHT * 4];
            assert!(apply(&image(), &mut pixels, [WIDTH, HEIGHT], &effect, &scaled(scale)));
            assert_eq!(digest(&pixels), expected, "{name} {scale}");
        }
    }
}

#[test]
fn extreme_values_and_wrong_sizes_stay_inside() {
    let huge = f32::MAX;
    let effect = VectorEffect {
        blur: huge,
        shadows: vec![shadow(huge, -huge, huge, u32::MAX), shadow(-0.5, 1e9, 1e-9, 0xff)],
        ..VectorEffect::default()
    };
    for (width, height) in [(1, 1), (1, 9), (17, 1), (3, 2)] {
        for scale in [0.0, 1e-30, 1.0, 1e30, f64::NAN] {
            let source = vec![200; width * height * 4];
            let mut pixels = source.clone();
            assert!(apply(&source, &mut pixels, [width, height], &effect, &scaled(scale)), "{width} {height} {scale}");
            assert!(scale.sqrt() > 0.0 || pixels == source, "{scale}");
        }
    }
    for (width, height, count) in
        [(0, 1, 0), (1, 0, 0), (2, 2, 15), (2, 2, 17), (16_385, 1, 65_540), (1, 16_385, 65_540)]
    {
        let (source, mut pixels) = (vec![0; count], vec![7; count]);
        assert!(
            !apply(&source, &mut pixels, [width, height], &effect, &Transform::IDENTITY),
            "{width} {height} {count}"
        );
        assert!(pixels.iter().all(|&pixel| pixel == 7), "{width} {height} {count}");
    }
}

#[test]
fn a_large_transformed_shadow_outside_the_image_leaves_only_the_blur() {
    let dimensions = [12, 12];
    let source = [255; 12 * 12 * 4];
    let blur = VectorEffect { blur: 1e4, ..VectorEffect::default() };
    let place = scaled(1e6);
    let mut expected = [0; 12 * 12 * 4];
    assert!(apply(&source, &mut expected, dimensions, &blur, &place));

    let effect = VectorEffect { shadows: vec![shadow(9e5, -9e5, 1e4, u32::MAX)], ..blur };
    assert!(effect.is_valid());
    let mut pixels = [7; 12 * 12 * 4];
    assert!(apply(&source, &mut pixels, dimensions, &effect, &place));
    assert_eq!(pixels, expected);
}

#[test]
fn effect_validation_rejects_bad_blur_and_too_many_shadows() {
    for blur in [-1.0, 1e5, f32::NAN] {
        let effect = VectorEffect { blur, ..VectorEffect::default() };
        assert!(!effect.is_valid(), "{blur}");
    }
    let mut effect = VectorEffect { shadows: vec![VectorShadow::default(); 8], ..VectorEffect::default() };
    assert!(effect.is_valid());
    effect.shadows.push(VectorShadow::default());
    assert!(!effect.is_valid());
}

#[test]
fn the_effect_budget_refuses_a_group_one_row_past_the_limit() {
    let effect = VectorEffect::default();
    let mut budget = VectorEffectBudget::new(VectorEffectBudget::WHOLE);
    assert!(!budget.spend(&effect, 2048, 1537, 0));
    assert!(budget.spend(&effect, 2048, 1536, 0));
}

#[test]
fn a_blurred_edge_follows_the_gaussian() {
    let source: Vec<u8> =
        (0..96 * 96).flat_map(|index| if index % 96 < 48 { [0, 0, 255, 255] } else { [0; 4] }).collect();
    for deviation in [0.7_f32, 1.5, 3.0, 8.0] {
        let mut pixels = vec![0; source.len()];
        let effect = VectorEffect { blur: deviation / 2.0, ..VectorEffect::default() };
        assert!(apply(&source, &mut pixels, [96, 96], &effect, &scaled(2.0)));
        for x in 24..72 {
            let distance = (x as f64 - 47.5) / (f64::from(deviation) * 2.0_f64.sqrt());
            let step = distance / 256.0;
            let sum: f64 = (1..256)
                .map(|index| {
                    let sample = f64::from(index) * step;
                    let weight = if index % 2 == 0 { 2.0 } else { 4.0 };
                    weight * (-sample * sample).exp()
                })
                .sum();
            let integral = step * (1.0 + sum + (-distance * distance).exp()) / 3.0;
            let expected = (127.5 - 255.0 * integral / std::f64::consts::PI.sqrt()) as f32;
            let pixel = &pixels[(48 * 96 + x) * 4..][..4];
            assert!((f32::from(pixel[3]) - expected).abs() <= 6.0, "{deviation} {x}");
            assert_eq!(pixel[2], pixel[3], "{deviation} {x}");
        }
    }
}

#[test]
fn shadows_lie_below_and_inside() {
    let source: Vec<u8> = (0..16 * 16)
        .flat_map(|index| {
            if (4..8).contains(&(index % 16)) && (4..8).contains(&(index / 16)) { [0, 0, 255, 255] } else { [0; 4] }
        })
        .collect();
    let effect = VectorEffect {
        shadows: vec![
            shadow(2.0, 3.0, 0.0, 0x0000_ff80),
            VectorShadow { is_inner: true, ..shadow(1.0, 0.0, 0.0, 0x00ff_00ff) },
        ],
        ..VectorEffect::default()
    };
    let mut pixels = vec![0; source.len()];
    let place = Transform { a: 2.0, ..Transform::IDENTITY };
    assert!(apply(&source, &mut pixels, [16, 16], &effect, &place));
    for (x, y, expected) in [
        (4, 4, [0, 255, 0, 255]),
        (7, 7, [0, 0, 255, 255]),
        (11, 10, [128, 0, 0, 128]),
        (12, 10, [0; 4]),
        (8, 6, [0; 4]),
    ] {
        assert_eq!(&pixels[(y * 16 + x) * 4..][..4], expected, "{x} {y}");
    }
}

#[test]
fn a_shadow_uses_the_linear_part_of_its_transform() {
    let dimensions = [9, 12];
    let mut source = [0; 9 * 12 * 4];
    source[3] = 255;
    let mut pixels = [7; 9 * 12 * 4];
    assert!(apply(&source, &mut pixels, dimensions, &VectorEffect::default(), &Transform::IDENTITY));
    assert_eq!(pixels, source);

    let effect = VectorEffect {
        draws_source: false,
        shadows: vec![shadow(1.0, 2.0, 0.0, 0x0000_ffff)],
        ..VectorEffect::default()
    };
    let place = Transform { a: 1.0, b: 2.0, c: 3.0, d: 4.0, tx: 5.0, ty: 6.0 };
    assert!(apply(&source, &mut pixels, dimensions, &effect, &place));
    let mut expected = [0; 9 * 12 * 4];
    expected[(10 * 9 + 7) * 4..][..4].copy_from_slice(&[255, 0, 0, 255]);
    assert_eq!(pixels, expected);
}

#[test]
fn a_cut_out_shadow_leaves_clear_pixels() {
    let source: Vec<u8> =
        (0..8 * 8).flat_map(|index| if (2..5).contains(&(index % 8)) { [0, 0, 64, 64] } else { [0; 4] }).collect();
    let shadow = VectorShadow { dx: 1.0, is_cut_out: true, is_solid: true, ..VectorShadow::default() };
    for (draws_source, expected) in [(true, [0, 0, 64, 64, 64, 255, 0, 0]), (false, [0, 0, 0, 0, 0, 255, 0, 0])] {
        let mut pixels = vec![0; source.len()];
        let effect = VectorEffect { draws_source, shadows: vec![shadow], ..VectorEffect::default() };
        assert!(apply(&source, &mut pixels, [8, 8], &effect, &Transform::IDENTITY));
        let alpha: Vec<_> = (0..8).map(|x| pixels[(4 * 8 + x) * 4 + 3]).collect();
        assert_eq!(alpha, expected, "{draws_source}");
    }
}

#[test]
fn transparent_shadows_preserve_source_clamping_and_the_scale_guard() {
    let src = [200, 10, 255, 35, 20, 30, 40, 0];
    let mut out = [255; 8];
    let mut effect = VectorEffect { shadows: vec![shadow(0.5, 2.5, 4.0, 0xff80_4000)], ..VectorEffect::default() };
    assert!(apply(&src, &mut out, [2, 1], &effect, &Transform::IDENTITY));
    assert_eq!(out, [35, 10, 35, 35, 0, 0, 0, 0]);
    effect.draws_source = false;
    effect.blur = 3.0;
    assert!(apply(&src, &mut out, [2, 1], &effect, &Transform::IDENTITY));
    assert_eq!(out, [0; 8]);
    assert!(apply(&src, &mut out, [2, 1], &effect, &scaled(0.0)));
    assert_eq!(out, src);
}

#[test]
fn transparent_inner_and_outer_shadows_do_not_change_a_blurred_layer() {
    let src = image();
    let mut expected = vec![0; src.len()];
    let mut out = vec![0; src.len()];
    let mut effect = VectorEffect { blur: 1.5, is_linear: true, ..VectorEffect::default() };
    for visible in [false, true] {
        effect.shadows.clear();
        if visible {
            effect.shadows.push(shadow(2.0, 1.5, 3.0, 0xabcd_ef80));
        }
        assert!(apply(&src, &mut expected, [WIDTH, HEIGHT], &effect, &Transform::IDENTITY));
        effect.shadows.insert(0, shadow(-3.0, 0.0, 2.0, 0x1234_5600));
        effect.shadows.push(VectorShadow { is_inner: true, ..shadow(1.0, 2.0, 5.0, 0xff00_0000) });
        assert!(apply(&src, &mut out, [WIDTH, HEIGHT], &effect, &Transform::IDENTITY));
        assert_eq!(out, expected);
    }
}
