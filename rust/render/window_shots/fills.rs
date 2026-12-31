use super::*;

const LINEAR: &str = ".animation(duration: 1, curve: \"linear\")";
const RED_TO_BLUE: &str = "MetalView(\"gradient\", \"#FF0000\", \"#0000FF\", 90";

fn open(source: &str) -> Shown {
    Shown::open(source, 200., 200., 1.)
}

fn shot(source: &str, width: f64, height: f64) -> Shot {
    Shown::open(source, width, height, 1.).shot()
}

fn check(shown: &mut Shown, times: &[(f64, bool)]) {
    for &(now, moves) in times {
        assert_eq!(shown.moves(now), moves, "{now}");
    }
}

#[test]
fn only_a_moving_grid_asks_for_frames() {
    for (name, moves) in [("gradient", false), ("aurora", true), ("meshGradient", true), ("packaged", false)] {
        let view = |animated: bool| open(&format!("MetalView(\"{name}\", \"red\", \"blue\", animated: {animated}).frame(width: 60, height: 60)")).moves(0.);
        assert!(!view(false), "{name}");
        assert_eq!(view(true), moves, "{name}");
    }
}

#[test]
fn a_fill_nobody_sees_asks_for_no_frames() {
    for (modifiers, moves) in [("", true), (".offset(x: 120)", true), (".offset(x: 135)", false), (".scale(0)", false)] {
        let page = format!("ZStack {{ MetalView(\"blob\", \"red\", [7], animated: true).frame(width: 60, height: 60){modifiers} }}.frame(width: 200, height: 200)");
        assert_eq!(open(&page).moves(0.), moves, "{modifiers}");
    }
    for background in ["", ".background(\"red\")"] {
        assert!(open(&format!("MetalView(\"blob\", \"red\", [7], animated: true).frame(width: 60, height: 60){background}.mask(image: \"star\")")).moves(0.), "{background}");
    }
}

#[test]
fn a_blob_is_drawn_in_place_of_a_gradient_and_inside_round_corners() {
    let blob = |arguments: &str, look: &str| shot(&format!("MetalView(\"blob\", \"red\", {arguments}).frame(width: 100, height: 100){look}"), 100., 100.);
    let plain = blob("[7]", "");
    assert_ne!(plain, shot("Rect().frame(width: 100, height: 100)", 100., 100.));
    assert_eq!(plain, blob("[7]", ".gradient(colors: [\"blue\", \"blue\"])"));
    assert_ne!(blob("[7, 12, 0.7, 0.05]", ""), blob("[7, 12, 0.7, 0.05]", ".cornerRadius(50)"));
}

fn small(passes: &str) -> Shot {
    shot(&format!("{RED_TO_BLUE}, still: true, passes: {passes}).frame(width: 32, height: 8).background(\"#00FF00\")"), 32., 8.)
}

#[test]
fn a_still_view_runs_its_passes_with_a_resolution_for_each_axis() {
    let (sharp, soft) = (small("[]"), small("[[\"blur\": 6, \"edge\": \"extend\"]]"));
    assert!(soft.rgb(0., 4.)[2] > sharp.rgb(0., 4.)[2] + 10);
    assert_eq!(soft.rgb(0., 0.)[1], 0);
    let edge = |scale: &str| small(&format!("[[\"blur\": 1, \"edge\": \"extend\", \"scale\": {scale}]]")).rgb(0., 4.)[2];
    assert!(edge("[1, 0.125]").abs_diff(edge("1")) <= 1);
    assert!(edge("[0.125, 1]") > edge("1") + 10);
}

#[test]
fn a_blur_within_a_part_is_cut_to_the_fill_and_an_empty_part_is_dropped() {
    let gradient = |within: &str, scale: &str| {
        let region = if within.is_empty() { "\"edge\": \"extend\"".to_owned() } else { format!("\"within\": [{within}]") };
        shot(&format!("{RED_TO_BLUE}, passes: [[\"blur\": 6, \"scale\": {scale}, {region}]]).frame(width: 100, height: 60)"), 100., 60.)
    };
    let full = gradient("", "1");
    for rect in ["120, 0, 10, 10", "-10, 0, 10, 10", "20, 60, 10, 20", "20, -20, 10, 10"] {
        assert_eq!(gradient(rect, "1"), full, "{rect}");
    }
    let scale = "[0.375, 0.625]";
    assert_eq!(gradient("99, -10, 20, 10", scale), gradient("", scale));
    let partial = gradient("-4.5, -12, 30, 100", scale);
    assert_eq!(partial, gradient("0, 0, 25.5, 60", scale));
    assert_ne!(partial, gradient("", scale));
}

