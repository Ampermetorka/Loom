use super::*;

const RED: [u8; 3] = [255, 0, 0];
const BLACK: [u8; 3] = [0; 3];

fn open(body: &str) -> Shown {
    Shown::open(&format!("ZStack {{ {body} }}.fillWidth().fillHeight().background(\"#ffffff\").color(\"#000000\")"), 160., 120., 2.)
}

fn shot(body: &str) -> Shot {
    open(body).shot()
}

fn color(body: &str, x: f64, y: f64) -> [u8; 3] {
    shot(body).rgb(x, y)
}

fn sides(shot: &Shot) -> [usize; 2] {
    let heights: Vec<_> = (0..160)
        .map(|x| (0..120).filter(|&y| matches!(shot.rgb(f64::from(x), f64::from(y)), [r, g, b] if r > g.saturating_add(40) && r > b.saturating_add(40))).count())
        .filter(|&height| height > 0)
        .collect();
    [heights[2], heights[heights.len() - 3]]
}

#[test]
fn text_turns_and_mirrors() {
    for view in [
        "Text(\"Turned\").font(24)",
        "Text(\"Hi 👋\").font(24)",
        "HStack { Text(\"A\") Rect().fill(\"red\").frame(width: 30, height: 20) }",
        "Text(\"Turned\").mask(\"gradient\")",
    ] {
        let turns = ["", ".rotation(180)", ".rotation(90)", ".rotation(20)", ".scale(x: -1, y: 1)", ".scale(x: 1, y: -1)", ".transform(matrix: [1, 0.3, -0.4, 1, 0, 0])", ".transform(matrix: [1.5, 0, 0, 0.8, 0, 0])"];
        let shots = turns.map(|turn| shot(&format!("{view}{turn}")));
        assert_eq!(distinct(&shots), turns.len(), "{view}");
        assert_eq!(shots[0], shot(&format!("{view}.rotation(0)")), "{view}");
    }
}

#[test]
fn an_uneven_scale_stretches_the_whole_view() {
    for view in [
        r#"Rect().fill("red").cornerRadius(16).frame(width: 50, height: 32)"#,
        r#"Circle().fill("red").frame(width: 40, height: 40)"#,
        r#"Rect().fill("red").border("blue", 6).cornerRadius(12).frame(width: 50, height: 32)"#,
        r#"Rect().border("blue", width: 3, dash: [6, 4]).cornerRadius(12).frame(width: 50, height: 32)"#,
        r#"Rect().gradient(type: "conic", colors: ["red", "blue"]).cornerRadius(12).frame(width: 50, height: 32)"#,
        r#"Text("Wide").font(20)"#,
        r#"Text("Hi 👋").font(20)"#,
        r#"Text("Wide").font(20).padding(6).background("yellow").cornerRadius(14)"#,
        r#"ZStack { Rect().fill("red") Circle().fill("blue") }.frame(width: 50, height: 32).cornerRadius(16).clip()"#,
        r#"ZStack { Text("Wide").font(30) }.frame(width: 50, height: 32).background("yellow").cornerRadius(16).clip()"#,
        r#"Rect().fill("red").frame(width: 50, height: 32).mask(path: "M0 32 L25 0 L50 32", stroke: 6)"#,
    ] {
        for (across, down) in [(2., 1.), (0.5, 1.5)] {
            let stretched = shot(&format!("{view}.transform(matrix: [{across}, 0, 0, {down}, 0, 0])"));
            assert_ne!(stretched, shot(view), "{view}");
            for other in [
                format!("{view}.scale(x: {across}, y: {down})"),
                format!("ZStack {{ {view} }}.scale(x: {across}, y: {down})"),
                format!("{view}.keyframes(scaleX: [{across}, {across}], scaleY: [{down}, {down}], duration: 9)"),
            ] {
                assert_eq!(shot(&other), stretched, "{other}");
            }
        }
        let half = shot(&format!("{view}.transform(matrix: [1, 0, 0, 0.5, 0, 0])"));
        assert_eq!(shot(&format!("{view}.rotation3D(60, axis: \"x\", perspective: 0)")), half, "{view}");
    }
}

