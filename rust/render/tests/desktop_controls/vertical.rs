use crate::{
    desktop_input::{Screen, at, near},
    pointer::surface,
};
use loom_runtime::session::Input;

const FRAME: &str = ".padding(h: 6, v: 11).frame(width: 30, height: 100)";

fn open(value: &str, options: &str, change: &str, start: f64) -> Screen {
    let source = format!("state v = {start:?}\nHStack(spacing: 0) {{ Slider({value}{options}, vertical: true){FRAME}.onChange {{ {change}emit(\"v\", newValue) }}; Spacer() }}");
    Screen::open(&source, surface(60., 100.))
}

impl Screen {
    fn heard(&mut self, expected: &[f64]) {
        let values: Vec<f64> = self.events.iter().map(|event| event[2..].parse().unwrap()).collect();
        let same = values.iter().zip(expected).all(|(&value, &wanted)| near(value, wanted, 1e-9));
        assert!(values.len() == expected.len() && same, "{values:?} {expected:?}");
    }

    fn roll_at(&mut self, x: f64, y: f64, delta: (f64, f64), precise: bool) {
        self.scroll(at(x, y), delta.0, delta.1, precise);
    }
}

#[test]
fn the_knob_moves_by_as_much_as_the_pointer_that_holds_it() {
    for (value, change) in [("value: $v", ""), ("v", "v = newValue; ")] {
        let mut screen = open(value, ", min: 0, max: 10, step: 1", change, 5.);
        screen.down(15., 45.);
        screen.heard(&[]);
        screen.drag_to(15., 30.);
        screen.drag_to(50., 27.);
        screen.heard(&[7.5, 8.]);
        screen.up(15., 27.);
        screen.heard(&[7.5, 8.]);
    }
}

#[test]
fn a_pointer_or_wheel_that_only_goes_sideways_leaves_the_value_alone() {
    let mut screen = open("value: $v", ", min: 0, max: 100", "", 29.);
    screen.down(15., 63.);
    screen.drag_to(20., 63.);
    screen.up(20., 63.);
    screen.roll_at(15., 63., (-20., 0.), true);
    screen.heard(&[]);
}

#[test]
fn a_click_beside_the_knob_lands_on_release_on_a_step_from_the_top() {
    let mut screen = open("value: $v", ", min: 0, max: 10, step: 4", "", 10.);
    screen.down(15., 75.);
    screen.drag_to(15., 60.);
    screen.up(45., 60.);
    screen.heard(&[]);
    screen.click(15., 75.);
    screen.heard(&[2.]);
}

#[test]
fn a_click_between_two_steps_takes_the_one_mac_os_takes() {
    let mut screen = open("value: $v", ", min: 0, max: 10, step: 1", "", 0.);
    screen.click(15., 41.);
    screen.heard(&[7.]);
}

#[test]
fn arrows_step_from_the_value_left_by_the_wheel() {
    let mut screen = open("v", ", step: 0.1", "v = newValue; ", 0.5);
    screen.roll_at(15., 80., (0., 3.), true);
    screen.tab();
    for key in ["up", "down"] {
        screen.frame();
        screen.key(key);
    }
    screen.set("v", Input::Double(0.7));
    for _ in 0..4 {
        screen.frame();
        screen.key("up");
    }
    screen.heard(&[0.55, 0.65, 0.55, 0.8, 0.9, 1.]);
}

#[test]
fn the_wheel_moves_the_slider_and_not_the_page_under_it() {
    let source = format!(
        "state v = 5.0
        ScrollView {{ VStack(spacing: 0, alignment: .leading) {{
            Slider(v, min: 0, max: 10, vertical: true){FRAME}.onChange {{ v = newValue; emit(\"v\", newValue) }}
            Rect().frame(width: 60, height: 300)
        }} }}.id(\"page\")"
    );
    let mut screen = Screen::open(&source, surface(60., 100.));
    screen.roll_at(15., 80., (0., 6.), true);
    screen.roll_at(15., 80., (0., -120.), false);
    screen.heard(&[6., 5.5]);
    assert_eq!(screen.offset("page").y, 0.);
    screen.roll_at(45., 80., (0., -20.), true);
    assert_eq!(screen.offset("page").y, 20.);
    screen.heard(&[6., 5.5]);
}
