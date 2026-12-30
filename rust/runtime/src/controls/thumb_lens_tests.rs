use super::*;
use crate::{controls::step_slider::Geometry, display::{Step, ThumbGlass}, layout::style::flag, model::Frame};

const SLIDER: &str = include_str!("../../tests/fixtures/thumb-lens-slider.txt");
const SWITCH: &str = include_str!("../../tests/fixtures/thumb-lens-switch.txt");
const SMALL_SWITCH: &str = include_str!("../../tests/fixtures/thumb-lens-small-switch.txt");
const AWAY: usize = 2;
const TRAVEL: [(f64, f64); 4] = [(15.5, 0.2446), (30.5, 0.5507), (60.5, 0.8742), (90.5, 0.9686)];
const GROWTH: [(f64, f64); 4] = [(15.5, 0.3857), (30.5, 0.7278), (60.5, 0.9571), (90.5, 0.9937)];

fn open(text: &str) -> Test {
    let mut test = Test::open(text.trim(), false);
    test.surface.viewport = Size { width: 400., height: 70. };
    test.wait(0.);
    test
}

struct Track {
    origin: (f64, f64),
    geometry: Geometry,
}

impl Track {
    fn center(&self, index: usize) -> f64 {
        self.origin.0 + self.geometry.center(index)
    }
    fn local(&self, index: usize) -> Frame {
        self.geometry.thumb(index as f64)
    }
}

fn lifted(rest: Frame) -> Frame {
    Frame { x: rest.x - 7., y: rest.y - 4., width: rest.width + 14., height: rest.height + 8. }
}

fn sides(frame: Frame) -> [f64; 4] {
    [frame.x, frame.y, frame.width, frame.height]
}

fn close(shown: Frame, expected: Frame, accuracy: f64, label: &str) {
    for (a, b) in sides(shown).into_iter().zip(sides(expected)) {
        assert!((a - b).abs() <= accuracy, "{label}: {shown:?} {expected:?}");
    }
}

impl Test {
    fn at(&mut self, time: f64) -> bool {
        self.surface.now = 1. + time;
        self.wait(0.)
    }

    fn track(&self) -> Track {
        let page = self.page.snapshot().unwrap();
        let items = page.session.instances();
        let at = items.iter().position(|i| i.kind == Kind::StepSlider as u8).unwrap();
        let element = page.layout.element(at).unwrap();
        let tree = &page.layout.layout.tree;
        let frame = tree.n(element).frame;
        let style = tree.style(element);
        let geometry = Geometry::new(
            Size { width: frame.width, height: frame.height },
            4,
            style.padding,
            style.has(flag::TITLED),
            &[],
            page.layout.layout.scale,
        );
        Track { origin: (frame.x, frame.y), geometry }
    }

    fn glass(&self) -> Option<ThumbGlass> {
        let page = self.page.snapshot().unwrap();
        let slides = page.session.instances().iter().any(|i| i.kind == Kind::StepSlider as u8);
        slides.then(|| self.thumb_look()).flatten().and_then(|thumb| thumb.glass)
    }

    fn switch_glass(&self) -> Option<ThumbGlass> {
        let scene = self.page.snapshot().unwrap().display.drawing()?;
        let raised = scene.raised_switches.first()?;
        let Step::Shadow { shell, .. } = scene.commands[raised.command as usize].step else {
            panic!("the thumb of the switch does not follow its lens");
        };
        let mut glass = raised.glass;
        glass.frame.x -= shell.frame.x + shell.frame.width / 2.;
        glass.frame.y -= shell.frame.y + shell.frame.height / 2.;
        Some(glass)
    }