#[test]
fn corners_and_letters_are_stretched_with_their_view() {
    for view in [
        r#"Circle().fill("red").frame(width: 40, height: 40)"#,
        r#"Rect().fill("red").border("blue", 6).cornerRadius(12).frame(width: 50, height: 32)"#,
        r#"Text("Wide").font(20).frame(width: 60, height: 40)"#,
    ] {
        let stretched = shot(&format!("{view}.scale(x: 2, y: 1)"));
        let turned = shot(&format!("ZStack {{ {view}.scale(x: -2, y: -1) }}.frame(width: 120, height: 60).rotation(180)"));
        assert!(stretched.picture.iter().any(|&part| part < 100), "{view}");
        assert!(stretched.differs(&turned) <= 32, "{view}: {}", stretched.differs(&turned));
    }
}

#[test]
fn a_stretched_view_keeps_the_backdrop_in_it() {
    let panel = |modifier: &str| {
        shot(&format!(
            r#"ZStack {{ Rect().fill("red").frame(width: 140, height: 80) Rect().fill("blue").frame(width: 40, height: 80) ZStack {{ Rect().backdrop("popover").cornerRadius(10).frame(width: 50, height: 40) }}{modifier} }}"#
        ))
    };
    let live = panel(".scale(x: 2, y: 1)");
    assert_eq!(panel(".transform(matrix: [2, 0, 0, 1, 0, 0])"), live);
    assert!(live.differs(&panel(".scale(x: -2, y: 1)")) > 100);
}