#[test]
fn an_extended_fill_does_not_sample_a_fringe_at_fractional_sizes() {
    let shown = shot("ZStack { MetalView(\"gradient\", \"#FF0000\", \"#FF0000\", 90, passes: [[\"blur\": 4, \"edge\": \"extend\"]]).frame(width: 64.25, height: 40.25) }.frame(width: 84, height: 60).background(\"#FFFFFF\")", 84., 60.);
    assert_eq!([shown.rgb(71., 30.)[1], shown.rgb(42., 47.)[1]], [0, 0]);
}

#[test]
fn a_call_background_tweens_colors_and_phase_from_the_shown_value() {
    let call = |color: &str, phase: u32| {
        open(&format!("state first = \"{color}\"\nstate phase = {phase}\non change(color, turn) {{ first = color; phase = turn }}\nMetalView(\"meshGradient\", first, \"#626ED5\", \"#A667D5\", \"#7664DA\", phase, [1, 1, 0], [-0.1, -0.1, 1.2, 1.2], animated: true, animatesArgs: true, clock: [\"speed\": 0]).frame(width: 200, height: 200){LINEAR}"))
    };
    let mut stage = call("#FC0000", 0);
    assert!(!stage.moves(0.));
    stage.send_at(1., "change", &[StateInput::Text("#0000FC"), StateInput::Int(2)]);
    assert!(stage.moves(1.));
    assert_eq!(stage.at(1.5).shot(), call("#7E007E", 1).shot());
    stage.send_at(1.5, "change", &[StateInput::Text("#00FC00"), StateInput::Int(3)]);
    assert!(stage.moves(1.5));
    assert_eq!(stage.at(2.).shot(), call("#3F7E3F", 2).shot());
    assert!(!stage.moves(2.5));
    assert_eq!(stage.at(3.).shot(), call("#00FC00", 3).shot());
}

#[test]
fn passes_take_a_new_goal_without_opting_into_moving_arguments() {
    let gradient = |radius: u32, left: u32| {
        open(&format!("state radius = {radius}\nstate left = {left}\nstate scale = 1.0\non change(blur, start, size) {{ radius = blur; left = start; scale = size }}\n{RED_TO_BLUE}, still: true, passes: [[\"blur\": [radius, 0], \"within\": [left, 0, 80, 200], \"scale\": scale]]).frame(width: 200, height: 200){LINEAR}"))
    };
    let change = |stage: &mut Shown, now: f64, radius: i64, scale: f64| {
        stage.send_at(now, "change", &[StateInput::Int(radius), StateInput::Int(50), StateInput::Double(scale)]);
        stage.moves(now)
    };
    let mut stage = gradient(2, 10);
    assert!(!stage.moves(0.));
    assert!(change(&mut stage, 1., 10, 1.));
    assert_eq!(stage.at(1.5).shot(), gradient(6, 30).shot());
    assert!(change(&mut stage, 1.5, 2, 1.));
    assert_eq!(stage.at(2.).shot(), gradient(4, 40).shot());
    assert!(!change(&mut stage, 2.1, 2, 0.5));
    assert!(change(&mut stage, 3., 10, 0.5));
    stage.surface.reduces_motion = true;
    assert!(!stage.moves(3.1));
}

#[test]
fn passes_read_the_output_before_them_and_mix_in_linear_light() {
    let gradient = |passes: &str| shot(&format!("ZStack {{ {RED_TO_BLUE}, passes: [{passes}]).frame(width: 64, height: 40) }}.frame(width: 64, height: 40).background(\"#FFFFFF\")"), 64., 40.);
    let (across, down) = ("[\"blur\": [10, 0]]", "[\"blur\": [0, 6]]");
    assert_eq!(gradient(""), gradient("[\"blur\": 0, \"scale\": 0.125]"));
    let (first, both) = (gradient(across), gradient(&format!("{across}, {down}")));
    assert!(first.rgb(0., 20.)[1] > 90);
    assert_eq!(first.rgb(32., 0.)[1], 0);
    assert!(both.rgb(32., 0.)[1] > 90 && both.rgb(0., 0.)[1] > both.rgb(32., 0.)[1] + 30);
    let blue = |light: &str| gradient(&format!("[\"blur\": 12, {light}\"edge\": \"extend\"]")).rgb(0., 20.)[2];
    assert!(blue("\"linear\": true, ") > blue("") + 5);
    let [red, green, _] = gradient("[\"blur\": 4, \"within\": [0, 0, 8, 40]]").rgb(63., 20.);
    assert!(red > 210 && green == 0);
}

