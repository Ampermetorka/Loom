#![forbid(unsafe_code)]

use loom_glass::{
    Number::*, PyramidPlan, Recipe, Rect, Rgba, Scene, Size, Style, flags, half_round, layout,
    pack, tint_rule,
};

fn scene(recipe: &Recipe, scale: f64, frame: Rect, radius: f64) -> Scene {
    recipe.scene(
        "recipe",
        Size::new(400., 300.),
        scale,
        &[(frame, radius)],
        1.,
    )
}
fn reference(scale: f64) -> Scene {
    scene(
        &Recipe::default(),
        scale,
        Rect::new(100., 75., 200., 150.),
        12.,
    )
}
fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} versus {expected}"
    );
}

#[test]
fn recipe_saturates_size_ramps_and_keeps_subdued_rules() {
    let recipe = Recipe::default();
    let light = recipe.inputs(150., 2.);
    near(light.num(BleedOpacity), 0.5 * 86. / 96., 1e-12);
    near(light.num(BleedAmount), 52.5, 1e-12);
    assert_eq!(light.num(InnerRefractionAmount), -60.);
    assert_eq!(recipe.inputs(400., 2.).num(ShadowRadius), 24.);
    assert_eq!(recipe.inputs(40., 2.).num(BlurOpacity0), 0.);
    let normal = reference(2.);
    near(normal.margin_width, 52.5, 1e-12);
    assert_eq!(normal.backdrop_scale, 0.5);
    let subdued = scene(
        &Recipe {
            subdued: true,
            ..Recipe::default()
        },
        2.,
        Rect::new(100., 75., 200., 150.),
        12.,
    );
    assert_eq!(subdued.margin_width, 16.);
    assert_eq!(subdued.rim.unwrap().opacity, 0.);
    assert_eq!(subdued.backdrop_scale, 0.25);
    let resting = scene(
        &Recipe {
            key_window: false,
            ..Recipe::default()
        },
        2.,
        Rect::new(0., 0., 60., 60.),
        30.,
    );
    assert_eq!(resting.margin_width, 0.5);
}

#[test]
fn backdrop_scale_switches_where_the_interior_blur_allows_it() {
    let scale = |recipe: &Recipe, width, height, display| {
        recipe
            .scene(
                "recipe",
                Size::new(2000., 2000.),
                display,
                &[(Rect::new(0., 0., width, height), 12.)],
                1.,
            )
            .backdrop_scale
    };
    for (dark, key_window, last, first) in [
        (false, true, 152.125, 152.141),
        (true, true, 156.734, 156.75),
        (false, false, 144.265, 144.282),
        (true, false, 153.484, 153.5),
    ] {
        let recipe = Recipe {
            dark,
            key_window,
            ..Recipe::default()
        };
        assert_eq!(scale(&recipe, last, last, 2.), 0.5);
        assert_eq!(scale(&recipe, first, first, 2.), 0.25);
        assert_eq!(scale(&recipe, last, last, 1.), 0.5);
        assert_eq!(scale(&recipe, last, last, 3.), 1. / 3.);
        assert_eq!(scale(&recipe, first, first, 3.), 0.25);
    }
    let recipe = Recipe::default();
    assert_eq!(scale(&recipe, 1200., 140., 2.), 0.5);
    assert_eq!(scale(&recipe, 1200., 300., 2.), 0.25);
    assert_eq!(
        scale(
            &Recipe {
                style: Style::Clear,
                ..Recipe::default()
            },
            800.,
            800.,
            2.
        ),
        0.5
    );
    assert_eq!(scale(&recipe, 130., 130., 3.), 0.5);
    assert_eq!(scale(&recipe, 131., 131., 3.), 1. / 3.);
}

#[test]
fn recipe_inputs_follow_the_size_in_every_style() {
    let recipe = Recipe::default();
    let big = recipe.inputs(800., 2.);
    near(big.num(BleedAmount), 280., 1e-9);
    assert_eq!(big.num(BleedBlurRadius), 160.);
    assert_eq!(big.num(OuterRefractionAmount), 200.);
    let clear = Recipe {
        style: Style::Clear,
        ..Recipe::default()
    }
    .inputs(40., 2.);
    near(clear.num(InnerRefractionAmount), -26., 1e-9);
    assert_eq!(clear.num(OuterRefractionAmount), 8.);
    near(clear.num(ShadowHeight), 16., 1e-9);
    let resting = Recipe {
        key_window: false,
        ..Recipe::default()
    };
    assert_eq!(resting.inputs(44., 2.).num(BlurOpacity0), 0.4);
    near(resting.inputs(300., 2.).num(BlurOpacity1), 0.8, 1e-9);
    let quiet = Recipe {
        dark: true,
        style: Style::Clear,
        key_window: false,
        ..Recipe::default()
    }
    .inputs(120., 2.);
    assert_eq!(quiet.num(BlurRadius), 10.);
    assert_eq!(quiet.num(BlurOpacity2), 1.);
    assert_eq!(quiet.num(FaceColorMatrixWhite), 0.8);
    assert_eq!(
        quiet.color("FaceColorMatrixFillColor"),
        Some(Rgba::new(1., 1., 1., 0.05))
    );
    let square = |m| scene(&recipe, 2., Rect::new(0., 0., m, m), 12.);
    near(
        square(220.).rim.unwrap().key_spread,
        std::f64::consts::FRAC_PI_2,
        1e-12,
    );
    assert_eq!(square(70.).elements[0].gradient_ovalization, 0.5);
}