#[test]
fn a_deep_view_is_drawn_where_it_reaches_the_window() {
    assert_eq!(color(r##"Rect().fill("#ff0000").frame(width: 200, height: 100).offset(x: 230).rotation3D(60, axis: "y", perspective: 120)"##, 156., 60.), RED);
}

#[test]
fn a_blend_stays_in_a_view_with_depth() {
    let page = |red: &str| format!(r##"ZStack {{ Rect().fill("#0000ff").frame(width: 120, height: 100) {red} }}"##);
    let blend = r##"Rect().fill("#ff0000").frame(width: 80, height: 60).blend("multiply")"##;
    for red in [
        format!("{blend}.rotation3D(30, axis: \"y\")"),
        format!("ZStack {{ {blend} }}.rotation3D(30, axis: \"y\")"),
        format!("ZStack {{ ZStack {{ {blend} }}.rotation3D(20, axis: \"y\") }}.rotation3D(10, axis: \"y\")"),
        format!("ZStack {{ {blend} }}.transform(matrix: [0.8, 0, 0, 0.002, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])"),
    ] {
        assert_eq!(color(&page(&red), 80., 60.), BLACK, "{red}");
    }
}

#[test]
fn a_blur_in_a_view_with_depth_still_softens_the_window() {
    let stripes: String = (0..16).map(|at| format!("Rect().fill(\"{}\").frame(width: 10, height: 120) ", if at % 2 == 0 { "#000000" } else { "#ffffff" })).collect();
    let page = |blur: &str| shot(&format!("ZStack {{ HStack(spacing: 0) {{ {stripes} }} {blur} }}"));
    let soft = page("ZStack { Rect().frame(width: 80, height: 60).backdrop(blur: 20) }.rotation3D(30, axis: \"y\")");
    assert!(soft.rgb(75., 60.)[0].abs_diff(soft.rgb(85., 60.)[0]) < 40);
    let edge = "Rect().frame(width: 80, height: 60).backdrop(material: \"variableBlur\", blur: 6, fade: \"top\", edgeSize: 40)";
    assert_ne!(page(&format!("{edge}.rotation3D(30, axis: \"y\")")), page(""));
}

#[test]
fn the_map_of_a_displaced_backdrop_is_never_seen() {
    let map = r##"Rect().fill("#00ff00").frame(width: 80, height: 60)"##;
    for part in [map.to_owned(), format!("for n in [1, 2] key n {{ {map} }}"), format!("for n in [1, 2] key n {{ if n > 1 {{ {map} }} }}")] {
        let page = format!(r##"ZStack {{ Rect().fill("#ff0000").frame(width: 160, height: 120) ZStack {{ {part} }}.backdrop(material: "displacement", displacement: 20) }}"##);
        assert_eq!(color(&page, 80., 60.), RED, "{part}");
    }
}

#[test]
fn a_constant_depth_is_a_flat_turn() {
    let turned = |matrix: &str| shot(&format!("Text(\"Turned\").font(24).transform(matrix: [{matrix}])"));
    assert_eq!(turned("1, 0.5, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1"), turned("2, 1, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 2"));
}

const TILT: &str = r##"pointerTransform(yaw: 45, perspective: 120, raw: true, colors: ["#ff0000", "#ff0000"])"##;

fn tilted(body: &str) -> Shot {
    let mut shown = open(body);
    shown.hover(115., 60.);
    for step in 1..=12 {
        shown.at(f64::from(step) / 60.);
    }
    shown.shot()
}

#[test]
fn the_color_of_a_tilt_is_part_of_the_trapezoid() {
    let [left, right] = sides(&tilted(&format!("Rect().frame(width: 80, height: 60).{TILT}")));
    assert!(left.abs_diff(right) > 2, "{left} {right}");
}

#[test]
fn the_color_of_a_tilt_mixes_at_rest_and_when_it_tilts() {
    let page = format!(r##"ZStack {{ Rect().fill("#0000ff").frame(width: 120, height: 100) Rect().frame(width: 80, height: 60).{TILT}.blend("multiply") }}"##);
    for shown in [shot(&page), tilted(&page)] {
        assert_eq!(shown.rgb(80., 60.), BLACK);
    }
}

#[test]
fn a_backdrop_that_cannot_be_drawn_leaves_its_parent_a_trapezoid() {
    let page = r##"ZStack { Rect().fill("#ff0000").frame(width: 80, height: 60) Rect().frame(width: 20, height: 20).backdrop(blur: 10).rotation(30) }.rotation3D(45, axis: "y", perspective: 120)"##;
    let [left, right] = sides(&shot(page));
    assert!(left.abs_diff(right) > 2, "{left} {right}");
}

#[test]
fn a_wide_view_keeps_its_depth() {
    let flat = r##"Rect().fill("#ff0000").frame(width: 3400, height: 60)"##;
    assert_ne!(shot(&format!("{flat}.rotation3D(1, axis: \"y\", perspective: 1000)")), shot(flat));
}

#[test]
fn a_text_is_blurred_recolored_and_casts_its_own_shadow() {
    let shots = [".blur(3)", ".colorEffect(\"tint\", \"#0000FF\")", ".shadow(color: \"black\", radius: 3, opacity: 0.8, path: false)", ""]
        .map(|look| shot(&format!("Text(\"Hi 👋\").font(24).color(\"white\"){look}")));
    assert_eq!(distinct(&shots), 4);
}

#[test]
fn a_rounded_clip_turns_with_its_children() {
    let square = |corner: &str| shot(&format!("ZStack {{ Rect().fill(\"red\").frame(width: 80, height: 80) }}{corner}.clip().rotation(45)"));
    assert_ne!(square(".cornerRadius(20)"), square(""));
    let framed = |corner: &str| shot(&format!("ZStack {{ Text(\"MMMMMM\").font(60).background(\"red\").rotation(180) }}.frame(width: 80, height: 60){corner}.clip()"));
    assert_ne!(framed(".cornerRadius(24)"), framed(""));
}

#[test]
fn a_view_that_cannot_be_turned_as_a_whole_turns_its_children() {
    let (label, mixed) = ("Text(\"Turned\").font(24)", "Rect().fill(\"red\").frame(width: 20, height: 20).blend(\"multiply\").opacity(0.01)");
    assert_ne!(shot(&format!("VStack {{ {label} {mixed} }}.rotation(180)")), shot(&format!("VStack {{ {mixed} {label} }}")));
}

#[test]
fn a_folded_view_with_a_blend_comes_to_rest() {
    let blend = r##"Rect().fill("#00ff00").frame(width: 10, height: 20).blend("plusL")"##;
    let rows = format!("ScrollView {{ for n in [1, 2, 3, 4, 5, 6] key n {{ VStack {{ {blend} Rect().frame(width: 30, height: 4) }}.frame(width: 80, height: 30) }} }}");
    let parts = (0..=8).map(|at| format!("{blend}.offset(x: {})", at * 50)).chain([
        rows,
        format!("ZStack {{ {blend} }}.rotation3D(30, axis: \"x\")"),
        format!("ZStack {{ {blend} }}.blur(2)"),
        format!(r##"ZStack {{ {blend} Rect().fill("#ff0000").offset(x: 300) }}"##),
    ]);
    for part in parts {
        for turn in [".rotation3D(40, axis: \"y\")", ".rotation3D(40, axis: \"y\").rotation(20)"] {
            let mut screen = open(&format!(r##"ZStack {{ Rect().fill("#0000ff") {part} }}.frame(width: 80, height: 60){turn}"##));
            for _ in 0..4 {
                screen.at(0.);
                screen.shot();
            }
            assert_eq!(screen.page.motion_schedule(), (false, f64::INFINITY), "{part}{turn}");
            assert!(!screen.page.snapshot().unwrap().moves_on, "{part}{turn}");
        }
    }
}

#[test]
fn a_stretched_child_with_a_blend_is_stretched_on_its_own() {
    let (circle, clear) = (r#"Circle().fill("red").frame(width: 40, height: 40)"#, r#"Rect().fill("white").frame(width: 10, height: 10).blend("multiply")"#);
    let scale = ".scale(x: 2, y: 1)";
    assert_eq!(shot(&format!("ZStack {{ {circle} {clear} }}{scale}")), shot(&format!("ZStack {{ {circle}.transform(matrix: [2, 0, 0, 1, 0, 0]) {clear}{scale} }}")));
}

#[test]
fn the_color_of_a_tilt_does_not_show_through_faded_text() {
    let page = "ZStack { Rect().fill(\"#ffffff\") Text(\"\u{2588}\u{2588}\u{2588}\").font(40).color(\"#000000\").pointerTransform(yaw: 6.5, perspective: 800, colors: [\"#ff0000\", \"#ff0000\"]).opacity(0.5) }";
    let [r, g, _] = color(page, 80., 60.);
    assert!(r.abs_diff(g) < 4 && r.abs_diff(128) < 4, "{r} {g}");
}

#[test]
fn a_glass_panel_in_a_view_with_depth_shows_the_window() {
    let panel = |window: &str| {
        let mut shown = Shown::open(&format!("ZStack {{ Rect().fill(\"{window}\").frame(width: 160, height: 120) ZStack {{ ZStack {{ }}.frame(width: 80, height: 60).glass() }}.transform(matrix: [1, 0, 0, 0.004, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]) }}.fillWidth().fillHeight()"), 160., 120., 2.);
        glass::set_window_effects(true);
        shown.lit().shot().rgb(80., 60.).map(i32::from)
    };
    let (red, blue) = (panel("#ff0000"), panel("#0000ff"));
    assert!(red[0] - blue[0] > 60 && blue[2] - red[2] > 60, "{red:?} {blue:?}");
}

#[test]
fn a_turned_view_is_drawn_the_same_again_after_its_blend_was_hidden() {
    let open = |blend: &str, shown: f64| Shown::open(&format!("shader plain \"\"\"\nLOOM_FILL(plain) {{ return half4(0, 0, 1, 1); }}\n\"\"\"\nstate shown = {shown:?}\non show(value) {{ shown = value }}\nZStack {{ ZStack {{ MetalView(\"plain\").fillWidth().fillHeight() ZStack {{ Rect().fill(\"#00ff00\"){blend} }}.frame(width: 24, height: 20).opacity(shown) }}.frame(width: 80, height: 60).rotation3D(40, axis: \"y\") }}.fillWidth().fillHeight().background(\"#ffffff\")"), 100., 100., 1.);
    let mut folded = open(".blend(\"plusL\")", 1.);
    let flat = folded.shot();
    for frame in 1..=70 {
        assert_eq!(folded.at(f64::from(frame) / 60.).shot(), flat, "{frame}");
    }
    let deep = open("", 0.).shot();
    assert_eq!(folded.send("show", &[StateInput::Double(0.)]).shot(), deep);
    assert_eq!(folded.send("show", &[StateInput::Double(1.)]).shot(), flat);
    assert_ne!(flat, deep);
}
