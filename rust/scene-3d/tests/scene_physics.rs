#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_physics::limits::Limits;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Value},
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, GameAnswer, NoPhysics, Rest, Trust};

fn compile(source: &str) -> Vec<u8> {
    let libs = Libraries::standard();
    let opts = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &opts)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

#[test]
fn static_body_follows_the_document() {
    let bytes = compile(
        r#"
state wall = 0
state name = "wall"
Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
    Mesh(.box).size([1, 2, 4]).position([wall, 1, 0]).body3d(.static).id("wall")
}.frame(width: 400, height: 300)
"#,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    scene
        .frame_session(&session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
        .unwrap();
    session.step(&[Event::Set(SlotId(0), Input::Int(5))]).unwrap();
    scene
        .frame_session(&session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
        .unwrap();
    let Some(GameAnswer::Body(body)) =
        scene.world_query(session.values(), "g3d.body", &session.state()[1..2])
    else {
        panic!("missing wall body");
    };
    assert!((body.position[0] - 5.).abs() < 1e-4);
}

#[test]
fn a_small_ball_rests_on_the_floor() {
    let bytes = compile(
        r#"
state name = "ball"
Scene3D(camera: .ortho(size: 2), gravity: [0, -9.8, 0]) {
    Mesh(.box).size([4, 1, 4]).position([0, -0.5, 0]).body3d(.static).id("floor")
    Mesh(.sphere).size(0.04).position([0, 0.1, 0]).body3d(.dynamic).id("ball")
}.frame(width: 400, height: 300)
"#,
    );
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    for _ in 0..120 {
        scene
            .frame_session(&session, 1, root, 1. / 60., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
    }
    let Some(GameAnswer::Body(body)) =
        scene.world_query(session.values(), "g3d.body", &session.state()[..1])
    else {
        panic!("missing ball body");
    };
    let [x, y, z] = body.position;
    assert!((y - 0.02).abs() < 0.01, "the ball is at {:?}", body.position);
    assert!(x.abs() < 0.01 && z.abs() < 0.01, "the ball is at {:?}", body.position);
}

#[test]
fn missing_joint_target_keeps_the_bodys_other_joints() {
    let bytes = compile(
        r#"
import g3d
state hasHook = true
state hasExtra = false
state hasPost = true
state bob = "bob"
Scene3D(camera: .ortho(size: 12), gravity: [0, 0, 0]) {
    if hasHook { Mesh(.box).size(0.4).position([-3, 2, 0]).body3d(.static).id("hook") }
    if hasPost { Mesh(.box).size(0.4).position([3, 2, 0]).body3d(.static).id("post") }
    if hasExtra { Mesh(.box).size(0.4).position([0, 4, 0]).body3d(.static).id("extra") }
    Mesh(.sphere).size(0.4).position([0, 2, 0]).body3d(.dynamic)
        .joint3d(to: "nobody", kind: .distance)
        .joint3d(to: "hook", kind: .distance)
        .joint3d(to: "post", kind: .distance)
        .id("bob")
}.frame(width: 400, height: 300)
"#,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let step = |scene: &mut DocumentScene, session: &Session<'_>, frames: usize| {
        for _ in 0..frames {
            scene
                .frame_session(session, 1, root, 1. / 60., [400., 300.], &mut NoPhysics, &mut Rest)
                .unwrap();
        }
        let Some(GameAnswer::Body(body)) =
            scene.world_query(session.values(), "g3d.body", &session.state()[3..4])
        else {
            panic!("missing bob");
        };
        body.position
    };
    step(&mut scene, &session, 1);
    let push_right = [
        session.state()[3],
        Value::Double(2.),
        Value::Double(0.),
        Value::Double(0.),
    ];
    assert!(scene.world_action(session.values(), "g3d.push", &push_right));
    assert!(step(&mut scene, &session, 30)[0].abs() < 0.05);

    session.step(&[Event::Set(SlotId(1), Input::Bool(true))]).unwrap();
    step(&mut scene, &session, 5);
    session.step(&[Event::Set(SlotId(1), Input::Bool(false))]).unwrap();
    assert!(scene.world_action(session.values(), "g3d.push", &push_right));
    assert!(step(&mut scene, &session, 20)[0].abs() < 0.05);

    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    step(&mut scene, &session, 1);
    assert!(scene.world_action(session.values(), "g3d.push", &push_right));
    assert!(step(&mut scene, &session, 30)[0].abs() < 0.05);

    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    step(&mut scene, &session, 2);
    session.step(&[Event::Set(SlotId(2), Input::Bool(false))]).unwrap();
    step(&mut scene, &session, 2);
    assert!(scene.world_action(session.values(), "g3d.push", &push_right));
    assert!(step(&mut scene, &session, 30)[0].abs() < 0.05);

    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    step(&mut scene, &session, 2);
    assert!(scene.world_action(session.values(), "g3d.push", &push_right));
    assert!(step(&mut scene, &session, 30)[0] > 0.5);
}

#[test]
fn group_bodies_are_compounds_and_trust_caps_bodies() {
    let bytes = compile(
        r#"
state cross = "cross"
Scene3D(camera: .ortho(size: 10)) {
    Mesh(.plane).size([20, 1, 20]).body3d(.static)
    Group {
        Mesh(.box).size([2, 0.4, 0.4])
        Mesh(.box).size([0.4, 0.4, 2])
    }.position([0, 3, 0]).body3d(.dynamic).id("cross")
}.frame(width: 400, height: 300)
"#,
    );
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    for _ in 0..240 {
        scene
            .frame_session(&session, 1, root, 1. / 60., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
    }
    let Some(GameAnswer::Body(cross)) =
        scene.world_query(session.values(), "g3d.body", &session.state()[0..1])
    else {
        panic!("missing cross");
    };
    assert!((cross.position[1] - 0.2).abs() < 0.03, "{:?}", cross.position);

    let names: String = (0..300).map(|i| format!("state b{i} = \"b{i}\"\n")).collect();
    let capped_bytes = compile(&format!(
        r#"{names}
Scene3D(camera: .ortho(size: 8)) {{
    for i in range(300) key i {{
        Mesh(.box).position([i, 0, 0]).body3d(.static).id("b\(i)")
    }}
}}.frame(width: 100, height: 100)"#
    ));
    let capped_session = Session::open(
        decode(&capped_bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let capped_root = capped_session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut capped_scene = DocumentScene::new(Trust::Untrusted);
    capped_scene
        .frame_session(&capped_session, 1, capped_root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let body_count = (0..300)
        .filter(|&i| {
            matches!(
                capped_scene.world_query(
                    capped_session.values(),
                    "g3d.body",
                    &capped_session.state()[i..=i]
                ),
                Some(GameAnswer::Body(_))
            )
        })
        .count();
    assert_eq!(body_count, Limits::UNTRUSTED.max_bodies);
}

#[test]
fn same_steps_give_the_same_result() {
    let source = r#"
Scene3D(camera: .ortho(size: 10)) {
    Mesh(.plane).size([20, 1, 20]).body3d(.static)
    for i in range(15) key i {
        Mesh(.box).size(0.6).position([(i % 5) * 0.7 - 1.4, 1 + floor(i / 5) * 0.8, (i % 3) * 0.3]).body3d(.dynamic)
    }
    for i in range(15) key i {
        Mesh(.sphere).size(0.6).position([(i % 5) * 0.7 - 1.2, 4 + floor(i / 5) * 0.8, (i % 3) * 0.3]).body3d(.dynamic)
    }
}.frame(width: 400, height: 300)
"#;
    let bytes = compile(source);
    let play = || {
        let session = Session::open(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::App);
        for _ in 0..180 {
            scene
                .frame_session(&session, 1, root, 1. / 60., [400., 300.], &mut NoPhysics, &mut Rest)
                .unwrap();
        }
        let frame = scene
            .frame_session(&session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
        let out: Vec<[f32; 3]> = frame
            .picture
            .instances
            .iter()
            .skip(1)
            .map(|inst| [inst.transform[3][0], inst.transform[3][1], inst.transform[3][2]])
            .collect();
        assert_eq!(out.len(), 30);
        out
    };
    assert_eq!(play(), play());
}

#[test]
fn wind_field_accelerates_dynamic_boxes_in_bulk() {
    let names: String = (0..120).map(|i| format!("state n{i} = \"b{i}\"\n")).collect();
    let boxes: String = (0..120)
        .map(|i| {
            format!(
                "Mesh(.box).size(0.5).position([{}, 3, {}]).body3d(.dynamic).id(\"b{i}\")\n",
                i as i32 % 12 - 6,
                i as i32 / 12 - 5
            )
        })
        .collect();
    let bytes = compile(&format!(
        r#"{names}
Scene3D(camera: .perspective(position: [0, 8, 12], target: [0, 0, 0]), fields: [.wind(vector: [4, 0, 0])]) {{
{boxes}
}}.frame(width: 400, height: 300)"#
    ));
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    for _ in 0..21 {
        scene
            .frame_session(&session, 1, root, 1. / 60., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
    }
    for i in 0..120 {
        let Some(GameAnswer::Body(body)) =
            scene.world_query(session.values(), "g3d.body", &session.state()[i..=i])
        else {
            panic!("missing b{i}");
        };
        assert!(body.velocity[0] > 0.5, "b{i}: {:?}", body.velocity);
    }
}
