use super::*;

fn open(source: &str, side: f64, height: f64) -> Shown {
    Shown::open(source, side, height, 1.)
}

const LIGHT: &str = "Rect().gradient(type: \"shimmer\", colors: [\"#dddddd\", \"#ff0000\"], band: 40";
const WHOLE: &str = ".frame(width: 100, height: 40)";

#[test]
fn a_band_of_light_moves_in_every_view_that_shows_it() {
    for mark in [
        format!("{LIGHT}){WHOLE}"),
        format!("{LIGHT}, vertical: true){WHOLE}"),
        format!("{LIGHT}, static: true){WHOLE}"),
        format!("{LIGHT}, outside: \"#0000ff\").cornerRadius(12){WHOLE}"),
        format!("ZStack {{ {LIGHT}){WHOLE} }}.cornerRadius(12).clip()"),
        format!("ScrollView {{ VStack(spacing: 0) {{ Rect().frame(width: 100, height: 20); {LIGHT}).cornerRadius(8){WHOLE} }} }}{WHOLE}"),
    ] {
        let mut stage = open(&mark, 100., 40.);
        let before = stage.at(1.5).shot();
        assert_eq!(stage.wake(), Some(1. / 60.), "{mark}");
        let after = stage.at(1.8).shot();
        let wait = if mark.contains("static") { 1.2 } else { 1. / 60. };
        assert!((stage.wake().unwrap() - wait).abs() < 1e-9, "{mark}: {:?}", stage.wake());
        assert_ne!(after, before, "{mark}");
        assert_eq!(after, open(&mark, 100., 40.).at(1.8).shot(), "{mark}");
    }
}

fn arc(picture: &Shot) -> (f64, f64) {
    let red: Vec<_> = (0..720).map(|step| {
        let (sin, cos) = (f64::from(step) / 2. - 90.).to_radians().sin_cos();
        let [r, g, b] = picture.rgb(50. + cos * 46., 50. + sin * 46.);
        r > 150 && g < 110 && b < 110
    }).collect();
    let gap = red.iter().position(|red| !red).unwrap();
    let first = (gap..gap + 720).find(|step| red[step % 720]).unwrap();
    let cap = (2_f64 / 46.).asin() * 360. / std::f64::consts::PI;
    ((first as f64 / 2. + cap) % 360., red.iter().filter(|red| **red).count() as f64 / 2. - 2. * cap)
}

#[test]
fn an_endless_ring_turns_and_grows_with_the_clock() {
    let mut stage = open("ZStack(alignment: .topLeading) { InfiniteProgress(nil, lineWidth: 8).color(\"#ff0000\").frame(width: 100, height: 100) }.frame(width: 100, height: 100).background(\"#ffffff\")", 100., 100.);
    let (from, length) = arc(&stage.shots(&[0., 0.6, 0.9]));
    assert!((from - 69.).abs() <= 3. && (length - 194.9).abs() <= 6., "{from} {length}");
}

const FOUR: &str = "[\"#7FA381\", \"#FFF5C5\", \"#336F55\", \"#FBE37D\"]";

#[test]
fn a_wallpaper_on_a_larger_canvas_paints_only_its_own_pixels() {
    for colors in ["[\"#ff0000\"]", "[\"#ff0000\", \"#0000ff\"]", FOUR] {
        let render = |width: u32, height: u32, canvas: &str| {
            let page = format!("ZStack(alignment: .topLeading) {{ Rect().fill(\"#202830\").frame(width: 160, height: 110)\nRect().gradient(colors: {colors}, type: \"wallpaper\"{canvas}).frame(width: {width}, height: {height}) }}.frame(width: 160, height: 110)");
            open(&page, 160., 110.).shot()
        };
        assert_eq!(render(160, 110, ", canvas: [64, 48]"), render(64, 48, ""), "{colors}");
    }
}

#[test]
fn the_swirl_follows_the_phase_the_canvas_and_the_corners() {
    let shot = |look: &str| open(&format!("ZStack {{ Rect().{look} }}.fillWidth().fillHeight().background(\"#ffffff\")"), 100., 100.).shot();
    let swirl = |options: &str, modifiers: &str| shot(&format!("gradient(colors: {FOUR}, type: \"wallpaper\"{options}).frame(width: 80, height: 60){modifiers}"));
    let plain = swirl("", "");
    assert_ne!(plain, shot(&format!("gradient(colors: {FOUR}).frame(width: 80, height: 60)")));
    assert_eq!(plain, swirl(", phase: 8", ""));
    assert_eq!(plain, swirl(", canvas: [80, 60]", ""));
    let screen = swirl(", canvas: \"screen\"", "");
    assert_eq!(screen, swirl(", canvas: [100, 100]", ""));
    for other in [swirl(", phase: 1", ""), screen, swirl("", ".cornerRadius(20)"), swirl("", ".opacity(0.5)")] {
        assert_ne!(plain, other);
    }
}

