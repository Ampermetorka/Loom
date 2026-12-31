#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Host, Screen, at, near, square};
use loom_runtime::{
    controls::{
        Point,
        batch::{Input as Touch, Pinch},
        pointer_lock::Look,
        wheel::Phase,
    },
    display::{Affine, Effect, Op, Step},
    model::Frame,
    session::Input,
};

const SLOP: f64 = 3.;
const IMAGE_KEY: u16 = 29;

fn open(source: &str, right_to_left: bool) -> Screen {
    let mut surface = square(200.);
    surface.right_to_left = right_to_left;
    surface.renders_frames = true;
    Screen::open(source, surface)
}

impl Screen {
    fn pinch(&mut self, point: Point, amount: f64, phase: Phase) {
        self.input(&[Touch::Pinch {
            kind: Pinch::Magnify,
            point,
            phase,
            amount,
        }]);
    }

    fn twist(&mut self, point: Point, degrees: f64, phase: Phase) {
        self.input(&[Touch::Pinch {
            kind: Pinch::Rotate,
            point,
            phase,
            amount: degrees,
        }]);
    }

    fn drag_down(&mut self, point: Point) {
        self.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
        self.input(&[
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks: 1 },
        ]);
    }

    fn drag_move(&mut self, point: Point) {
        self.input(&[
            Touch::DragMove { point, threshold: SLOP, modifiers: 0 },
            Touch::MovePress { point, threshold: SLOP },
            Touch::Hover { point, leave_local: None, content_changed: false },
        ]);
    }

    fn drag_up(&mut self, point: Point) {
        self.input(&[
            Touch::DragEnd { point, threshold: SLOP, modifiers: 0 },
            Touch::PressHandlerEnd { point: Some(point) },
            Touch::Release { point, window_local: None, cancelled: false },
        ]);
    }

    fn picture_pose(&mut self, name: &str) -> (Affine, Frame) {
        self.page.ensure_display().unwrap();
        let snap = self.page.snapshot().unwrap();
        let scene = snap.display.drawing().unwrap();
        let instances = snap.session.instances();
        let properties = snap.session.properties();
        let values = snap.session.values();
        let mut stack: Vec<(usize, Affine)> = Vec::new();
        let mut current = Affine::moved(0., 0.);
        for (index, cmd) in scene.commands.iter().enumerate() {
            while stack.last().is_some_and(|&(end, _)| end == index) {
                current = stack.pop().unwrap().1;
            }
            match cmd.step {
                Step::Group { effect: Effect::Transform(t), end } => {
                    stack.push((end as usize, current));
                    current = current.then(t);
                }
                Step::Content(Op::Picture { frame, .. }) => {
                    let props = instances[cmd.instance as usize].properties.slice(properties).unwrap();
                    if let Some(prop) = props.iter().rev().find(|p| p.key == IMAGE_KEY && p.action.is_none())
                        && values.text(prop.value).unwrap() == name
                    {
                        return (current, current.bounds(frame));
                    }
                }
                _ => {}
            }
        }
        panic!("picture {name} not drawn");
    }
}

#[test]
fn a_pinch_stays_with_the_view_it_started_over() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onMagnify { emit("top", magnification, ended, x, y, cancelled) }
            Rect().frame(width: 200, height: 100).onMagnify { emit("bottom", magnification, ended) }
        }
        "#,
        false,
    );
    screen.pinch(at(20., 90.), 0., Phase::Began);
    screen.pinch(at(20., 120.), 0.5, Phase::Changed);
    screen.pinch(at(20., 120.), 0., Phase::Cancelled);
    screen.pinch(at(20., 120.), 0.5, Phase::Changed);
    assert_eq!(
        screen.take(),
        ["top 0 false 20 90 false", "top 0.5 false 20 120 false", "top 0 true 20 120 true"]
    );
}

