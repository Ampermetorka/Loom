use crate::{desktop_input::Screen, picture::Picture, pointer::surface};

const EMPTY: &str = "Rect().fill(.clear).frame(width: 40, height: 40)";

fn shot(body: &str) -> Picture {
    let mut screen = Screen::open(&format!("ZStack {{ {body} }}.fillWidth().fillHeight()"), surface(60., 60.));
    screen.frame_at(1.);
    screen.picture()
}

fn on_stripes(progress: &str) -> Picture {
    let stripe = |color: &str| format!("Rect().fill({color}).frame(width: 30, height: 60)");
    shot(&format!(
        "ZStack {{ HStack(spacing: 0) {{ {}; {} }}; {progress} }}.frame(width: 60, height: 60)",
        stripe(".red"),
        stripe(".blue")
    ))
}

fn on_white(progress: &str) -> Picture {
    shot(&format!("ZStack {{ Rect().fill(.white).frame(width: 60, height: 60); {progress} }}.frame(width: 60, height: 60)"))
}

#[test]
fn the_background_is_a_disc_without_a_ring() {
    let disc = shot("Circle().fill(.red).frame(width: 40, height: 40)");
    assert_eq!(shot("RadialProgress(\"none\", progress: 0.4).background(.red)"), disc);
    assert_ne!(shot(EMPTY), disc);
}

#[test]
fn every_state_draws_its_own_glyph() {
    let states = ["none", "remote", "fetching", "impossible", "play", "success"];
    let shots = states.map(|state| shot(&format!("RadialProgress(\"{state}\", progress: 0.4, twist: false).background(.red).color(.black)")));
    for (at, one) in shots.iter().enumerate() {
        for (other, state) in shots[at + 1..].iter().zip(&states[at + 1..]) {
            assert_ne!(one, other, "{} {state}", states[at]);
        }
    }
}

#[test]
fn only_a_loading_state_shows_the_progress() {
    let drawn = |state: &str, progress: f64| shot(&format!("RadialProgress(\"{state}\", progress: {progress}, twist: false).color(.black)"));
    assert_eq!(drawn("remote", 0.2), drawn("remote", 0.7));
    assert_ne!(drawn("impossible", 0.2), drawn("impossible", 0.7));
}

#[test]
fn a_cutout_shows_what_lies_behind_the_disc_whatever_its_color_is() {
    for state in ["play", "remote", "success"] {
        let drawn = |arguments: &str, color: &str, background: &str| {
            on_stripes(&format!(
                "RadialProgress(\"{state}\", progress: 0.4, twist: false{arguments}).background({background}).color({color})"
            ))
        };
        let cut = drawn(", cutout: true", ".white", ".white");
        assert_eq!(cut, drawn(", cutout: true", ".black", ".white"), "the color of the glyph has no say, {state}");
        assert_ne!(cut, drawn("", ".white", ".white"), "a glyph in the color of the disc is seen, {state}");
        assert_ne!(cut, drawn("", ".red", ".white"), "both stripes are seen, {state}");
        assert_eq!(drawn(", cutout: true", ".white", ".clear"), on_stripes(EMPTY), "nothing is cut out of nothing, {state}");
    }
}

#[test]
fn nothing_of_a_cutout_is_painted_in_the_color_of_the_glyph() {
    let empty = on_white(EMPTY);
    for state in ["play", "fetching", "impossible", "remote", "success"] {
        let drawn = |cutout: &str| {
            on_white(&format!("RadialProgress(\"{state}\", progress: 0.4, twist: false{cutout}).background(.white).color(.red)"))
        };
        assert_ne!(drawn(""), empty, "{state}");
        assert_eq!(drawn(", cutout: true"), empty, "{state}");
    }
}

#[test]
fn a_badge_is_cleared_from_the_disc_and_the_ring() {
    let drawn = |arguments: &str| on_stripes(&format!("RadialProgress(\"none\", progress: 0.4{arguments}).background(.white).color(.white)"));
    let badge = drawn(", badge: [24, 19, 22, 22]");
    assert_ne!(badge, drawn(""));
    assert_eq!(badge, drawn(", cutout: true, badge: [24, 19, 22, 22]"));
    for state in ["none", "fetching"] {
        for cutout in [false, true] {
            let progress = format!("RadialProgress(\"{state}\", progress: 0.4, cutout: {cutout}, badge: [-20, -20, 80, 80]).background(.white).color(.black)");
            assert_eq!(on_stripes(&progress), on_stripes(EMPTY), "{state} {cutout}");
        }
    }
}

#[test]
fn a_cutout_fades_as_a_whole() {
    let faded = |color: &str, opacity: &str| {
        on_stripes(&format!("RadialProgress(\"play\", cutout: true, badge: [24, 19, 22, 22]).background(.white).color({color}){opacity}"))
    };
    let half = faded(".white", ".opacity(0.5)");
    assert_eq!(half, faded(".black", ".opacity(0.5)"));
    assert_ne!(half, faded(".white", ""));
}

#[test]
fn a_reverse_ring_starts_full_and_finishes_empty() {
    let render = |progress: f64, clockwise: bool| shot(&format!("RadialProgress(\"impossible\", progress: {progress}, twist: false, animated: false, force: true, clockwise: {clockwise}).color(.red)"));
    let empty = render(0., true);
    let full = render(1., true);
    assert_ne!(empty, full);
    assert_eq!(render(1., false), empty);
    assert_eq!(render(0., false), full);
}