#[test]
fn an_untrusted_wallpaper_turns_for_ten_seconds_at_most() {
    for (trust, duration) in [(Trust::App, 60.), (Trust::Untrusted, 10.)] {
        let source = format!("state phase = 0\non turn() {{ phase = 1 }}\nRect().gradient(colors: {FOUR}, type: \"wallpaper\", phase: phase, duration: 60).frame(width: 60, height: 60)");
        let mut stage = Shown::trusted(&source, [200., 160.], 1., 0., trust);
        assert!(!stage.moves(0.));
        stage.send_at(1., "turn", &[]);
        assert!(stage.moves(1.) && stage.moves(duration + 0.9), "{duration}");
        assert!(!stage.moves(duration + 1.), "{duration}");
    }
}

#[test]
fn reduced_motion_stops_the_swirl_and_does_not_replay_it() {
    let mut stage = open(&format!("state phase = 0\non turn(to) {{ phase = to }}\nRect().gradient(colors: {FOUR}, type: \"wallpaper\", phase: phase).frame(width: 60, height: 60)"), 200., 200.);
    assert!(!stage.moves(0.));
    for (reduces, phase, now, moves) in [(false, 1, 1., true), (true, 1, 1.1, false), (true, 2, 1.2, false), (false, 2, 1.3, false), (false, 3, 1.4, true)] {
        stage.surface.reduces_motion = reduces;
        stage.at(now).send("turn", &[StateInput::Int(phase)]);
        assert_eq!(stage.moves(now), moves, "{now}");
    }
}

#[test]
fn a_fall_draws_its_letters_and_leaves_nothing() {
    let fall = "[\"spans\": [[0.1, 0.5]], \"step\": 0.015, \"start\": 0.1, \"duration\": 0.5, \"travel\": 30, \"limit\": 13.8, \"line\": 15, \"scale\": 0.04, \"enter\": 0.4, \"head\": 0.8, \"path\": [1.9, 0.9], \"speed\": [5.7, 1.8], \"above\": 1, \"first\": 2, \"per\": 1.2, \"most\": 14, \"tick\": 0.045, \"firstTick\": 2, \"glyphs\": [\"A\", \"B\", \"C\", \"D\", \"E\", \"F\", \"G\", \"H\", \"I\", \"J\"], \"length\": 1, \"base\": 12]";
    let text = format!("Text(\"\").font(size: 20).frame(width: 40, height: 30).offset(y: 12).opacity(0).keyframes(fall: {fall}, duration: 1, curve: \"linear\", since: 1, sampled: true, copies: [\"weights\": [[0.8], [0.8], [0.8, 0.4], [0.8, 0.6, 0.3]], \"color\": \"secondary\"]).id(\"t\")");
    let shot = |content: &str, times: &[f64]| open(&format!("ZStack(alignment: .topLeading) {{ {content} }}.fillWidth().fillHeight().background(\"#ffffff\")"), 120., 60.).shots(times);
    let empty = shot("", &[0.]);
    assert_ne!(shot(&text, &[1.4]), empty);
    assert_eq!(shot(&text, &[1.7]), empty);
    assert_eq!(shot(&text, &[1.4, 2.5]), empty);
}

const OVER: [f64; 2] = [80., 25.];

fn button(text: &str, modifiers: &str, pointer: &[[f64; 2]]) -> Shot {
    let mut stage = Shown::open(&format!("VStack {{ Button {{ {text} }}.fillWidth().fillHeight().background(.card){modifiers}.onTap {{}} }}.padding(8).fillWidth().fillHeight()"), 160., 50., 2.);
    stage.shot();
    for (at, &[x, y]) in (1..).zip(pointer) {
        stage.at(f64::from(at)).hover(x, y);
    }
    stage.at(9.).shot()
}

#[test]
fn a_text_takes_the_hover_tint_of_its_button() {
    let (plain, red) = (button("Text(\"Title\")", "", &[]), button("Text(\"Title\").color(\"#FF0000\")", "", &[]));
    assert_ne!(plain, red);
    let text = "Text(\"Title\").hoverTint(\"#FF0000\")";
    assert_eq!(button(text, "", &[]), plain);
    assert_eq!(button(text, "", &[OVER]), button("Text(\"Title\").color(\"#FF0000\")", "", &[OVER]));
    assert_eq!(button(text, "", &[OVER, [2., 2.]]), plain);
    assert_eq!(button(text, ".disabled()", &[OVER]), button(text, ".disabled()", &[]));
}

#[test]
fn a_span_with_a_color_a_link_and_a_counter_keep_theirs_under_the_pointer() {
    for own in ["\"color\": \"#00AA00\"", "\"link\": \"https://example.com\""] {
        let spans = format!("Text(spans: [[\"text\": \"One \"], [\"text\": \"two\", {own}]])");
        let over = |text: &str| button(text, "", &[OVER]);
        let hovered = over(&format!("{spans}.hoverTint(\"#FF0000\")"));
        assert_eq!(hovered, over(&format!("{spans}.color(\"#FF0000\")")), "{own}");
        assert_ne!(hovered, over(&spans), "{own}");
        assert_ne!(hovered, over("Text(\"One two\").color(\"#FF0000\")"), "{own}");
    }
    let counter = "Text(\"12\").counter()";
    assert_eq!(button(&format!("{counter}.hoverTint(\"#FF0000\")"), "", &[OVER]), button(counter, "", &[OVER]));
}
