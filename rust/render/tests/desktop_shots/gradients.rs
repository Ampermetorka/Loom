use crate::{desktop_input::Screen, picture::Picture, pointer::surface};

const SCRUB: &str = r#", duration: 1, curve: "linear").scrub(by: 0.5)"#;

fn shot(source: &str, scale: f32) -> Picture {
    Screen::open(source, surface(100., 100.)).picture_at(scale)
}

fn gradient(look: &str) -> Picture {
    shot(&format!("ZStack {{ Rect().{look}.frame(width: 80, height: 60).cornerRadius(12) }}.fillWidth().fillHeight()"), 2.)
}

fn stack(body: &str) -> Picture {
    shot(&format!("ZStack {{ {body} }}.fillWidth().fillHeight()"), 2.)
}

fn line(suffix: &str) -> Picture {
    stack(&format!(r##"Path("M0 0 H160").frame(width: 80, height: 40).border("#ff0000", 4){suffix}"##))
}

#[test]
fn nested_inverted_masks_leave_only_the_outer_strips() {
    let mask = ".keyframes(maskWidth: [40, 40], maskInvert: true, duration: 1).scrub(by: 0.5)";
    let filled = r##"Rect().fill("#ff0000").frame(width: 80, height: 60)"##;
    let strip = r##"Rect().fill("#ff0000").frame(width: 20, height: 60)"##;
    let masked = stack(&format!("ZStack {{ {filled}{mask} }}.frame(width: 80, height: 60){mask}"));
    assert_eq!(masked, stack(&format!("{strip}.offset(x: -30); {strip}.offset(x: 30)")));
    assert_ne!(masked, stack(filled));
}

#[test]
fn mask_keyframes_clip_the_whole_group() {
    let group = r##"ZStack { Rect().fill("#ff0000").frame(width: 80, height: 60); Rect().fill("#0000ff").frame(width: 20, height: 20) }.frame(width: 80, height: 60)"##;
    let render = |suffix: &str| stack(&format!("{group}{suffix}"));
    let plain = render("");
    let hidden = render(".opacity(0)");
    assert_eq!(render(".keyframes(maskWidth: [0, 0], duration: 1).scrub(by: 0.5)"), hidden);
    assert_eq!(render(".keyframes(maskWidth: [0, 0], maskInvert: true, duration: 1).scrub(by: 0.5)"), plain);
    let clipped = render(&format!(".keyframes(maskWidth: [20, 60]{SCRUB}"));
    assert_eq!(clipped, stack(&group.replace("width: 80", "width: 40")));
    assert_ne!(clipped, plain);
    let rounded = render(".keyframes(maskWidth: [40, 40], maskRadius: [16, 16], duration: 1).scrub(by: 0.5)");
    let inverted = render(".keyframes(maskWidth: [40, 40], maskRadius: [16, 16], maskInvert: true, duration: 1).scrub(by: 0.5)");
    for (curve, is_same) in [("continuous", false), ("circular", true)] {
        for (invert, picture) in [("", &rounded), (", maskInvert: true", &inverted)] {
            let curved =
                render(&format!(r#".keyframes(maskWidth: [40, 40], maskRadius: [16, 16]{invert}, maskCurve: "{curve}", duration: 1).scrub(by: 0.5)"#));
            assert_eq!(curved == *picture, is_same, "{curve}{invert}");
        }
    }
    assert_ne!(rounded, clipped);
    assert_ne!(inverted, rounded);
    assert_ne!(inverted, plain);
    assert_ne!(inverted, hidden);
}

#[test]
fn a_clipped_group_outside_its_parent_still_casts_its_shadow_inside() {
    let glow = ".shadow(color: .blue, radius: 0, x: -20, y: 0, opacity: 1, path: false)";
    let show = |clip: &str, own: &str, outer: &str| {
        let moved = "Rect().fill(.red).frame(width: 10, height: 10).offset(x: 20)";
        let group = format!("ZStack {{ {moved} }}.frame(width: 100, height: 100){clip}{own}");
        stack(&format!("ZStack {{ ZStack {{ {group} }}.frame(width: 100, height: 100){outer} }}.frame(width: 60, height: 60).clip()"))
    };
    let empty = show("", "", "");
    for (own, outer) in [(glow, ""), ("", glow)] {
        let plain = show("", own, outer);
        assert_ne!(plain, empty);
        assert_eq!(show(".clip()", own, outer), plain);
    }
}

#[test]
fn shadow_keyframes_replace_opacity_and_preserve_color() {
    let render = |suffix: &str| stack(&format!("Rect().fill(.white).frame(width: 48, height: 36){suffix}"));
    let shadow = r##".shadow(color: "#ff0000", radius: 5, opacity: 0.1)"##;
    let frames = format!(".keyframes(shadowOpacity: [0, 1]{SCRUB}");
    let middle = render(&format!("{shadow}{frames}"));
    assert_ne!(middle, render(shadow));
    assert_eq!(middle, render(r##".shadow(color: "#ff0000", radius: 5, opacity: 0.5)"##));
    assert_eq!(render(&format!(".shadow(5){frames}")), render(".shadow(color: .black, radius: 5, opacity: 0.5)"));
}

#[test]
fn animated_stroke_matches_trimmed_curve_and_retains_unanimated_endpoint() {
    let render = |suffix: &str| stack(&format!(r##"Path("M0 0 Q50 80 100 0").frame(width: 80, height: 60).border("#ff0000", {suffix}"##));
    let expected = render("4).stroke(start: 0.25, end: 0.75)");
    assert_eq!(render(&format!("2).keyframes(strokeStart: [-1, 0.5], strokeEnd: [0.5, 2], lineWidth: [-2, 8]{SCRUB}")), expected);
    assert_ne!(expected, render("2)"));
    assert_eq!(render(&format!("2).keyframes(strokeStart: [0, 0.5], strokeEnd: [0.5, 1], lineWidth: [2, 6]{SCRUB}")), expected);
    assert_eq!(render(&format!("4).stroke(start: 0.25, end: 1).keyframes(strokeEnd: [0.5, 1]{SCRUB}")), expected);
}

#[test]
fn path_geometry_keeps_the_original_fit() {
    let frames = r#".keyframes(path: ["M0 0 H160", "M0 0 H80", "M0 0 H40"], times: [0, 0.25, 1], duration: 1, curve: "linear")"#;
    assert_eq!(line(&format!("{frames}.scrub(by: 0.125)")), line(".stroke(0.75)"));
    assert_eq!(line(&format!("{frames}.scrub(by: 0.25).stroke(0.5)")), line(".stroke(0.25)"));
    assert_eq!(line(&format!("{frames}.scrub(by: 1)")), line(".stroke(0.25)"));
}

#[test]
fn path_geometry_gives_each_incompatible_shape_an_equal_interval() {
    let render = |fraction: f64| {
        stack(&format!(
            r##"Path("M0 0 H80 V40 Z").frame(width: 80, height: 40).background("#ff0000").keyframes(path: ["M0 0 H80 V40 Z", "M0 0 H80 V40 H0 Z", "M0 0 H40 V40 H0 Z"], times: [0, 0.1, 1], duration: 1, curve: "linear").scrub(by: {fraction:?})"##
        ))
    };
    assert_eq!(render(0.), render(0.32));
    assert_ne!(render(0.32), render(0.34));
    assert_eq!(render(0.34), render(0.66));
    assert_ne!(render(0.66), render(0.67));
    assert_eq!(render(0.67), render(1.));
}

#[test]
fn dash_phase_moves_by_points_in_fitted_path() {
    let shifted = line(&format!(".dash([10, 10]).keyframes(dashPhase: [0, 20]{SCRUB}"));
    assert_ne!(shifted, line(".dash([10, 10])"));
    assert_eq!(shifted, line(&format!(".dash([10, 10]).keyframes(lineDashPhase: [-20, 0]{SCRUB}")));
}

#[test]
fn gradient_keyframes_match_static_stops_and_colors() {
    let base = r##"gradient(colors: ["#ffffff", "#ffffff", "#ffffff"], angle: 90)"##;
    let tracks = r##"keyframes(gradientColors: [["#ff0000", "#00ff00", "#0000ff"], ["#0000ff", "#00ff00", "#ff0000"]], gradientStops: [[0, 0, 1], [0, 0.5, 1]], duration: 1, curve: "linear")"##;
    let animated = gradient(&format!("{base}.{tracks}.scrub(by: 0.5)"));
    assert_eq!(animated, gradient(r##"gradient(colors: ["#800080", "#00ff00", "#800080"], stops: [0, 0.25, 1], angle: 90)"##));
    assert_ne!(animated, gradient(base));
}

#[test]
fn stops_in_any_order_are_sorted() {
    assert_eq!(
        gradient(r##"gradient(colors: ["#ff0000", "#0000ff"], stops: [1, 0.2], start: [0, 1], end: [0, 0])"##),
        gradient(r##"gradient(colors: ["#0000ff", "#ff0000"], stops: [0.2, 1], start: [0, 1], end: [0, 0])"##)
    );
}

#[test]
fn keyframes_keep_the_color_of_a_clear_stop() {
    let base = r##"gradient(colors: ["#ffffff", "#ffffff"], angle: 90)"##;
    for (from, to, middle) in [("#ffffff00", "#ffffff00", "#ffffff00"), ("#ffffff00", "#ff000000", "#ff808000"), ("#ffffff00", "#ff0000", "#ff808080")] {
        let tracks = format!(r##"keyframes(gradientColors: [["#ffffff", "{from}"], ["#ffffff", "{to}"]], duration: 1, curve: "linear")"##);
        let expected = gradient(&format!(r##"gradient(colors: ["#ffffff", "{middle}"], angle: 90)"##));
        assert_eq!(gradient(&format!("{base}.{tracks}.scrub(by: 0.5)")), expected, "{middle}");
    }
}

#[test]
fn invalid_gradient_counts_leave_the_model_alone() {
    let base = r##"gradient(colors: ["#ff0000", "#0000ff"], angle: 90)"##;
    let tracks = r##"keyframes(gradientColors: [["#ffffff"], ["#000000", "#000000", "#ffffff"]], gradientStops: [[0], [1]], duration: 1)"##;
    assert_eq!(gradient(&format!("{base}.{tracks}.scrub(by: 0.5)")), gradient(base));
}

#[test]
fn a_zero_length_svg_linear_gradient_is_the_last_stop() {
    let painted = |body: &str| stack(&format!(r#"Svg("""<svg viewBox="0 0 100 100">{body}</svg>""").frame(width: 100, height: 100)"#));
    let gradient = r#"<defs><linearGradient id="none" x2="0"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs>"#;
    let filled = r#"<rect width="100" height="100" fill="blue"/>"#;
    assert_eq!(painted(&format!(r#"{gradient}<rect width="100" height="100" fill="url(#none)"/>"#)), painted(filled));
    assert_ne!(painted(filled), painted(""));
}

#[test]
fn an_image_with_zero_tint_opacity_matches_a_hidden_image_even_when_blurred() {
    let painted = |suffix: &str| {
        Screen::open(&format!(r#"Image("photo"){suffix}.frame(width: 40, height: 40)"#), surface(40., 40.)).picture()
    };
    let hidden = painted(".hidden(true)");
    assert_ne!(painted(""), hidden);
    for blur in ["", ".blur(4)"] {
        assert_ne!(painted(&format!(".tint(.red){blur}")), hidden, "{blur}");
        assert_eq!(painted(&format!(".tint(.red, opacity: 0){blur}")), hidden, "{blur}");
    }
}

#[test]
fn a_diagonal_band_of_light_is_drawn() {
    let nothing = gradient(r#"fill("clear")"#);
    assert_ne!(gradient(r##"gradient(colors: ["#ff000000", "#ff0000", "#ff000000"], start: [0, 0], end: [1, 1])"##), nothing);
    assert_eq!(gradient(r##"gradient(colors: ["#ff000000", "#ff000000", "#ff000000"], start: [0, 0], end: [1, 1])"##), nothing);
}

#[test]
fn a_band_of_light_is_drawn_on_a_turned_view() {
    for angle in [45, 90] {
        let band = |middle: &str| gradient(&format!(r##"gradient(colors: ["#ff000000", "{middle}", "#ff000000"], angle: {angle}).rotation(20)"##));
        assert_ne!(band("#ff0000"), band("#ff000000"));
    }
}

#[test]
fn a_fading_gradient_mixes_colors_and_opacity_apart() {
    let gray = 128.;
    let mixed = |from: [f64; 4], to: [f64; 4], t: f64| {
        let ink: Vec<f64> = from.iter().zip(to).map(|(from, to)| from + (to - from) * t).collect();
        [0, 1, 2].map(|i| ink[i] * ink[3] + gray * (1. - ink[3]))
    };
    let (white, orange, clear) = ([255., 255., 255., 1.], [255., 136., 0., 1.], [0., 0., 0., 0.]);
    let (blue, half) = ([0., 0., 255., 0.], [0., 0., 255., 128. / 255.]);
    let fades: [(&[&str], &[[f64; 4]]); 6] = [
        (&["#ffffff", "clear"], &[white, clear]),
        (&["#00000000", "#ff8800"], &[clear, orange]),
        (&["#ff8800", "#0000ff00"], &[orange, blue]),
        (&["#ff8800", "#0000ff80"], &[orange, half]),
        (&["#ffffff", "#ffffff00"], &[white, [255., 255., 255., 0.]]),
        (&["#ff8800", "clear", "#ffffff"], &[orange, clear, white]),
    ];
    let shapes: [(&str, f64, fn(f64) -> (f64, f64)); 4] = [
        (", angle: 0)", 3., |t| (t * 160., 60.)),
        (", angle: 0).cornerRadius(12)", 3., |t| (t * 160., 60.)),
        (r#", type: "radial")"#, 4., |t| (80. + t * 80., 60.)),
        (r#", type: "radial", start: [0, 0], end: [1, 1]).cornerRadius(12)"#, 3., |t| (t * 160. * 0.8, t * 120. * 0.6)),
    ];
    for (names, inks) in fades {
        for (style, accuracy, at) in shapes {
            let colors = names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
            let source = format!(
                r##"ZStack {{ Rect().gradient(colors: [{colors}]{style}.frame(width: 80, height: 60) }}.fillWidth().fillHeight().background("#808080")"##
            );
            let picture = shot(&source, 2.);
            for t in [0.15, 0.3, 0.45, 0.6, 0.75, 0.9] {
                let place = at(t);
                let (x, y) = ((20. + place.0) as usize, (40. + place.1) as usize);
                let part = t * (inks.len() - 1) as f64;
                let i = (part as usize).min(inks.len() - 2);
                let expected = mixed(inks[i], inks[i + 1], part - i as f64);
                let [b, g, r, _] = picture.pixels[y * picture.width + x];
                for (value, goal) in [r, g, b].into_iter().zip(expected) {
                    assert!((f64::from(value) - goal).abs() <= accuracy, "{names:?}{style} at {t}: {value} is not {goal}");
                }
            }
        }
    }
}

#[test]
fn a_fading_gradient_keeps_its_middle_color() {
    let three = gradient(r##"gradient(colors: ["#ff0000", "#00ff00", "#0000ff"], angle: 45).opacity(0.5)"##);
    assert_ne!(three, gradient(r##"gradient(colors: ["#ff0000", "#0000ff"], angle: 45).opacity(0.5)"##));
}

#[test]
fn full_turns_keep_the_first_color_on_the_starting_ray() {
    let turn = |angle: f64| {
        let source = format!(
            "Rect().frame(width: 100, height: 100)\n    .gradient(type: \"conic\", colors: [\"#ff0000\", \"#0000ff\"], center: [0.5, 0.505], startAngle: {angle:?})"
        );
        shot(&source, 1.)
    };
    let original = turn(0.);
    assert_eq!(original, turn(2. * std::f64::consts::PI));
    assert_eq!(original, turn(-2. * std::f64::consts::PI));
}

#[test]
fn turned_conic_keeps_the_parents_rounded_clip() {
    let clipped = |angle: u32| {
        let source = format!(
            "ZStack {{\n    Rect().frame(width: 100, height: 100)\n        .gradient(type: \"conic\", colors: [\"#ff0000\", \"#ff0000\"]).rotation({angle})\n}}.frame(width: 100, height: 100).cornerRadius(24).clip()"
        );
        shot(&source, 1.)
    };
    assert_eq!(clipped(0), clipped(90));
}

#[test]
fn conic_keyframes_preserve_turns_and_override_end_point() {
    let base = r##"gradient(type: "conic", colors: ["#ff0000", "#00ff00", "#0000ff"], center: [0.25, 0.5]"##;
    let animated =
        format!(r#"{base}, end: [0.75, 0.5]).keyframes(startAngle: [0, 6.283185307179586, 0], times: [0, 0.25, 1], duration: 1, curve: "linear")"#);
    let quarter = gradient(&format!("{base}, startAngle: 1.5707963267948966)"));
    let reverse = gradient(&format!("{base}, startAngle: 4.71238898038469)"));
    assert_ne!(quarter, reverse);
    assert_eq!(gradient(&format!("{animated}.scrub(by: 0.0625)")), quarter);
    assert_eq!(gradient(&format!("{animated}.scrub(by: 0.4375)")), reverse);
    assert_eq!(gradient(&format!("{animated}.scrub(by: 0.25)")), gradient(&format!("{base})")));
}

#[test]
fn conic_starts_at_the_given_angle_around_its_center() {
    let colors = r##"colors: ["#ff0000", "#00ff00", "#0000ff"], locations: [0, 0.25, 1]"##;
    let conic = format!(r#"gradient(type: "conic", {colors}"#);
    let original = gradient(&format!("{conic})"));
    assert_ne!(original, gradient(&format!("gradient({colors})")));
    let turned = gradient(&format!("{conic}, startAngle: 1.5707963267948966)"));
    assert_ne!(original, turned);
    assert_eq!(turned, gradient(&format!("{conic}, start: [0.5, 0.5], end: [0.5, 1])")));
    let shifted = gradient(&format!("{conic}, center: [0.25, 0.5])"));
    assert_ne!(original, shifted);
    assert_eq!(shifted, gradient(&format!("{conic}, start: [0.25, 0.5], end: [0, 0], startAngle: 0)")));
}