#[test]
fn a_right_to_left_view_reports_the_logical_position_of_a_pinch() {
    let view = r#"Rect().frame(width: 200, height: 200).onMagnify { emit("pinch", x, y) }"#;
    let flips = ".flipsForRightToLeft()";
    let logical = ["pinch 180 90", "pinch 170 90"];
    let physical = ["pinch 20 90", "pinch 30 90"];
    for (source, expected) in [
        (view.to_string(), logical),
        (format!("{view}{flips}"), logical),
        (format!("ZStack {{ {view} }}{flips}"), logical),
        (format!(r#"{view}.layoutDirection(.leftToRight)"#), physical),
    ] {
        let mut screen = open(&source, true);
        screen.pinch(at(20., 90.), 0., Phase::Began);
        screen.pinch(at(30., 90.), 0.5, Phase::Changed);
        assert_eq!(screen.take(), expected, "{source}");
    }
}

#[test]
fn a_pinch_follows_the_dragged_view_until_the_pinch_ends() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onDrag { emit("drag", ended) }.onMagnify { emit("top", y, ended, cancelled) }
            Rect().frame(width: 200, height: 100).onMagnify { emit("bottom", ended) }
        }
        "#,
        false,
    );
    let away = at(20., 150.);
    screen.drag_down(at(20., 50.));
    screen.drag_move(away);
    screen.pinch(away, 0., Phase::Began);
    screen.drag_up(away);
    screen.pinch(away, 0.5, Phase::Changed);
    screen.pinch(away, 0., Phase::Cancelled);
    screen.pinch(away, 0.5, Phase::Changed);
    screen.pinch(away, 0., Phase::Began);
    screen.pinch(away, 0., Phase::Ended);
    assert_eq!(
        screen.take(),
        [
            "drag false",
            "top 150 false false",
            "drag true",
            "top 150 false false",
            "top 150 true true",
            "bottom false",
            "bottom true",
        ]
    );
}

#[test]
fn a_drag_cannot_take_a_new_pinch_when_it_becomes_busy_or_disabled() {
    for modifier in ["busy", "disabled"] {
        let mut screen = open(
            &format!(
                r#"
                state locked = false
                VStack(spacing: 0) {{
                    Rect().frame(width: 200, height: 100).onDrag {{ locked = true }}.onMagnify {{ emit("top") }}.{modifier}(locked)
                    Rect().frame(width: 200, height: 100).onMagnify {{ emit("bottom") }}
                }}
                "#
            ),
            false,
        );
        let away = at(20., 150.);
        screen.drag_down(at(20., 50.));
        screen.drag_move(away);
        screen.frame_at(0.1);
        screen.pinch(away, 0., Phase::Began);
        screen.pinch(away, 0., Phase::Ended);
        screen.drag_up(away);
        assert_eq!(screen.take(), ["bottom", "bottom"], "{modifier}");
    }
}

#[test]
fn a_control_above_takes_the_pinch_from_a_view_that_yields() {
    let mut screen = open(
        r#"ZStack { Rect().frame(width: 200, height: 200).onMagnify { emit("pinch") }.yieldsToControls(); Rect().frame(width: 60, height: 60).onTap { emit("tap") } }"#,
        false,
    );
    screen.pinch(at(100., 100.), 0., Phase::Began);
    assert_eq!(screen.take(), Vec::<String>::new());
    screen.pinch(at(10., 10.), 0., Phase::Began);
    assert_eq!(screen.take(), ["pinch"]);
}

#[test]
fn a_turn_reaches_the_deepest_view_that_turns_and_keeps_it() {
    let mut screen = open(
        r#"
        ZStack {
            Rect().frame(width: 200, height: 200).onRotate { emit("outer", degrees) }
            Rect().frame(width: 100, height: 100).onRotate { emit("inner", degrees, ended, x, y, cancelled) }
        }
        "#,
        false,
    );
    screen.twist(at(100., 100.), 0., Phase::Began);
    screen.twist(at(10., 10.), -7.5, Phase::Changed);
    screen.twist(at(100., 110.), 2., Phase::Ended);
    screen.twist(at(100., 110.), 2., Phase::Changed);
    assert_eq!(
        screen.take(),
        ["inner 0 false 50 50 false", "inner -7.5 false -40 -40 false", "inner 2 true 50 60 false"]
    );
}

#[test]
fn a_zoom_and_a_turn_together_each_reach_their_own_view() {
    let mut screen = open(
        r#"
        ZStack {
            Rect().frame(width: 200, height: 200).onRotate { emit("turn", degrees, ended, cancelled) }
            Rect().frame(width: 100, height: 100).onMagnify { emit("zoom", magnification, ended, cancelled) }
        }
        "#,
        false,
    );
    let p = at(100., 100.);
    for (zoom, turn, phase) in [(0., 0., Phase::Began), (0.5, 4., Phase::Changed), (0., 0., Phase::Cancelled)] {
        screen.pinch(p, zoom, phase);
        screen.twist(p, turn, phase);
    }
    assert_eq!(
        screen.take(),
        [
            "zoom 0 false false",
            "turn 0 false false",
            "zoom 0.5 false false",
            "turn 4 false false",
            "zoom 0 true true",
            "turn 0 true true",
        ]
    );
}