    fn assert_moves(&mut self, switch: bool, from: Frame, to: Frame, lift: (f64, f64), shares: [(f64, f64); 4], since: f64) {
        for (steps, share) in shares {
            let moving = self.at(since + steps / 300.);
            let shown = if switch { self.switch_glass() } else { self.glass() }.unwrap();
            assert!(moving, "{steps}");
            let expected = lift.0 + (lift.1 - lift.0) * share;
            assert!((shown.lift - expected).abs() <= 2e-4, "{steps}: lift {} {expected}", shown.lift);
            let mix = |a: f64, b: f64| a + (b - a) * share;
            let frame = Frame { x: mix(from.x, to.x), y: mix(from.y, to.y), width: mix(from.width, to.width), height: mix(from.height, to.height) };
            close(shown.frame, frame, 0.03, &format!("{steps}"));
        }
    }
}

#[test]
fn a_press_and_a_release_move_the_lens_of_a_step_slider_with_the_springs_of_the_mac() {
    let mut test = open(SLIDER);
    let track = test.track();
    let rest = [0, 2].map(|index| track.local(index));
    test.press(track.center(2), 47.);
    test.assert_moves(false, rest[0], lifted(rest[1]), (0., 1.), TRAVEL, 0.);
    test.at(2.);
    test.release(track.center(2), 47., false);
    test.assert_moves(false, lifted(rest[1]), rest[1], (1., 0.), GROWTH, 2.);
    test.at(2.1);
    assert!(!test.at(4.));
    assert_eq!(test.thumb_look(), None);
    test.press(track.center(2), 47.);
    test.assert_moves(false, rest[1], lifted(rest[1]), (0., 1.), GROWTH, 4.);
}

#[test]
fn a_drag_puts_the_lens_at_the_pointer_at_once_and_a_release_carries_it_to_the_step() {
    let mut test = open(SLIDER);
    let track = test.track();
    test.press(track.center(0), 47.);
    test.at(0.05);
    let x = track.center(1) + 20.;
    test.drag(x, 47.);
    let rest = track.local(1);
    let held = lifted(Frame { x: rest.x + 20., ..rest });
    for time in [0.05, 1.] {
        test.at(time);
        let look = test.glass().unwrap();
        close(look.frame, held, 1e-6, "held");
        assert_eq!(look.lift, 1.);
    }
    assert!(!test.at(1.), "a held lens that rests asks for more frames");
    test.release(x, 47., false);
    test.assert_moves(false, held, rest, (1., 0.), TRAVEL, 1.);
}

#[test]
fn the_thumb_of_a_step_slider_fades_under_its_lens_and_back() {
    let mut test = open(SLIDER);
    let track = test.track();
    let fades = |test: &mut Test, times: &[f64], expected: &[f64]| {
        for (&time, &opacity) in times.iter().zip(expected) {
            test.at(time);
            let shown = test.glass().unwrap().opacity;
            assert!((shown - opacity).abs() <= 1e-3, "{time}: {shown} {opacity}");
        }
    };
    test.press(track.center(0), 47.);
    fades(&mut test, &[0., 0.05, 0.1], &[1., 0.6219, 0.3154]);
    test.release(track.center(0), 47., false);
    fades(&mut test, &[0.1, 0.2], &[0.3154, 0.3154 + 0.6846 * 0.6846]);
    test.at(2.);
    test.press(track.center(0), 47.);
    test.at(3.);
    test.release(track.center(0), 47., false);
    fades(&mut test, &[3., 3.05, 3.1, 3.2], &[0., 0.3781, 0.6846, 1.]);
}

fn percent(test: &mut Test, times: [f64; 4]) -> [f64; 4] {
    times.map(|time| {
        test.at(time);
        (test.switch_glass().map_or(-1., |glass| glass.opacity) * 100.).round()
    })
}