#[test]
fn a_blurred_blob_keeps_its_transparency_and_turns_with_its_view() {
    let blob = |radius: u32| shot(&format!("ZStack {{ MetalView(\"blob\", \"#FF0000\", [7, 12, 0.3], [1, 0, 1], passes: [[\"blur\": [{radius}, 0]]]).frame(width: 100, height: 100).opacity(0.5).rotation(90) }}.frame(width: 140, height: 140).background(\"#FFFFFF\")"), 140., 140.);
    let (sharp, soft) = (blob(0), blob(10));
    let green = |shown: &Shot, x: f64, y: f64| shown.rgb(x, y)[1];
    assert!(green(&soft, 70., 70.).abs_diff(128) <= 3);
    assert!(green(&soft, 70., 105.) < green(&sharp, 70., 105.) - 10);
    assert_eq!([green(&soft, 105., 70.), green(&soft, 70., 121.)], [255, 255]);
}

#[test]
fn the_motion_of_a_fill_needs_an_opt_in_and_follows_the_speed_of_its_view() {
    for (tweens, speed) in [(false, 1.), (true, 0.), (true, 2.)] {
        let mut stage = open(&format!("state angle = 90\non turn() {{ angle = 180 }}\nMetalView(\"gradient\", \"red\", \"blue\", angle, animatesArgs: {tweens}).frame(width: 100, height: 100){LINEAR}.speed({speed})"));
        assert!(!stage.moves(0.));
        stage.send_at(1., "turn", &[]);
        check(&mut stage, &[(1., tweens && speed > 0.), (1.6, false)]);
    }
}

#[test]
fn delayed_copies_of_a_fill_keep_their_own_arguments_until_the_last_one_settles() {
    let row = |color: &str, radius: u32, look: &str| format!("MetalView(\"gradient\", \"{color}\", \"{color}\", 90, passes: [[\"blur\": {radius}]]).frame(width: 100, height: 20){look}\n");
    let mut stage = open(&format!("state color = \"#FC0000\"\nstate radius = 2\non change() {{ color = \"#0000FC\"; radius = 10 }}\nZStack {{ MetalView(\"gradient\", color, color, 90, animatesArgs: true, passes: [[\"blur\": radius]]).frame(width: 100, height: 20){LINEAR} }}.frame(width: 100, height: 20).replicate(count: 2, y: 30, delay: 0.25)"));
    assert!(!stage.moves(0.));
    stage.send_at(1., "change", &[]);
    assert!(stage.moves(1.));
    let halfway = format!("ZStack {{ {}{} }}.frame(width: 100, height: 20)", row("#7E007E", 6, ""), row("#BD003F", 4, ".offset(y: 30)"));
    assert_eq!(stage.at(1.5).shot(), open(&halfway).shot());
    check(&mut stage, &[(2.1, true), (2.3, false)]);
}

#[test]
fn a_hidden_fill_drops_its_motion_and_comes_back_at_its_goal() {
    let mut stage = open(&format!("state gone = false\nstate angle = 90\non change(to, hides) {{ angle = to; gone = hides }}\nMetalView(\"gradient\", \"red\", \"blue\", angle, animatesArgs: true, passes: [[\"blur\": 4]]).frame(width: 100, height: 100).hidden(gone){LINEAR}"));
    assert!(!stage.moves(0.));
    for (now, angle, hides, moves) in [(1., 180, false, true), (1.1, 180, true, false), (1.2, 270, false, false)] {
        stage.send_at(now, "change", &[StateInput::Int(angle), StateInput::Bool(hides)]);
        assert_eq!(stage.moves(now), moves, "{now}");
    }
}

#[test]
fn untrusted_fills_take_only_a_complete_bounded_chain() {
    let source = format!("state chain = []\non fill(count, blur, scale) {{ chain = map(range(count), i => [\"blur\": blur, \"scale\": scale, \"edge\": \"extend\"]) }}\non ask() {{ chain = [[\"blur\": 100, \"scale\": 0.125, \"edge\": \"extend\"], [\"shader\": \"external\"]] }}\n{RED_TO_BLUE}, passes: chain).frame(width: 200, height: 200)");
    let mut stage = Shown::trusted(&source, [200., 200.], 1., 0., Trust::Untrusted);
    let plain = stage.shot();
    let mut fill = |now: f64, count: i64, blur: i64, scale: f64| {
        let values = [StateInput::Int(count), StateInput::Int(blur), StateInput::Double(scale)];
        stage.send_at(now, "fill", &values).shot()
    };
    let soft = fill(1., 8, 100, 0.125);
    assert_ne!(plain, soft);
    assert_eq!(fill(2., 8, 10_000, 0.01), soft);
    assert_eq!(fill(3., 9, 100, 0.125), plain);
    assert_eq!(stage.send_at(4., "ask", &[]).shot(), plain);
}