#[test]
fn a_disabled_view_gets_no_turn_and_a_control_above_takes_it() {
    let mut screen = open(
        r#"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onRotate { emit("off") }.disabled(true)
            ZStack { Rect().frame(width: 200, height: 100).onRotate { emit("turn") }.yieldsToControls(); Rect().frame(width: 40, height: 40).onTap { } }
        }
        "#,
        false,
    );
    for y in [50.0, 150.0] {
        screen.twist(at(100., y), 1., Phase::Began);
        screen.twist(at(100., y), 0., Phase::Ended);
    }
    assert_eq!(screen.take(), Vec::<String>::new());
    screen.twist(at(10., 150.), 0., Phase::Began);
    assert_eq!(screen.take(), ["turn"]);
}

#[test]
fn a_right_to_left_view_reports_the_logical_position_of_a_turn() {
    let mut screen = open(
        r#"Rect().frame(width: 200, height: 200).onRotate { emit("turn", degrees, x, y) }"#,
        true,
    );
    screen.twist(at(20., 90.), 3., Phase::Began);
    assert_eq!(screen.take(), ["turn 3 180 90"]);
}

#[test]
fn a_pinched_view_with_an_animation_follows_the_fingers() {
    let mut screen = open(
        r#"
        state zoom = 1
        ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 200, height: 200)
            .scale(zoom).animation(duration: 1, curve: "linear").onMagnify { zoom = zoom + magnification }
        "#,
        false,
    );
    screen.pinch(at(100., 100.), 0., Phase::Began);
    screen.pinch(at(100., 100.), 0.5, Phase::Changed);
    screen.frame_at(0.1);
    let (_, bounds) = screen.picture_pose("face");
    assert!(near(bounds.width, 60., 0.001), "width was {}", bounds.width);
    screen.pinch(at(100., 100.), 0.5, Phase::Ended);
    screen.frame_at(0.2);
    let (_, bounds) = screen.picture_pose("face");
    assert!(near(bounds.width, 80., 0.001), "ended width was {}", bounds.width);
}

#[test]
fn a_rotated_view_with_an_animation_follows_the_fingers() {
    let mut screen = open(
        r#"
        state angle = 0
        ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 200, height: 200)
            .rotation(angle).animation(duration: 1, curve: "linear").onRotate { angle = angle + degrees }
        "#,
        false,
    );
    screen.twist(at(100., 100.), 0., Phase::Began);
    screen.twist(at(100., 100.), 90., Phase::Changed);
    screen.frame_at(0.1);
    let (transform, _) = screen.picture_pose("face");
    let degrees = transform.b.atan2(transform.a).to_degrees();
    assert!(near(degrees, 90., 0.001), "angle was {degrees}");
    screen.twist(at(100., 100.), 45., Phase::Ended);
    screen.frame_at(0.2);
    let (transform, _) = screen.picture_pose("face");
    let degrees = transform.b.atan2(transform.a).to_degrees();
    assert!(near(degrees, 135., 0.001), "ended angle was {degrees}");
}

#[test]
fn a_looked_view_with_an_animation_follows_the_pointer() {
    let mut screen = open(
        r#"
        state shift = 0
        ZStack(alignment: .topLeading) {
            ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 40, height: 40)
                .offset(x: shift).animation(duration: 1, curve: "linear")
        }.frame(width: 200, height: 200).onLook { shift = shift + dx }
        "#,
        false,
    );
    let target = screen.page.look_target_at(at(50., 50.)).unwrap().unwrap();
    assert!(screen.page.perform_look(target.target, Look { dx: 40., dy: 0., locked: true }, &mut Host).unwrap());
    screen.frame_at(0.1);
    let (_, bounds) = screen.picture_pose("face");
    assert!(near(bounds.x, 40., 0.001), "x was {}", bounds.x);
    assert!(screen.page.perform_look(target.target, Look { dx: 20., dy: 0., locked: false }, &mut Host).unwrap());
    screen.frame_at(0.2);
    let (_, bounds) = screen.picture_pose("face");
    assert!(near(bounds.x, 60., 0.001), "unlock x was {}", bounds.x);
}

