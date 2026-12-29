#![forbid(unsafe_code)]

use loom_glass::{Number, PyramidPlan, Recipe, Rect, Size, layout, pack};

fn half_round(value: f32) -> f32 {
    let exponent = (value.abs().to_bits() >> 23) as i32 - 127;
    let step = 2f32.powi(exponent.max(-14) - 10);
    let rounded = (value / step).round_ties_even() * step;
    if rounded.abs() > 65504. {
        f32::INFINITY.copysign(value)
    } else {
        rounded
    }
}

#[test]
fn the_uniforms_hold_the_numbers_of_their_names() {
    let mut scene = Recipe::default().scene(
        "recipe",
        Size::new(400., 300.),
        2.,
        &[(Rect::new(100., 75., 200., 150.), 12.)],
        1.,
    );
    for (k, number) in Number::ALL.iter().enumerate() {
        scene
            .inputs
            .numbers
            .set_named(number.name(), 0.25 + k as f64 / 128.);
    }
    let u = pack(&scene, &PyramidPlan::new(&scene).geometry());
    let field = |key| {
        layout::FIELDS
            .iter()
            .find(|(name, _)| *name == key)
            .unwrap()
            .1
    };
    let places = [
        (field("inner_refraction_amount"), "InnerRefractionAmount"),
        (field("outer_refraction_amount"), "OuterRefractionAmount"),
        (field("refraction_threshold0"), "RefractionDistance0"),
        (field("refraction_threshold1"), "RefractionDistance1"),
        (field("edge_bleed_amount"), "BleedAmount"),
        (field("shadow_amount"), "ShadowAmount"),
        (field("shadow_contribution"), "ShadowVibrancyContribution"),
        (field("ring_shadow_stroke_width"), "RingShadowStrokeWidth"),
        (field("ring_shadow_radius"), "RingShadowBlurRadius"),
        (field("aberration_offset"), "AberrationOffset"),
        (field("sdr_white_value"), "SDRHoldingToneWhite"),
        (field("blur_dist0"), "BlurDistance0"),
        (field("blur_dist0") + 1, "BlurDistance1"),
        (field("blur_dist0") + 2, "BlurDistance2"),
        (field("blur_dist0") + 3, "BlurDistance3"),
        (field("blur_alpha0"), "BlurOpacity0"),
        (field("edge_bleed_dist0"), "BleedDistance0"),
        (field("edge_bleed_dist1"), "BleedDistance1"),
        (field("edge_bleed_opacity"), "BleedOpacity"),
        (field("face_opacity"), "FaceOpacity"),
        (field("shadow_dist_offset"), "ShadowDistanceOffset"),
        (field("shadow_opacity"), "ShadowOpacity"),
        (field("refraction_opacity"), "RefractionOpacity"),
        (field("sdr_shadow_dist0"), "SDRGradientDistance0"),
        (field("ring_shadow_opacity"), "RingShadowOpacity"),
        (field("ring_shadow_mask"), "RingShadowMask"),
        (field("key_fill_highlight_height"), "KeyFillHighlightHeight"),
        (
            field("key_fill_highlight_effect_offset"),
            "KeyFillHighlightEffectOffset",
        ),
        (
            field("key_fill_highlight_color_bias"),
            "KeyFillHighlightColorBias",
        ),
        (field("aberration_amount"), "AberrationAmount"),
    ];
    for (place, name) in places {
        let half = (field("face_cm0")..field("shadow_cm0") + 12).contains(&place)
            || (field("blur_alpha0")..field("aberration_dir") + 2).contains(&place);
        let value = scene.inputs.num_named(name) as f32;
        assert_eq!(
            u[place],
            if half { half_round(value) } else { value },
            "{name}"
        );
    }
    assert_eq!(
        u[field("blur_alpha0") + 3],
        half_round(
            (scene.inputs.num_named("BlurOpacity2") - scene.inputs.num_named("BlurOpacity3"))
                as f32
        )
    );
    let start = field("sdf_tr");
    assert_eq!(&u[start..start + 4], [1., 0., 0., 1.]);
}