#[test]
fn the_lens_and_the_thumb_of_a_switch_move_as_on_the_mac() {
    let mut test = open(SWITCH);
    let rest = Frame { x: -19.5, y: -12., width: 39., height: 24. };
    let held = Frame { x: -30., y: -18., width: 60., height: 36. };
    assert_eq!(test.switch_glass(), None);
    test.at(1.);
    test.press(190., 35.);
    assert_eq!(percent(&mut test, [1., 1.05, 1.1, 1.2]), [100., 87., 50., 0.]);
    let mut moving = open(SWITCH);
    moving.at(1.);
    moving.press(190., 35.);
    moving.assert_moves(true, rest, held, (0., 1.), GROWTH, 1.);
    test.release(190., 35., false);
    test.at(3.);
    let mut released = open(SWITCH);
    released.at(1.);
    released.press(190., 35.);
    released.at(3.);
    released.release(190., 35., false);
    assert_eq!(percent(&mut released, [3., 3.05, 3.1, 3.2]), [0., 13., 50., 100.]);
    let mut falling = open(SWITCH);
    falling.at(1.);
    falling.press(190., 35.);
    falling.at(3.);
    falling.release(190., 35., false);
    falling.assert_moves(true, held, rest, (1., 0.), GROWTH, 3.);
    falling.at(5.);
    assert_eq!(falling.switch_glass(), None);
}

#[test]
fn a_switch_that_comes_back_shows_no_old_lens() {
    let mut test = open(SMALL_SWITCH);
    test.press(190., 35.);
    test.at(1.);
    test.at(1.4);
    assert!(test.switch_glass().is_some());
    test.set(AWAY, true);
    test.at(1.41);
    test.release(190., 35., false);
    test.set(AWAY, false);
    test.at(1.42);
    assert_eq!(test.switch_glass(), None);
}

#[test]
fn less_motion_shows_no_lens() {
    for (text, x, y) in [(SLIDER, 200., 47.), (SMALL_SWITCH, 190., 35.)] {
        let mut test = open(text);
        test.surface.reduces_motion = true;
        test.press(x, y);
        test.at(0.1);
        assert_eq!((test.glass(), test.switch_glass()), (None, None));
        test.drag(x + 20., y);
        test.at(0.2);
        assert_eq!((test.glass(), test.switch_glass()), (None, None));
        test.release(x + 20., y, false);
        test.at(0.3);
        assert_eq!((test.glass(), test.switch_glass()), (None, None));
    }
}

#[test]
fn a_press_above_the_track_shows_no_lens() {
    let mut test = open(SLIDER);
    test.press(200., 19.);
    test.at(0.1);
    assert_eq!(test.glass(), None);
    test.press(200., 32.);
    test.at(0.2);
    assert!(test.glass().is_some());
}

#[test]
fn the_lens_goes_at_once_without_motion_or_glass_and_after_a_cancel() {
    for (name, holds) in [("less motion", true), ("flat", true), ("cancel", false)] {
        for (text, x, y) in [(SLIDER, 200., 47.), (SMALL_SWITCH, 190., 35.)] {
            let step = text == SLIDER;
            let mut test = open(text);
            test.press(x, y);
            test.at(0.1);
            let shown = |test: &Test| if step { test.glass() } else { test.switch_glass() };
            assert!(shown(&test).is_some(), "{name} {step}");
            match name {
                "less motion" => test.surface.reduces_motion = true,
                "flat" => test.surface.reduces_transparency = true,
                _ => {
                    test.send(Input::CancelPress);
                }
            }
            if holds {
                test.drag(x + 10., y);
            }
            test.at(0.12);
            assert_eq!(shown(&test), None, "{name} {step}");
            if step {
                assert_eq!(test.thumb().is_some(), holds, "{name}");
                if holds {
                    let before = test.thumb();
                    test.drag(x - 60., y);
                    test.at(0.13);
                    assert!(test.thumb() < before, "{name}");
                }
            }
        }
    }
}