#[test]
fn edge_highlight_is_one_pixel_and_brighter_above_two_x() {
    let recipe = Recipe::default();
    assert_eq!(recipe.inputs(100., 1.).num(KeyFillHighlightHeight), 1.);
    assert_eq!(
        recipe.inputs(100., 2.).num(KeyFillHighlightEffectOffset),
        -0.5
    );
    let dense = recipe.inputs(100., 3.);
    near(dense.num(KeyFillHighlightHeight), 1.6 / 3., 1e-12);
    near(dense.num(KeyFillHighlightColorBias), -0.3, 1e-12);
    let clear = Recipe {
        style: Style::Clear,
        ..Recipe::default()
    };
    assert_eq!(
        scene(&clear, 1., Rect::new(0., 0., 60., 60.), 12.).margin_width,
        1.
    );
}

#[test]
fn pyramid_compression_follows_the_stored_bounds() {
    let plan = |recipe: Recipe, m, canvas| {
        let o = (canvas - m) / 2.;
        PyramidPlan::new(&recipe.scene(
            "recipe",
            Size::new(canvas, canvas),
            2.,
            &[(Rect::new(o, o, m, m), 24.)],
            1.,
        ))
    };
    let small = plan(
        Recipe {
            dark: true,
            key_window: false,
            ..Recipe::default()
        },
        153.,
        340.,
    );
    assert!(small.no_base_mip);
    assert_eq!(small.pyramid_bounds(), [208, 208]);
    assert!(!small.pyramid_lossy_by_rule());
    let large = plan(Recipe::default(), 600., 1080.);
    assert_eq!(large.c, 0.5);
    assert_eq!(large.stored_size(), [768, 768]);
    assert_eq!(large.mips, 7);
    assert!(!large.capture_half);
}

#[test]
fn light_tint_grows_by_the_edge_pixel_of_the_display() {
    let offset = |scale, dark| {
        let tint = tint_rule::tint(&[0., 0.5, 1., 1.], dark, false, true);
        let recipe = Recipe {
            dark,
            tint: Some(tint),
            ..Recipe::default()
        };
        scene(&recipe, scale, Rect::new(0., 0., 200., 150.), 12.)
            .tint
            .unwrap()
            .fill_offset
    };
    assert_eq!(offset(1., false), -1.);
    assert_eq!(offset(2., false), -0.5);
    near(offset(3., false), -1.6 / 3., 1e-12);
    assert_eq!(offset(1., true), 0.);
}

#[test]
fn three_pixel_capture_texels_snap_to_the_power_of_two_grid() {
    let plan = PyramidPlan::new(&reference(3.));
    near(plan.c, 1., 1e-12);
    assert_eq!(plan.grid, 32);
    assert_eq!(plan.tex_coord_base(), [-78, -85]);
}

#[test]
fn packer_flags_and_half_fields() {
    let scene = reference(2.);
    assert_eq!(flags(&scene.inputs).name(), "all");
    let u = pack(&scene, &PyramidPlan::new(&scene).geometry());
    assert_eq!(u.len(), layout::COUNT);
    for &value in &u[layout::FACE_CM0..layout::SHADOW_CM0 + 12] {
        assert_eq!(value, half_round(value));
        let exponent = (value.abs().to_bits() >> 23) as i32 - 127;
        let step = 2f32.powi(exponent.max(-14) - 10);
        assert_eq!(value, (value / step).round_ties_even() * step);
        assert!(value.abs() <= 65504. || value.is_infinite());
    }
    assert_eq!(u[layout::ELEMENT_COUNT], 1.);
    assert_eq!(u[layout::ELEMENTS], 200.);
    assert_eq!(u[layout::ELEMENTS + 1], 150.);
    near(
        f64::from(u[layout::CLAMP_LIMIT]),
        1.06961_f64.powf(1. / 2.2),
        1e-6,
    );
}

#[test]
fn pyramid_plan_for_the_reference_geometry() {
    let plan = PyramidPlan::new(&reference(2.));
    assert_eq!(plan.c, 1.);
    assert_eq!(plan.cap_origin, [46, 21]);
    assert_eq!(plan.cap_size, [308, 258]);
    assert!(plan.no_base_mip);
    assert_eq!(plan.stored_size().map(|n| n % 64), [0, 0]);
    assert!(plan.mips > 1);
    let g = plan.geometry();
    assert_eq!(g.texels_per_point, 0.5);
    assert!(g.origin_points.x <= 46.);
}
