use super::*;

const HALF: &str = "duration: 1, curve: \"linear\").scrub(by: 0.5)";
const MOVING: [&str; 3] = ["shimmer", "pending", "thinking"];

fn open(source: &str) -> Shown {
    Shown::open(&format!("ZStack {{ {source} }}.frame(width: 200, height: 100).background(\"#ffffff\").color(\"#000000\")"), 200., 100., 1.)
}

fn shot(source: &str) -> Shot {
    open(source).shot()
}

fn at(source: &str, time: f64) -> Shot {
    open(source).at(time).shot()
}

#[test]
fn only_a_moving_mask_on_the_screen_asks_for_frames() {
    let moves = |modifiers: &str| open(&format!("Text(\"Thinking\"){modifiers}")).moves(0.4);
    for mask in MOVING {
        assert!(moves(&format!(".mask(\"{mask}\")")), "{mask}");
    }
    assert!(moves(".mask(\"shimmer\").rotation(20)"));
    for still in ["", ".mask(\"circle\")", ".mask(\"shimmer\").offset(x: 400)"] {
        assert!(!moves(still), "{still}");
    }
}

#[test]
fn a_mask_fades_the_view_and_its_children() {
    let text = |mask: &str, time: f64| at(&format!("Text(\"Thinking\").font(24){mask}"), time);
    let plain = text("", 0.8);
    for mask in MOVING.map(|mask| format!(".mask(\"{mask}\")")) {
        assert_ne!(plain, text(&mask, 0.8), "{mask}");
        assert_ne!(text(&mask, 0.3), text(&mask, 0.6), "{mask}");
    }
    assert_eq!(plain, text(".mask([\"value\": \"pending\", \"alpha\": 1])", 0.8));
    let row = |modifier: &str, time: f64| at(&format!("HStack {{ Rect().fill(\"red\").frame(width: 40, height: 40) Text(\"abc\") }}{modifier}"), time);
    assert_ne!(row("", 0.8), row(".mask(\"shimmer\")", 0.8));
    assert_eq!(row(".mask(\"shimmer\")", 0.), row(".opacity(0.35)", 0.));
}

#[test]
fn keyframes_move_a_path_mask() {
    let drawn = |shape: &str, mask: &str, tracks: &str| {
        let frames = if tracks.is_empty() { String::new() } else { format!(".keyframes({tracks}, {HALF}") };
        shot(&format!("{shape}.fill(\"red\").frame(width: 80, height: 80){mask}{frames}"))
    };
    let line = |data: &str, width: u32| format!(".mask(path: \"{data}\", stroke: {width})");
    let whole = line("M10 40 H70", 12);
    for (tracks, expected) in [
        ("strokeEnd: [0, 1]", line("M10 40 H40", 12)),
        ("strokeStart: [0, 1]", line("M40 40 H70", 12)),
        ("lineWidth: [2, 38]", line("M10 40 H70", 20)),
        ("lineWidth: [0, 0]", ".hidden(true)".to_owned()),
    ] {
        assert_eq!(drawn("Rect()", &whole, tracks), drawn("Rect()", &expected, ""), "{tracks}");
    }
    let outline = ".mask(path: \"M10 40 H70\", outline: [12])";
    assert_eq!(drawn("Rect()", outline, "strokeEnd: [0, 1], lineWidth: [2, 38]"), drawn("Rect()", outline, ""));
    let narrow = "M0 0 H20 V80 H0 Z";
    for shape in ["Rect()", "Path(\"M0 0 H80 V80 H0 Z\")"] {
        let wipe = format!("path: [\"{narrow}\", \"M0 0 H100 V80 H0 Z\"]");
        assert_eq!(drawn(shape, &format!(".mask(path: \"{narrow}\")"), &wipe), drawn(shape, ".mask(path: \"M0 0 H60 V80 H0 Z\")", ""), "{shape}");
    }
}

#[test]
fn stroke_tracks_move_a_path_mask_and_the_strokes_behind_it() {
    let drawn = |content: &[String]| shot(&format!("ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 80, height: 80)", content.join("\n")));
    let rect = |color: &str, x: u32, y: u32, width: u32, height: u32| format!("Rect().fill(\"{color}\").frame(width: {width}, height: {height}).offset(x: {x}, y: {y})");
    let moving = |view: &str, mask: &str, tracks: &str| format!("{view}.frame(width: 80, height: 80).mask(path: \"{mask}\", stroke: 80).keyframes({tracks}, {HALF}");
    assert_eq!(
        drawn(&[moving("Rect().fill(\"#00ff00\").border(\"#ff0000\", 10, dash: [20, 10])", "M0 40 H80", "strokeEnd: [0, 1]")]),
        drawn(&[rect("#00ff00", 0, 0, 40, 80), rect("#ff0000", 5, 0, 20, 10), rect("#ff0000", 35, 0, 5, 10)])
    );
    let drawing = "Svg(\"\"\"<svg viewBox='0 0 80 80'><path d='M0 40 H80' stroke='#ff0000' stroke-width='30' fill='none'/></svg>\"\"\")";
    assert_eq!(drawn(&[moving(drawing, "M40 0 V80", "strokeEnd: [0, 1], lineWidth: [20, 60]")]), drawn(&[rect("#ff0000", 20, 20, 20, 20)]));
}