#[test]
fn the_lens_goes_when_the_button_was_released_elsewhere() {
    let mut test = open(SLIDER);
    let track = test.track();
    test.press(track.center(2), 47.);
    test.at(0.1);
    assert!(test.glass().is_some());
    let point = Point { x: track.center(2), y: 47. };
    test.send(Input::Hover { point, leave_local: None, content_changed: false });
    test.at(0.12);
    assert_eq!(test.glass(), None);
}

#[test]
fn the_lens_stays_on_the_thumb_of_a_slider_that_is_resized() {
    let mut test = open(SLIDER);
    test.press(256., 47.);
    test.at(1.);
    test.surface.viewport.width = 300.;
    test.at(1.01);
    let track = test.track();
    assert!((track.center(2) - 190.).abs() <= 1.);
    close(test.glass().unwrap().frame, lifted(track.local(2)), 0., "resized");
    assert!(!test.at(1.01), "a held lens that rests asks for more frames");
}

#[test]
fn a_step_from_the_app_or_a_screen_reader_moves_the_lens_at_once() {
    for reads in [false, true] {
        let mut test = open(SLIDER);
        test.surface.accessibility = reads;
        let track = test.track();
        let x = track.center(2) + 20.;
        test.press(x, 47.);
        test.at(1.);
        test.release(x, 47., false);
        test.at(1.45);
        assert!(test.glass().is_some());
        if reads {
            let snapshot = test.page.snapshot().unwrap();
            let row = snapshot.access.iter().position(|n| n.role == Role::Slider).unwrap() as u32;
            let revision = snapshot.revision;
            let tap = Tap { local: Point::default(), window: Point::default(), modifiers: 0 };
            assert!(test.page.accessibility_action(revision, row, AccessAction::Decrement, tap, &mut Host).unwrap());
        } else {
            let event = Event::Set(SlotId(0), Argument::Int(1));
            test.page.step(&[event], &[], test.surface, &mut Host).unwrap();
        }
        test.at(1.46);
        assert_eq!(test.thumb_look(), None, "{reads}");
    }
}

fn resting(step: usize) -> (Test, Track) {
    let mut test = open(SLIDER);
    let track = test.track();
    test.press(track.center(step), 47.);
    test.at(1.);
    assert!(!test.at(1.1));
    (test, track)
}

#[test]
fn a_drag_after_a_rest_is_drawn_at_once_and_its_release_starts_frames_again() {
    let (mut test, track) = resting(0);
    test.drag(track.center(2), 47.);
    assert_eq!(test.thumb(), Some(2.));
    close(test.glass().unwrap().frame, lifted(track.local(2)), 1e-6, "dragged");
    assert!(!test.at(1.2));
    test.release(track.center(2), 47., false);
    assert!(test.at(1.25));
    assert!(test.glass().is_some_and(|glass| glass.lift < 1.));
    test.at(3.);
    assert!(!test.at(3.1));
    assert_eq!((test.glass(), &*test.state()[0]), (None, "2"));
}

#[test]
fn a_resize_after_a_rest_draws_the_lens_in_its_new_place() {
    let (mut test, before) = resting(2);
    test.surface.viewport.width = 300.;
    test.at(1.2);
    let track = test.track();
    assert!(track.local(2).x < before.local(2).x);
    close(test.glass().unwrap().frame, lifted(track.local(2)), 1e-6, "resized");
    assert!(!test.at(1.3));
}

#[test]
fn a_value_set_by_the_app_after_a_rest_is_followed_when_the_thumb_is_let_go() {
    let (mut test, track) = resting(0);
    let event = Event::Set(SlotId(0), Argument::Int(3));
    test.page.step(&[event], &[], test.surface, &mut Host).unwrap();
    assert_eq!(test.thumb(), Some(0.));
    close(test.glass().unwrap().frame, lifted(track.local(0)), 1e-6, "set");
    test.release(track.center(0), 47., false);
    assert!(test.at(1.25));
    test.at(3.);
    assert!(!test.at(3.1));
    assert_eq!((test.glass(), &*test.state()[0]), (None, "0"));
}