#[test]
fn a_gradient_turns_and_mirrors_with_its_view() {
    let page = |look: &str| shot(&format!("ZStack {{ MetalView(\"gradient\", \"#ff3b30\", \"#007aff\", 90){look} }}.frame(width: 150, height: 150).background(\"#FFFFFF\")"), 150., 150.);
    let turned = page(".frame(width: 100, height: 100).rotation(45)");
    assert_eq!(turned.rgb(20., 20.), [255; 3]);
    let [red, green, _] = turned.rgb(75., 15.);
    assert!(red > 180 && green < 120);
    let mirrored = page(".frame(width: 130, height: 90).cornerRadius(topLeading: 40).scaleX(-1)");
    let ([red, _, blue], [r, _, b]) = (mirrored.rgb(20., 75.), mirrored.rgb(130., 75.));
    assert!(blue > red.saturating_add(100) && r > b.saturating_add(100));
    assert_eq!(mirrored.rgb(135., 35.), [255; 3]);
}

#[test]
fn shader_fills_are_cut_by_a_rounded_parent() {
    let page = |fill: &str| shot(&format!("ZStack {{ ZStack {{ {fill} }}.frame(width: 150, height: 110).background(\"#d8dce3\").cornerRadius(40).clip() }}.frame(width: 200, height: 200).background(\"#FFFFFF\")"), 200., 200.);
    let reference = page("Rect().fill(\"#000000\").frame(width: 150, height: 90)");
    for fill in ["\"gradient\", \"#ff3b30\", \"#007aff\", 90", "\"aurora\", passes: [[\"blur\": 4, \"edge\": \"extend\"]]", "\"aurora\"", "\"meshGradient\""] {
        let shown = page(&format!("MetalView({fill}).frame(width: 150, height: 90).cornerRadius(10)"));
        let pixels = reference.picture.pixels().zip(shown.picture.pixels());
        assert!(pixels.into_iter().all(|(around, pixel)| around.0 != [255; 4] || pixel.0 == [255; 4]), "{fill}");
        assert_ne!(shown.rgb(40., 58.), [216, 220, 227], "{fill}");
    }
}

#[test]
fn a_custom_fill_tweens_its_arguments_and_stands_still_when_asked() {
    let code = "shader custom \"\"\"\nLOOM_FILL(custom) { return half4(half(clamp(u.args[0].x, 0.0, 1.0)), half(clamp(u.time, 0.0, 1.0)), 0.0h, 1.0h); }\n\"\"\"\nshader keep \"\"\"\nLOOM_COLOR_EFFECT(keep) { return color; }\n\"\"\"";
    for passes in ["[]", "[[\"shader\": \"keep\"]]"] {
        let view = |k: f64| open(&format!("{code}\nstate k = {k:?}\nstate moving = false\nstate frozen = false\non change(to, moves, stops) {{ k = to; moving = moves; frozen = stops }}\nMetalView(\"custom\", k, animated: moving, still: frozen, animatesArgs: true, passes: {passes}).frame(width: 40, height: 40){LINEAR}"));
        let mut stage = view(0.);
        let change = |stage: &mut Shown, now: f64, moves: bool, stops: bool| {
            stage.send_at(now, "change", &[StateInput::Double(1.), StateInput::Bool(moves), StateInput::Bool(stops)]);
            stage.moves(now)
        };
        assert!(!stage.moves(0.));
        assert!(change(&mut stage, 1., false, false), "{passes}");
        assert_eq!(stage.at(1.5).shot(), view(0.5).shot(), "{passes}");
        assert!(!stage.moves(2.1), "{passes}");
        assert!(change(&mut stage, 3., true, false), "{passes}");
        assert!(stage.moves(3.5), "{passes}");
        let moved = stage.shot();
        assert!(!change(&mut stage, 4., false, true), "{passes}");
        let frozen = stage.shot();
        assert_eq!(frozen, view(1.).shot(), "{passes}");
        assert_ne!(moved, frozen, "{passes}");
    }
}