#[test]
fn a_reveal_clips_the_text_and_its_background() {
    let drawn = |frames: &str| shot(&format!("Text(\"Hello world\").font(24).padding(10).background(\"#ffff00\"){frames}"));
    let reveal = |progress: f64| drawn(&format!(".keyframes(reveal: [0, 11], duration: 1).scrub(by: {progress})"));
    let (whole, empty, half) = (drawn(""), drawn(".hidden(true)"), reveal(0.5));
    assert_eq!(reveal(0.), empty);
    assert_eq!(reveal(1.), whole);
    assert_eq!(distinct(&[whole, empty, half, reveal(0.7)]), 4);
    let text = "Text(\"Hello world\").font(24)";
    let ending = format!("{text}.keyframes(reveal: [0, 5], duration: 1)");
    let end = open(&ending).shots(&[0., 2., 3.]);
    assert_eq!(end, shot(&format!("{ending}.scrub(by: 1)")));
    assert_ne!(end, shot(text));
}

const GROWS: &str = "maskWidth: [10.3, 52.6], maskHeight: [10.3, 31.4], maskRadius: [5, 12]";
const CARD: &str = ".frame(width: 60, height: 40).background(\"#cc6633\")";
const PAPER: [u8; 3] = [255; 3];

fn near(shot: &Shot, x: f64, y: f64, expected: [u8; 3]) {
    let shown = shot.rgb(x, y);
    assert!(shown.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3), "{x} {y}: {shown:?}, not {expected:?}");
}

fn played(body: &str) -> Shown {
    Shown::open(&format!("state played = false\non play() {{ played = true }}\nZStack {{ {body} }}.frame(width: 200, height: 100).background(\"#ffffff\")"), 200., 100., 1.)
}

#[test]
fn a_moving_mask_starts_again_in_the_middle_of_its_way_and_after_it() {
    let view = format!("Rect().fill(\"#cc6633\").frame(width: 60, height: 40).keyframes({GROWS}, duration: 0.5, restart: played)");
    let fresh = |time: f64| played(&view).shots(&[0., time]);
    assert_eq!(distinct(&[fresh(0.), fresh(0.125), fresh(0.25), fresh(0.5)]), 4);
    for start in [0.25, 0.75] {
        let mut page = played(&view);
        page.shots(&[0., start]);
        page.send_at(start, "play", &[]).shot();
        assert_eq!(page.at(start + 0.125).shot(), fresh(0.125), "{start}");
        assert_eq!(page.at(start + 0.5).shot(), fresh(0.5), "{start}");
    }
}

#[test]
fn a_moving_mask_cuts_inside_a_half_transparent_group() {
    let shot = played(&format!("ZStack {{ Rect().fill(\"#cc6633\").frame(width: 60, height: 40).keyframes({GROWS}, duration: 0.5) }}.opacity(0.5)")).shots(&[0., 0.7]);
    near(&shot, 100., 50., [230, 179, 153]);
    near(&shot, 100., 68., PAPER);
}

#[test]
fn a_moving_mask_cuts_what_leaves_inside_it() {
    let child = "if !played { Rect().fill(\"#0000ff\").frame(width: 50, height: 38).transition(\"|fade/0.4/linear\") }";
    let row = "Rect().fill(i == 1 ? \"#0000ff\" : \"#cc6633\").frame(width: 60, height: 14).transition(\"|fade/0.4/linear\")";
    let list = format!("ScrollView {{ List(spacing: 0) {{ for i in (played ? [0] : [0, 1]) key i {{ {row} }} }} }}{CARD}");
    let half = [102, 51, 153];
    for (body, invert, inside, outside) in [
        (format!("ZStack {{ {child} }}{CARD}"), "", half, PAPER),
        (format!("ZStack {{ {child} }}{CARD}"), ", maskInvert: true", PAPER, half),
        (format!("ZStack {{ {child} }}{CARD}.cornerRadius(6).clip()"), "", half, PAPER),
        (list, "", half, PAPER),
    ] {
        let mut page = played(&format!("{body}.keyframes({GROWS}{invert}, duration: 0.5)"));
        page.shots(&[0., 1.]);
        page.send_at(1., "play", &[]).shot();
        let shot = page.at(1.2).shot();
        near(&shot, 100., 50., inside);
        near(&shot, 100., if body.contains("List") { 69. } else { 68. }, outside);
    }
}
