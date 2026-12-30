#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

const PLANT: &str = "Group { Mesh(.box).size([0.2, 1, 0.2]).position([0, 1, 0]) }.id(\"plant\")";

fn swayed(
    nodes: &str,
    options: &str,
    frames: usize,
    changes: &[(usize, f64)],
) -> Vec<([f32; 3], bool)> {
    let source = format!(
        "state value = 0.0\n\
         Scene3D(camera: .ortho(size: 4, position: [0, 1.5, 10], target: [0, 1.5, 0]){options}) {{\n{nodes}\n}}\
         .frame(width: 96, height: 96)"
    );
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = loom_compiler::compile(&source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut frame = |session: &Session<'_>, dt| {
        let frame = scene
            .frame_session(session, 1, root, dt, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let tip = frame
            .snapshot
            .authored(session.instances()[root + 2].identity.0)
            .unwrap();
        let [x, y, z, _] = frame.snapshot.get(tip).unwrap().world[3];
        ([x, y, z].map(|v| (v * 1000.).round() / 1000.), frame.lively)
    };
    (0..frames)
        .map(|n| {
            frame(&session, if n > 0 { 1. / 16. } else { 0. });
            for &(_, value) in changes.iter().filter(|change| change.0 == n) {
                session
                    .step(&[Event::Set(SlotId(0), Input::Double(value))])
                    .unwrap();
            }
            frame(&session, 0.)
        })
        .collect()
}

#[test]
fn a_node_leans_in_the_wind() {
    let calm = swayed(
        &format!("{PLANT}.position([0, 0.5, 0]).sway()"),
        "",
        40,
        &[],
    );
    assert_eq!(
        [calm[4], calm[12], calm[39]].map(|frame| frame.0),
        [
            [0.025, 1.496, 0.009],
            [0.062, 1.488, 0.022],
            [0.042, 1.492, 0.015]
        ]
    );
    assert!(calm.iter().all(|frame| frame.1));
    let gale = ", fields: [.wind(vector: [0, 2, 30])], gust: 3";
    let gale = swayed(
        &format!("{PLANT}.position([0, 0.5, 0]).sway(amount: 2.5)"),
        gale,
        13,
        &[],
    );
    assert_eq!(gale[12].0, [0., 0.963, 0.714]);
    let turned =
        ".position([0, 0.5, 0]).rotation([10, 30, -20]).scale([1, 2, 0.5]).sway(amount: 3)";
    assert_eq!(
        swayed(&format!("{PLANT}{turned}"), "", 13, &[])[12].0,
        [1.156, 2.025, 0.416]
    );
    let hidden = ".position([0, 0.5, 0]).visible(value != 1).sway()";
    let hidden = swayed(&format!("{PLANT}{hidden}"), "", 21, &[(10, 1.), (20, 0.)]);
    assert_eq!(
        [hidden[11], hidden[19], hidden[20]],
        [false, false, true].map(|moves| ([0.059, 1.489, 0.021], moves))
    );
    let away = swayed(
        &format!("{PLANT}.position([40, 0.5, 0]).sway()"),
        "",
        20,
        &[],
    );
    assert_eq!(away[19], ([40., 1.5, 0.], false));
}

#[test]
fn a_node_gives_way_to_its_neighbour_and_comes_to_rest() {
    let plant = "position([0, 0.5, 0]).sway(wind: false, push: [\"hero\"], radius: 1.5, stiffness: 6, damping: 0.4)";
    let hero = "Mesh(.box).size(0.4).position([value, 0.2, 0]).visible(value > -5).id(\"hero\")";
    let frames = swayed(
        &format!("{PLANT}.{plant}\n{hero}"),
        "",
        60,
        &[(0, -0.6), (12, -6.)],
    );
    assert_eq!(
        [frames[8], frames[20]].map(|frame| frame.0),
        [[0.252, 1.426, 0.], [-0.06, 1.489, 0.]]
    );
    assert_eq!(frames.iter().position(|frame| !frame.1), Some(49));
    assert_eq!(frames[59], ([0., 1.5, 0.], false));
}

#[test]
fn a_new_kick_shakes_a_node() {
    let plant = format!("{PLANT}.position([0, 0.5, 0]).sway(wind: false, kick: value)");
    let frames = swayed(&plant, "", 50, &[(4, 1.), (9, 2.)]);
    assert_eq!(
        [frames[3], frames[4]],
        [false, true].map(|moves| ([0., 1.5, 0.], moves))
    );
    assert_eq!(
        [frames[8], frames[12]].map(|frame| frame.0),
        [[0.102, 1.413, -0.261], [-0.146, 1.438, 0.171]]
    );
    assert_eq!(frames[49], ([0., 1.5, 0.], false));
}

#[test]
fn a_kick_changes_even_when_the_new_value_has_the_same_text() {
    let plant = format!("{PLANT}.position([0, 0.5, 0]).sway(wind: false, kick: value == 0 ? 1 : \"1\")");
    let frames = swayed(&plant, "", 9, &[(4, 1.)]);
    assert_eq!(frames[3], ([0., 1.5, 0.], false));
    assert_eq!(frames[8].0, [0.102, 1.413, -0.261]);
}