#[test]
fn non_tracking_control_input_preserves_follow_pointer_while_drag_end_clears_it() {
    let source = r#"
    state shift = 0
    ZStack(alignment: .topLeading) {
        ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 40, height: 40)
            .offset(x: shift).animation(duration: 1, curve: "linear")
    }.frame(width: 200, height: 200)
        .onMagnify { if magnification > 0 { shift = 40 } }
        .onDrag { if ended { shift = 40 } }
    "#;
    let hover = Touch::Hover { point: at(50., 50.), leave_local: None, content_changed: false };

    let mut via_follow = open(source, false);
    via_follow.page.follow_pointer();
    via_follow.input(&[hover]);
    via_follow.set("shift", Input::Double(40.));
    via_follow.frame_at(0.1);
    let (_, bounds) = via_follow.picture_pose("face");
    assert!(near(bounds.x, 40., 0.001), "follow_pointer x was {}", bounds.x);

    let mut via_pinch = open(source, false);
    via_pinch.input(&[
        Touch::Pinch { kind: Pinch::Magnify, point: at(50., 50.), phase: Phase::Began, amount: 0.25 },
        hover,
    ]);
    via_pinch.frame_at(0.1);
    let (_, bounds) = via_pinch.picture_pose("face");
    assert!(near(bounds.x, 40., 0.001), "pinch+hover x was {}", bounds.x);

    let mut via_drag_end = open(source, false);
    via_drag_end.drag_down(at(50., 50.));
    via_drag_end.drag_move(at(80., 50.));
    via_drag_end.page.follow_pointer();
    via_drag_end.drag_up(at(80., 50.));
    via_drag_end.frame_at(0.1);
    let (_, bounds) = via_drag_end.picture_pose("face");
    assert!(near(bounds.x, 4., 0.001), "drag end should animate, x was {}", bounds.x);
}

#[test]
fn a_hidden_drag_target_cannot_capture_a_new_pinch() {
    let mut seen = Vec::new();
    for (suffix, parent) in [(".hidden(locked)", ""), ("", ".hidden(locked)"), (".opacity(locked ? 0 : 1)", ""), ("", ".opacity(locked ? 0 : 1)")] {
        let mut screen = open(&format!(r#"
state locked = false
VStack(spacing: 0) {{
    ZStack {{ ZStack {{ Rect().frame(width: 200, height: 100).onDrag {{ locked = true }}.onMagnify {{ emit("top") }}{suffix} }}{parent} }}.frame(width: 200, height: 100)
    Rect().frame(width: 200, height: 100).onMagnify {{ emit("bottom") }}
}}
"#), false);
        let away = at(20., 150.);
        screen.drag_down(at(20., 50.));
        screen.drag_move(away);
        screen.frame_at(0.1);
        screen.pinch(away, 0., Phase::Began);
        screen.pinch(away, 0., Phase::Ended);
        screen.drag_up(away);
        seen.push(screen.take());
    }
    assert_eq!(seen, vec![vec!["bottom", "bottom"]; 4]);
}

#[test]
fn a_hidden_pressed_target_cannot_capture_a_new_rotation() {
    let mut seen = Vec::new();
    for (suffix, parent) in [(".hidden(locked)", ""), ("", ".hidden(locked)"), (".opacity(locked ? 0 : 1)", ""), ("", ".opacity(locked ? 0 : 1)")] {
        let mut screen = open(&format!(r#"
state locked = false
VStack(spacing: 0) {{
    ZStack {{ ZStack {{ Rect().frame(width: 200, height: 100).onPress {{ emit("press", pressed) }}.onRotate {{ emit("top") }}{suffix} }}{parent} }}.frame(width: 200, height: 100)
    Rect().frame(width: 200, height: 100).onRotate {{ emit("bottom") }}
}}
"#), false);
        let start = at(20., 50.);
        let away = at(20., 150.);
        screen.drag_down(start);
        assert_eq!(screen.take(), ["press true"]);
        screen.set("locked", Input::Bool(true));
        screen.frame_at(0.1);
        screen.take();
        screen.twist(away, 0., Phase::Began);
        screen.twist(away, 0., Phase::Ended);
        seen.push(screen.take());
        screen.drag_up(away);
    }
    assert_eq!(seen, vec![vec!["bottom", "bottom"]; 4]);
}
