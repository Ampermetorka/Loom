#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, square};
use loom_glass::{
    lens::LensState,
    segments::{SegmentSize, SegmentedLayout},
};
use loom_render::{
    Frame,
    bindings::Prepared,
    list::Surface as Paper,
    runtime::{Display, PageSurface},
    scene_drawing::SceneDrawing,
    scene_lens::Coverage,
    software::paint,
};
use loom_runtime::{controls::batch::Input as Touch, identity::InstanceId, layout::tree::Kind, model::Value, session::Input};

const SOURCE: &str = r##"
state tab = 0
state off = false
ZStack {
    Rect().gradient(colors: ["#10244A", "#AF2876", "#F6BC62"], angle: 55).frame(width: 300, height: 60)
    Segments(titles: ["One", "Two", "Three"], binding: $tab, glassSize: "xl").disabled(off).frame(width: 300, height: 40)
}.frame(width: 300, height: 60)
"##;
const LEFT: f64 = 75.;
const MIDDLES: [f64; 3] = [LEFT + 24., LEFT + 69.5, LEFT + 121.];

type Moment = (f64, [f64; 6], usize, bool, bool);

const HELD: [Moment; 13] = [
    (0.0, [4., 4., 40., 28., 0., 1.], 0, true, true),
    (0.05, [1.995754, 2.396603, 44.008493, 31.206794, 0.200425, 1.011885], 0, true, true),
    (0.1, [-2.164687, -0.93175, 52.329374, 37.8635, 0.616469, 1.0161], 0, true, true),
    (0.2, [-5.372711, -3.498169, 58.745422, 42.996338, 0.937271, 1.015217], 0, true, true),
    (0.35, [-6., -4., 60., 44., 0.996446, 1.014868], 0, true, true),
    (0.6, [-6., -4., 60., 44., 0.999971, 1.014901], 0, true, true),
    (0.75, [-3.996175, -2.39694, 55.992349, 40.79388, 0.799616, 1.008224], 0, true, true),
    (0.8, [0.166135, 0.932908, 47.667729, 34.134183, 0.383386, 1.000622], 0, true, true),
    (0.9, [3.374806, 3.499845, 41.250387, 29.00031, 0.062519, 1.], 0, true, true),
    (1.05, [4., 4., 40., 28., 0.003517, 1.000087], 0, true, true),
    (1.3, [4., 4., 40., 28., 0., 1.], 0, false, true),
    (1.6, [4., 4., 40., 28., 0., 1.], 0, false, false),
    (2.5, [4., 4., 40., 28., 0., 1.], 0, false, false),
];
const PICKED: [Moment; 13] = [
    (0.0, [4., 4., 40., 28., 0., 1.], 0, true, true),
    (0.05, [13.521055, 3.071117, 43.831644, 29.857767, 0.11611, 1.011885], 0, true, true),
    (0.1, [39.93251, 0.494389, 54.460644, 35.011221, 0.438201, 1.0161], 0, true, true),
    (0.2, [72.520067, -2.684885, 67.575149, 41.369769, 0.835611, 1.015217], 0, true, true),
    (0.35, [84.314142, -3.835526, 72.321545, 43.671052, 0.979441, 1.014868], 0, true, true),
    (0.6, [86., -4., 73., 44., 0.999435, 1.014901], 0, true, true),
    (0.75, [87.258359, -2.881459, 70.06383, 41.762918, 0.860119, 1.008224], 2, true, true),
    (0.8, [91.147882, 0.575895, 60.988276, 34.848211, 0.427987, 1.000622], 2, true, true),
    (0.9, [94.361859, 3.432764, 53.488995, 29.134472, 0.0709, 1.], 2, true, true),
    (1.05, [95., 4., 52., 28., 0.004, 1.000087], 2, true, true),
    (1.3, [95., 4., 52., 28., 0., 1.], 2, false, true),
    (1.6, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (2.5, [95., 4., 52., 28., 0., 1.], 2, false, false),
];
const DRAGGED: [Moment; 13] = [
    (0.0, [4., 4., 40., 28., 0., 1.], 0, true, true),
    (0.05, [1.995754, 2.396603, 44.008493, 31.206794, 0.200425, 1.011885], 0, true, true),
    (0.1, [-2.164687, -0.93175, 52.329374, 37.8635, 0.616469, 1.0161], 0, true, true),
    (0.2, [-5.372711, -3.498169, 58.745422, 42.996338, 0.937271, 1.015217], 0, true, true),
    (0.35, [15.95319, -4.71678, 58.470114, 45.43356, 0.996446, 1.014868], 0, true, true),
    (0.6, [47.070354, -4.848931, 58.188053, 45.697861, 0.999971, 1.014901], 0, true, true),
    (0.75, [45.612255, -3.287575, 58.692739, 42.575149, 0.921591, 1.008224], 1, true, true),
    (0.8, [46.732673, -0.749746, 52.612431, 37.499491, 0.602821, 1.000622], 1, true, true),
    (0.9, [48.315406, 2.584859, 44.459501, 30.830281, 0.179555, 1.], 1, true, true),
    (1.05, [48.992517, 4.002574, 41.0059, 27.994851, 0.0226, 1.000087], 1, true, true),
    (1.3, [48.999791, 4.000072, 41.000165, 27.999856, 0.000622, 1.], 1, true, true),
    (1.6, [49., 4., 41., 28., 0., 1.], 1, false, false),
    (2.5, [49., 4., 41., 28., 0., 1.], 1, false, false),
];
const CANCELLED: [Moment; 13] = [
    (0.0, [4., 4., 40., 28., 0., 1.], 0, true, true),
    (0.05, [13.521055, 3.071117, 43.831644, 29.857767, 0.11611, 1.011885], 0, true, true),
    (0.1, [39.93251, 0.494389, 54.460644, 35.011221, 0.438201, 1.0161], 0, true, true),
    (0.2, [72.520067, -2.684885, 67.575149, 41.369769, 0.835611, 1.015217], 0, true, true),
    (0.35, [13.186975, 3.10371, 43.697197, 29.79258, 0.112036, 0.99846], 0, true, true),
    (0.6, [4., 4., 40., 28., 0.000935, 1.], 0, true, true),
    (0.75, [4., 4., 40., 28., 0., 1.], 0, false, true),
    (0.8, [4., 4., 40., 28., 0., 1.], 0, false, true),
    (0.9, [4., 4., 40., 28., 0., 1.], 0, false, true),
    (1.05, [4., 4., 40., 28., 0., 1.], 0, false, false),
    (1.3, [4., 4., 40., 28., 0., 1.], 0, false, false),
    (1.6, [4., 4., 40., 28., 0., 1.], 0, false, false),
    (2.5, [4., 4., 40., 28., 0., 1.], 0, false, false),
];
const SET: [Moment; 13] = [
    (0.0, [4., 4., 40., 28., 0., 1.], 2, true, true),
    (0.05, [16.405522, 4., 41.635893, 28., 0., 1.], 2, false, true),
    (0.1, [45.686937, 4., 45.497179, 28., 0., 1.], 2, false, true),
    (0.2, [80.689262, 4., 50.11287, 28., 0., 1.], 2, false, true),
    (0.35, [93.21567, 4., 52., 28., 0., 1.], 2, false, true),
    (0.6, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (0.75, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (0.8, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (0.9, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (1.05, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (1.3, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (1.6, [95., 4., 52., 28., 0., 1.], 2, false, false),
    (2.5, [95., 4., 52., 28., 0., 1.], 2, false, false),
];
const REFUSED: [Moment; 13] = [
    (0.0, [4., 4., 40., 28., 0., 1.], 0, true, true),
    (0.05, [13.521055, 3.071117, 43.831644, 29.857767, 0.11611, 1.011885], 0, true, true),
    (0.1, [39.93251, 0.494389, 54.460644, 35.011221, 0.438201, 1.0161], 0, true, true),
    (0.2, [72.520067, -2.684885, 67.575149, 41.369769, 0.835611, 1.015217], 0, true, true),
    (0.35, [84.314142, -3.835526, 72.321545, 43.671052, 0.979441, 1.014868], 0, true, true),
    (0.6, [86., -4., 73., 44., 0.999435, 1.014901], 0, true, true),
    (0.75, [87.258359, -2.881459, 70.06383, 41.762918, 0.860119, 1.008224], 0, true, true),
    (0.8, [78.502396, 0.362594, 59.912298, 35.274812, 0.427987, 1.000622], 0, true, true),
    (0.9, [30.318628, 3.087516, 46.001228, 29.824969, 0.0709, 1.], 0, true, true),
    (1.05, [7.497942, 3.892819, 40.758518, 28.214362, 0.004, 1.000087], 0, true, true),
    (1.3, [4., 4., 40., 28., 0., 1.], 0, false, true),
    (1.6, [4., 4., 40., 28., 0., 1.], 0, false, false),
    (2.5, [4., 4., 40., 28., 0., 1.], 0, false, false),
];

fn letters(text: &str, _: f32, scale: f32, [x, y]: [f32; 2], _: bool, read: bool) -> Option<(f32, Option<Coverage>)> {
    let advance = match text {
        "One" => 24.,
        "Two" => 25.,
        _ => 36.,
    };
    let [width, height] = [(advance * scale) as i32, (9. * scale) as i32];
    let coverage = Coverage {
        pixels: vec![255; (width * height) as usize],
        bounds: [(x * scale) as i32, (y * scale) as i32 - height, width, height],
    };
    Some((advance, read.then_some(coverage)))
}

fn layout() -> SegmentedLayout {
    SegmentedLayout::new(&[24., 25., 36.], SegmentSize::ExtraLarge)
}

fn opened(source: &str, reduces_motion: bool) -> Screen {
    let mut screen = Screen::open(source, PageSurface { reduces_motion, ..wide() });
    draw(&mut screen);
    screen
}

fn wide() -> PageSurface {
    let mut surface = square(60.);
    surface.viewport.width = 300.;
    surface.grid.backing = 2.;
    surface
}

fn draw(screen: &mut Screen) -> SceneDrawing {
    let snapshot = screen.page.snapshot().unwrap();
    let bindings = Prepared { layout: Some(snapshot.layout), segment_label: Some(letters), ..Prepared::default() };
    let bounds = Frame { width: 300., height: 60., ..Frame::default() };
    SceneDrawing::new(snapshot.display.drawing().unwrap(), bounds, &bindings, snapshot.display).unwrap()
}

fn picture(screen: &mut Screen) -> Vec<u8> {
    let drawing = draw(screen);
    let paper = Paper { width: 300., height: 60., scale: 2., effects: true };
    paint(paper, drawing.list(), &Display::default()).unwrap().bgra().to_vec()
}

fn segments(screen: &Screen) -> InstanceId {
    let instances = screen.page.session().instances();
    instances.iter().find(|node| node.kind == Kind::Segments as u8).unwrap().identity
}

fn lens(screen: &mut Screen) -> Option<LensState> {
    draw(screen);
    let shown = screen.page.snapshot().unwrap();
    shown.display.drawing().unwrap().segment_lens(segments(screen), &layout())
}

fn moves(screen: &Screen) -> bool {
    screen.page.snapshot().unwrap().moves_on
}

fn press(screen: &mut Screen, x: f64) {
    screen.input(&[Touch::ClickPress { point: at(x, 30.), clicks: 1 }]);
}

fn drag(screen: &mut Screen, x: f64) {
    screen.input(&[Touch::MovePress { point: at(x, 30.), threshold: 3. }]);
}

fn release(screen: &mut Screen, x: f64) {
    screen.input(&[Touch::Release { point: at(x, 30.), window_local: None, cancelled: false }]);
}

type Act = fn(&mut Screen);

fn follows(name: &str, acts: &[(f64, Act)], expected: &[Moment]) {
    let mut screen = opened(SOURCE, false);
    let mut acts = acts.iter().peekable();
    for &(time, numbers, selected, lifted, animating) in expected {
        while let Some((due, act)) = acts.next_if(|(due, _)| *due <= time) {
            screen.now = *due;
            act(&mut screen);
            draw(&mut screen);
        }
        screen.frame_at(time);
        let state = lens(&mut screen).unwrap();
        let found = [state.rect.x, state.rect.y, state.rect.width, state.rect.height, state.p, state.platter.scale];
        let apart = found.iter().zip(numbers).map(|(a, b)| (a - b).abs()).fold(0., f64::max);
        assert!(apart < 1e-5, "{name} at {time}: {found:?} {numbers:?}");
        assert_eq!((state.selected, state.lifted, state.animating), (selected, lifted, animating), "{name} at {time}");
        if animating {
            assert!(moves(&screen), "{name} at {time}");
        }
    }
    assert!(!moves(&screen), "{name}");
}

#[test]
fn a_press_a_drag_and_a_choice_move_the_lens_as_in_swift() {
    follows("held", &[(0., |s| press(s, MIDDLES[0])), (0.7, |s| release(s, MIDDLES[0]))], &HELD);
    follows("picked", &[(0., |s| press(s, MIDDLES[2])), (0.7, |s| release(s, MIDDLES[2]))], &PICKED);
    let dragged: &[(f64, Act)] = &[
        (0., |s| press(s, MIDDLES[0])),
        (0.2, |s| drag(s, MIDDLES[0] + 20.)),
        (0.35, |s| drag(s, MIDDLES[1] + 6.)),
        (0.7, |s| release(s, MIDDLES[1] + 6.)),
    ];
    follows("dragged", dragged, &DRAGGED);
    let cancelled: &[(f64, Act)] = &[
        (0., |s| press(s, MIDDLES[2])),
        (0.2, |s| {
            s.input(&[Touch::CancelPress]);
        }),
    ];
    follows("cancelled", cancelled, &CANCELLED);
    follows("set", &[(0., |s| s.set("tab", Input::Int(2)))], &SET);
    let refused: &[(f64, Act)] = &[
        (0., |s| press(s, MIDDLES[2])),
        (0.7, |s| release(s, MIDDLES[2])),
        (0.75, |s| {
            s.surface.now = s.now;
            s.set("tab", Input::Int(0));
        }),
    ];
    follows("refused", refused, &REFUSED);
}

#[test]
fn a_control_at_rest_asks_for_no_frame() {
    let mut screen = opened(SOURCE, false);
    for time in [0., 0.1, 1.] {
        screen.frame_at(time);
        draw(&mut screen);
        assert!(!moves(&screen), "{time}");
    }
    press(&mut screen, MIDDLES[1]);
    screen.frame_at(1.01);
    draw(&mut screen);
    assert!(moves(&screen));
    release(&mut screen, MIDDLES[1]);
    for time in [1.1, 2.6, 2.7] {
        screen.frame_at(time);
        draw(&mut screen);
        assert_eq!(moves(&screen), time < 2., "{time}");
    }
}

#[test]
fn the_glass_title_under_the_pointer_is_picked() {
    for (x, expected) in [(LEFT + 42., 0), (LEFT + 51., 1), (LEFT + 97., 2), (LEFT + 146., 2)] {
        let mut screen = opened(SOURCE, false);
        screen.set("tab", Input::Int(if expected == 0 { 1 } else { 0 }));
        screen.frame_at(1.);
        draw(&mut screen);
        press(&mut screen, x);
        screen.frame_at(1.2);
        draw(&mut screen);
        release(&mut screen, x);
        assert_eq!(screen.value("tab"), Value::Int(expected), "{x}");
        screen.frame_at(4.);
        assert_eq!(lens(&mut screen).unwrap().rect, layout().pill_frames[expected as usize]);
    }
}

#[test]
fn a_disabled_control_and_reduced_motion_show_no_lens() {
    let mut screen = opened(SOURCE, false);
    press(&mut screen, MIDDLES[2]);
    screen.frame_at(0.4);
    assert!(lens(&mut screen).unwrap().lifted);
    screen.set("off", Input::Bool(true));
    let shown = screen.page.snapshot().unwrap();
    assert!(shown.display.drawing().unwrap().segment_lens(segments(&screen), &layout()).is_none());
    screen.frame_at(2.);
    assert!(!moves(&screen));
    release(&mut screen, MIDDLES[2]);
    assert_eq!(screen.value("tab"), Value::Int(0));

    let mut screen = opened(SOURCE, true);
    let rest = picture(&mut screen);
    press(&mut screen, MIDDLES[2]);
    screen.frame_at(0.4);
    assert!(lens(&mut screen).is_none());
    assert!(picture(&mut screen) == rest);
    assert!(!moves(&screen));
    release(&mut screen, MIDDLES[2]);
    assert_eq!(screen.value("tab"), Value::Int(2));
    screen.frame_at(0.5);
    assert!(lens(&mut screen).is_none());
    assert!(picture(&mut screen) != rest);
}

#[test]
fn a_held_title_is_drawn_through_a_lens_that_reaches_past_the_control() {
    let outside = |a: &[u8], b: &[u8]| {
        let rows = a.chunks(600 * 4).zip(b.chunks(600 * 4)).enumerate();
        let changed = rows.filter(|(_, (a, b))| a != b).map(|(row, _)| row as f64 / 2.);
        changed.fold((f64::MAX, f64::MIN), |(low, high), y| (low.min(y), high.max(y)))
    };
    let mut screen = opened(SOURCE, false);
    let rest = picture(&mut screen);
    press(&mut screen, MIDDLES[0]);
    screen.frame_at(0.6);
    let held = picture(&mut screen);
    let (top, bottom) = outside(&rest, &held);
    assert!(top <= 9. && bottom >= 50., "{top} {bottom}");
    drag(&mut screen, MIDDLES[2]);
    screen.frame_at(1.);
    let dragged = picture(&mut screen);
    assert!(dragged != held);
    release(&mut screen, MIDDLES[2]);
    screen.frame_at(1.1);
    assert!(picture(&mut screen) != dragged);
    screen.frame_at(4.);
    let settled = picture(&mut screen);
    let mut other = opened(&SOURCE.replace("tab = 0", "tab = 2"), false);
    assert!(picture(&mut other) == settled);
}

#[test]
fn replacing_a_held_title_cancels_the_press_even_when_its_width_stays_the_same() {
    let source = SOURCE
        .replace("state off", "state changed = false\nstate off")
        .replace(r#""Three""#, r#"changed ? "Other" : "Three""#);
    for redraw in [false, true] {
        let mut screen = opened(&source, false);
        press(&mut screen, MIDDLES[2]);
        screen.frame_at(0.4);
        assert!(lens(&mut screen).unwrap().lifted);
        screen.set("changed", Input::Bool(true));
        screen.frame_at(0.45);
        if redraw { draw(&mut screen); }
        release(&mut screen, MIDDLES[2]);
        assert_eq!(screen.value("tab"), Value::Int(0));
        screen.frame_at(2.);
        assert!(!lens(&mut screen).is_some_and(|state| state.lifted));
        assert!(!moves(&screen));
    }
}
