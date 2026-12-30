#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    host::{Kind, NamedBinding},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{Trust, Value},
    page::{Page, Surface},
    session::Event,
    values::Values,
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust as SceneTrust};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compile(source: &str, trust: loom_compiler::Trust) -> Vec<u8> {
    let options = Options {
        trust,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

fn bindings() -> [NamedBinding<'static, 'static>; 2] {
    [
        NamedBinding {
            name: "g3d.push",
            kind: Kind::Action,
            access: Trust::Untrusted,
            min_arguments: 2,
            max_arguments: 4,
            replies: &[],
        },
        NamedBinding {
            name: "g3d.reset",
            kind: Kind::Action,
            access: Trust::Untrusted,
            min_arguments: 0,
            max_arguments: 0,
            replies: &[],
        },
    ]
}

fn string_list(values: Values<'_>, value: Value) -> Vec<String> {
    let Value::List(range) = value else { panic!("{value:?}") };
    values
        .list(range)
        .unwrap()
        .iter()
        .map(|&v| match v {
            Value::String(id) => values.string(id).unwrap().to_owned(),
            _ => panic!("{v:?}"),
        })
        .collect()
}

fn number_list(values: Values<'_>, value: Value) -> Vec<f64> {
    let Value::List(range) = value else { panic!("{value:?}") };
    values
        .list(range)
        .unwrap()
        .iter()
        .map(|&v| values.double(v).unwrap())
        .collect()
}

const DROP_BODY: &str = r#"
    Mesh(.plane).size([10, 1, 10]).body3d(.static).id("floor")
    Mesh(.box).size([2, 0.2, 2]).position([0, 1.5, 0]).body3d(.static, sensor: true).visible(false).id("gate")
    Mesh(.sphere).position([0, 4, 0]).body3d(.dynamic).id("ball")
"#;

#[test]
fn sleeping_world_stops_scheduling_and_reawakens_after_an_impulse() {
    let source = format!(
        r#"
import g3d
state events = []
state sensorPair = []
state y = 4.0
on sensor3d(a, b) {{
    events.append("sensor3d")
    sensorPair = [a, b]
}}
on collide3d(a, b, s) {{
    events.append("collide3d")
}}
on settle3d() {{
    events.append("settle3d")
}}
on readPos() {{
    y = g3d.position("ball")[1]
}}
on kick() {{
    g3d.push("ball", 0, 5, 0)
}}
on restart() {{
    g3d.reset()
}}
Scene3D(camera: .ortho(size: 6, position: [0, 2, 10], target: [0, 2, 0]), shadows: false) {{
{DROP_BODY}
}}.frame(width: 96, height: 96)
"#
    );
    let bytes = compile(&source, loom_compiler::Trust::App);
    let mut surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page =
        Page::open_owned(&bytes, Trust::App, &[], &bindings(), surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(page.snapshot().unwrap().session.scene_moving());

    for _ in 0..300 {
        surface.now += 1. / 60.;
        let frame = page.step(&[], &[], surface, &mut Host).unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
    }
    let frame = page.step(&[Event::Handler("readPos", &[])], &[], surface, &mut Host).unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    let values = frame.session.values();
    let state = frame.session.state();
    let events = string_list(values, state[0]);
    let pair = string_list(values, state[1]);
    let resting = values.double(state[2]).unwrap();
    assert_eq!(events.first().map(String::as_str), Some("sensor3d"));
    assert_eq!(pair, vec!["gate", "ball"]);
    assert!(events.iter().any(|e| e == "collide3d"));
    assert_eq!(events.last().map(String::as_str), Some("settle3d"));
    assert_eq!(events.iter().filter(|e| e.as_str() == "settle3d").count(), 1);
    assert!(!page.snapshot().unwrap().session.scene_moving());
    assert!(resting < 1., "{resting}");

    let frame = page.step(&[Event::Handler("kick", &[])], &[], surface, &mut Host).unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    assert!(page.snapshot().unwrap().session.scene_moving());
    surface.now += 0.05;
    let frame = page.step(&[], &[], surface, &mut Host).unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    let frame = page.step(&[Event::Handler("readPos", &[])], &[], surface, &mut Host).unwrap();
    let kicked_y = frame.session.values().double(frame.session.state()[2]).unwrap();
    assert!(kicked_y > resting, "kicked={kicked_y} resting={resting}");

    let frame = page.step(&[Event::Handler("restart", &[])], &[], surface, &mut Host).unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    let frame = page.step(&[Event::Handler("readPos", &[])], &[], surface, &mut Host).unwrap();
    let reset_y = frame.session.values().double(frame.session.state()[2]).unwrap();
    assert!((reset_y - 4.).abs() < 0.001, "{reset_y}");
}

#[test]
fn body_falls_in_a_linear_scene() {
    let source = format!(
        r#"
import g3d
state y = 4.0
on readPos() {{ y = g3d.position("ball")[1] }}
Scene3D(camera: .ortho(size: 6, position: [0, 2, 10], target: [0, 2, 0]), shadows: false, linear: true) {{
{DROP_BODY}
}}.frame(width: 96, height: 96)
"#
    );
    let bytes = compile(&source, loom_compiler::Trust::App);
    let mut surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page =
        Page::open_owned(&bytes, Trust::App, &[], &bindings(), surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let first = scenes.images()[0].pixels.to_vec();

    for _ in 0..30 {
        surface.now += 1. / 60.;
        let frame = page.step(&[], &[], surface, &mut Host).unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
    }
    let fallen = scenes.images()[0].pixels.to_vec();
    let frame = page.step(&[Event::Handler("readPos", &[])], &[], surface, &mut Host).unwrap();
    let y = frame.session.values().double(frame.session.state()[0]).unwrap();
    assert!(y < 3.5, "{y}");
    assert_ne!(fallen, first);

    for _ in 0..270 {
        surface.now += 1. / 60.;
        let frame = page.step(&[], &[], surface, &mut Host).unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
    }
    assert!(!page.snapshot().unwrap().session.scene_moving());
}

#[test]
fn invalid_commands_do_not_wake_a_sleeping_body() {
    let source = format!(
        r#"
import g3d
on badKick() {{ g3d.push("removed", 1, 0, 0) }}
Scene3D(camera: .ortho(size: 6, position: [0, 2, 10], target: [0, 2, 0]), shadows: false) {{
{DROP_BODY}
}}.frame(width: 96, height: 96)
"#
    );
    let bytes = compile(&source, loom_compiler::Trust::App);
    let mut surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page =
        Page::open_owned(&bytes, Trust::App, &[], &bindings(), surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
    for _ in 0..300 {
        surface.now += 1. / 60.;
        let frame = page.step(&[], &[], surface, &mut Host).unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
    }
    assert!(!page.snapshot().unwrap().session.scene_moving());
    let frame = page.step(&[Event::Handler("badKick", &[])], &[], surface, &mut Host).unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    assert!(!page.snapshot().unwrap().session.scene_moving());
}

#[test]
fn fixed_ticks_respect_the_document_clock_and_the_trust_limit() {
    let source = r#"
state times = []
on fixedTick(dt) { times.append(dt) }
Scene3D(timeScale: 2, tickHz: 60) { Mesh(.box) }.frame(width: 96, height: 96)
"#;
    for (ctrust, rtrust, expected_count, expected_sum) in [
        (loom_compiler::Trust::App, Trust::App, 60usize, 1.0_f64),
        (loom_compiler::Trust::Untrusted, Trust::Untrusted, 15usize, 0.5_f64),
    ] {
        let bytes = compile(source, ctrust);
        let mut surface = Surface {
            viewport: Size { width: 96., height: 96. },
            ..Surface::default()
        };
        let mut page =
            Page::open_owned(&bytes, rtrust, &[], &[], surface, &mut Host).unwrap();
        let mut scenes = ScenePictures::default();
        scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
        for _ in 0..30 {
            surface.now += 1. / 60.;
            let frame = page.step(&[], &[], surface, &mut Host).unwrap();
            scenes.prepare_frame(&frame, 1., true).unwrap();
        }
        let snap = page.snapshot().unwrap();
        let times = number_list(snap.session.values(), snap.session.state()[0]);
        assert_eq!(times.len(), expected_count);
        let sum: f64 = times.iter().sum();
        assert!((sum - expected_sum).abs() < 1e-5, "{sum}");
    }
}

#[test]
fn fixed_time_is_independent_of_how_steps_are_grouped_into_frames() {
    let source = r#"
import g3d
state samples = []
on fixedTick(dt) { samples.append(g3d.fixedTime()) }
Scene3D(tickHz: 60) { Mesh(.box) }.frame(width: 96, height: 96)
"#;
    let bytes = compile(source, loom_compiler::Trust::App);
    let sample = |frames: usize| -> Vec<f64> {
        let mut surface = Surface {
            viewport: Size { width: 96., height: 96. },
            ..Surface::default()
        };
        let mut page =
            Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
        let mut scenes = ScenePictures::default();
        scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
        for _ in 0..frames {
            surface.now += 1. / frames as f64;
            let frame = page.step(&[], &[], surface, &mut Host).unwrap();
            scenes.prepare_frame(&frame, 1., true).unwrap();
        }
        let snap = page.snapshot().unwrap();
        let samples = number_list(snap.session.values(), snap.session.state()[0]);
        assert_eq!(samples.len(), 60);
        assert_eq!(samples.last(), Some(&1.));
        samples
    };
    let reference = sample(60);
    assert_eq!(sample(30), reference);
    assert_eq!(sample(15), reference);
}

#[test]
fn element_keeps_its_body_when_a_new_driver_picks_it_up() {
    let source = format!(
        r#"
import g3d
state ball = "ball"
Scene3D(camera: .ortho(size: 6, position: [0, 2, 10], target: [0, 2, 0]), shadows: false) {{
{DROP_BODY}
}}.frame(width: 96, height: 96)
"#
    );
    let bytes = compile(&source, loom_compiler::Trust::App);
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let snap = page.snapshot().unwrap();
    let root = snap.session.instances().iter().position(|e| e.kind == 24).unwrap();
    {
        let mut first = DocumentScene::new(SceneTrust::App);
        let frame = first
            .frame(&snap, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert!(frame.snapshot.has_bodies());
    }
    let mut replacement = DocumentScene::new(SceneTrust::App);
    replacement
        .frame(&snap, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let args = [
        snap.session.state()[0],
        Value::Double(1.),
        Value::Double(0.),
        Value::Double(0.),
    ];
    assert!(replacement.world_action(snap.session.values(), "g3d.push", &args));
}

#[test]
fn no_world_until_needed_and_no_stepping_while_paused() {
    let still_bytes = compile(
        "Scene3D(shadows: false) { Mesh(.box) }.frame(width: 96, height: 96)",
        loom_compiler::Trust::App,
    );
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let still_page = Page::open_owned(&still_bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let snap = still_page.snapshot().unwrap();
    let root = snap.session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut still_scene = DocumentScene::new(SceneTrust::App);
    let frame = still_scene
        .frame(&snap, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert!(!frame.snapshot.has_bodies());

    for setting in ["paused: true", "timeScale: 0"] {
        let source = format!(
            r#"
import g3d
state y = 0.0
state ft = 0.0
on read() {{
    y = g3d.position("box")[1]
    ft = g3d.fixedTime()
}}
Scene3D({setting}) {{
    Mesh(.box).position([0, 3, 0]).body3d(.dynamic).id("box")
}}.frame(width: 96, height: 96)
"#
        );
        let bytes = compile(&source, loom_compiler::Trust::App);
        let mut s = surface;
        let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        let mut scenes = ScenePictures::default();
        scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
        s.now += 0.1;
        let frame = page.step(&[], &[], s, &mut Host).unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
        let frame = page.step(&[Event::Handler("read", &[])], &[], s, &mut Host).unwrap();
        let values = frame.session.values();
        let state = frame.session.state();
        if setting == "paused: true" {
            assert!(!frame.session.scene_moving());
        }
        assert_eq!(values.double(state[1]), Some(0.));
        assert_eq!(values.double(state[0]), Some(3.));
    }
}
