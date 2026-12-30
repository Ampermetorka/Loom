#![forbid(unsafe_code)]

mod page;

use loom_model_payload::{Limits, decode};
use loom_runtime::{
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{
    BodyState, DocumentScene, GameAnswer, ModelAsset, ModelCommand, NoPhysics, Play, Rest, Snapshot, Trust,
};
use page::{in_view, on_page, resource};
use std::collections::HashSet;

type Point = [f32; 3];

const DOWN: Point = [0.0, -1.0, 0.0];
const BOXES: [(&str, u32, Point, u32); 4] = [
    ("entry.a", 0, [-2.0, 0.5, 0.0], 0),
    ("entry.b", 0, [0.0, 0.5, 0.0], 1),
    ("entry.c", 0, [2.0, 0.5, 0.0], 0),
    ("entry.c.top", 3, [2.0, 1.5, 0.0], 1),
];

struct Track {
    joint: u32,
    translations: Vec<f32>,
    scales: Vec<f32>,
}

fn words(out: &mut Vec<u8>, values: impl IntoIterator<Item = u32>) {
    out.extend(values.into_iter().flat_map(u32::to_le_bytes));
}

fn floats(out: &mut Vec<u8>, values: &[f32]) {
    words(out, values.iter().map(|v| v.to_bits()));
}

fn name(out: &mut Vec<u8>, name: &str) {
    words(out, [name.len() as u32]);
    out.extend(name.bytes());
}

fn cube(center: Point) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for face in 0..6 {
        let (axis, sign) = (face / 2, if face % 2 == 0 { 0.5 } else { -0.5 });
        let base = (positions.len() / 3) as u32;
        for (u, v) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            let mut corner = [0.0; 3];
            corner[axis] = sign;
            corner[(axis + 1) % 3] = u;
            corner[(axis + 2) % 3] = v;
            positions.extend((0..3).map(|i| center[i] + corner[i]));
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    (positions, indices)
}

fn boxes(clip: &[Track]) -> Vec<u8> {
    let mut out = Vec::new();
    words(
        &mut out,
        [0x334d_4754, 2, 0, 0, 2, 6, u32::from(!clip.is_empty()), 0],
    );
    for mesh in 0..2 {
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        let mut joints = Vec::new();
        for (i, (_, _, center, _)) in BOXES.iter().enumerate().rev().filter(|(_, b)| b.3 == mesh) {
            let base = (positions.len() / 3) as u32;
            let (corners, faces) = cube(*center);
            joints.extend([i as u16 + 1, 0, 0, 0].repeat(corners.len() / 3));
            positions.extend(corners);
            indices.extend(faces.iter().map(|i| base + i));
        }
        let count = positions.len() / 3;
        words(
            &mut out,
            [count as u32, (indices.len() / 3) as u32, 4 | 8, u32::MAX],
        );
        name(&mut out, ["body.skin", "wear.top"][mesh as usize]);
        floats(&mut out, &positions);
        out.extend(joints.iter().flat_map(|j| j.to_le_bytes()));
        floats(&mut out, &[1.0, 0.0, 0.0, 0.0].repeat(count));
        words(&mut out, indices);
    }
    let joints = [("root", u32::MAX, 0.0)]
        .into_iter()
        .chain(BOXES.map(|b| (b.0, b.1, 0.0)))
        .chain([("hand", 2, 1.0)]);
    for (label, parent, height) in joints {
        name(&mut out, label);
        words(&mut out, [parent]);
        floats(
            &mut out,
            &[0.0, height, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        );
        floats(
            &mut out,
            &std::array::from_fn::<_, 16, _>(|i| f32::from(i % 5 == 0)),
        );
    }
    if !clip.is_empty() {
        name(&mut out, "lift");
        floats(&mut out, &[1.0]);
        words(&mut out, [clip.len() as u32, 0]);
        for track in clip {
            let flags = u32::from(!track.translations.is_empty())
                | u32::from(!track.scales.is_empty()) << 2;
            words(&mut out, [track.joint, 2, flags]);
            floats(&mut out, &[0.0, 1.0]);
            floats(&mut out, &track.translations);
            floats(&mut out, &track.scales);
        }
    }
    out
}

fn lift() -> Vec<u8> {
    boxes(&[
        Track {
            joint: 2,
            translations: vec![0.0, 0.0, 0.0, 0.0, 3.0, 0.0],
            scales: vec![],
        },
        Track {
            joint: 1,
            translations: vec![],
            scales: vec![1.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        },
    ])
}

struct Shown {
    lively: bool,
    triangles: usize,
    meshes: usize,
    top: Vec<Option<f32>>,
    places: Vec<Point>,
    changed: Vec<usize>,
}

fn show(scene: &mut DocumentScene, session: &Session<'_>, dt: f64, columns: &[f32]) -> Shown {
    let root = DocumentScene::containers(session, 0, None, 1)[0];
    let frame = scene
        .frame_session(
            session,
            1,
            root,
            dt,
            [320.0, 200.0],
            &mut NoPhysics,
            &mut Rest,
        )
        .unwrap();
    Shown {
        lively: frame.lively,
        triangles: frame
            .picture
            .instances
            .iter()
            .map(|i| i.mesh.indices().len() / 3)
            .sum(),
        meshes: frame
            .picture
            .instances
            .iter()
            .map(|i| i.mesh.vertices().as_ptr())
            .collect::<HashSet<_>>()
            .len(),
        top: columns
            .iter()
            .map(|&x| height(&frame.snapshot, x))
            .collect(),
        places: frame
            .picture
            .instances
            .iter()
            .map(|i| std::array::from_fn(|axis| i.transform[3][axis]))
            .collect(),
        changed: {
            let mut changed = frame.snapshot.changed.to_vec();
            changed.sort_unstable();
            changed
        },
    }
}

fn height(snapshot: &Snapshot<'_>, x: f32) -> Option<f32> {
    snapshot
        .pick([x, 10.0, 0.0], DOWN, |_| true)
        .map(|(_, point)| point[1])
}

#[test]
fn parts_are_contiguous_index_ranges_of_their_subtree() {
    let bytes = boxes(&[]);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let asset = ModelAsset::prepare(&payload, Trust::App).unwrap();
    for (sub, mesh) in asset.meshes.iter().zip(payload.meshes()) {
        let triangles = |indices: &[u32]| {
            let mut all: Vec<_> = indices.as_chunks::<3>().0.to_vec();
            all.sort_unstable();
            all
        };
        let original: Vec<_> = mesh.indices.integers().collect();
        assert_eq!(
            triangles(&sub.indices),
            triangles(&original),
            "grouping only reorders whole triangles"
        );
    }
    let part = |name| asset.part(name).unwrap();
    let meshes = |name| {
        part(name)
            .pieces
            .iter()
            .map(|piece| piece.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(part("entry.a").triangles, 12);
    assert_eq!(meshes("entry.a"), [0]);
    assert_eq!(part("entry.a").bounds.lo, [-2.5, 0.0, -0.5]);
    assert_eq!(part("entry.a").bounds.hi, [-1.5, 1.0, 0.5]);
    assert_eq!(meshes("entry.b"), [1]);
    assert_eq!(
        part("entry.c").triangles,
        24,
        "a part includes the children of its node"
    );
    assert_eq!(meshes("entry.c"), [0, 1]);
    assert_eq!(part("entry.c").bounds.hi[1], 2.0);
    assert_eq!(part("root").triangles, 48);
    assert!(asset.part("entry.z").is_none());
    for (mesh, range) in ["entry.a", "entry.b", "entry.c"]
        .into_iter()
        .flat_map(|name| part(name).pieces)
    {
        assert_eq!(range.start % 3, 0);
        assert!(range.end <= asset.meshes[mesh].indices.len());
    }
}

#[test]
fn a_part_draws_and_picks_only_itself() {
    let columns = [-2.0, -0.51, -0.49, 0.49, 0.51, 2.0];
    let model = resource(&boxes(&[]));
    for (nodes, triangles, top) in [
        (r#"Model("boxes")"#, 48, [Some(2.0); 6]),
        (
            r#"Model("boxes").part("entry.b")"#,
            12,
            [None, None, Some(1.0), Some(1.0), None, None],
        ),
        (
            r#"Model("boxes").part("entry.c")"#,
            24,
            [None, None, None, None, None, Some(2.0)],
        ),
        (r#"Model("boxes").part("entry.missing")"#, 0, [None; 6]),
        (
            r#"Model("boxes").part("entry.c").meshes(hide: ["wear.top"])"#,
            12,
            [None, None, None, None, None, Some(2.0)],
        ),
    ] {
        on_page("", nodes, |scene, session| {
            assert_eq!(
                show(scene, session, 0.0, &columns).triangles,
                0,
                "{nodes}: the model has not arrived"
            );
            scene.model_resource("boxes", Some(model.clone())).unwrap();
            let shown = show(scene, session, 0.0, &columns);
            assert_eq!(shown.triangles, triangles, "{nodes}");
            assert_eq!(shown.top, top, "{nodes}");
        });
    }
}

#[test]
fn a_changed_part_takes_the_place_of_the_old_one() {
    let nodes = r#"for i in range(6) key i { Model("boxes").part(i % 2 == shown ? "entry.a" : "entry.c").position([0, 0, i * -3]) }"#;
    on_page("state shown = 0", nodes, |scene, session| {
        scene
            .model_resource("boxes", Some(resource(&boxes(&[]))))
            .unwrap();
        let shown = show(scene, session, 0.0, &[-2.0, 2.0]);
        assert_eq!(
            (shown.triangles, shown.top),
            (3 * 12 + 3 * 24, vec![Some(1.0), None])
        );
        assert_eq!(
            shown.meshes, 3,
            "models with the same part share its pieces"
        );
        for (value, top) in [(1, [None, Some(2.0)]), (0, [Some(1.0), None])] {
            session
                .step(&[Event::Set(SlotId(0), Input::Int(value))])
                .unwrap();
            let shown = show(scene, session, 0.0, &[-2.0, 2.0]);
            assert_eq!(
                (shown.triangles, shown.top),
                (3 * 12 + 3 * 24, top.to_vec())
            );
        }
        session
            .step(&[Event::Set(SlotId(0), Input::Int(2))])
            .unwrap();
        let shown = show(scene, session, 0.0, &[-2.0, 2.0]);
        assert_eq!(
            (shown.triangles, shown.top),
            (6 * 24, vec![None, Some(2.0)])
        );
        scene.model_resource("boxes", None).unwrap();
        assert_eq!(show(scene, session, 0.0, &[]).triangles, 0);
    });
}

#[test]
fn an_animated_model_is_picked_where_it_is_drawn() {
    let play = r#"Model("boxes").play("lift", loop: false, time: 1).speed(0)"#;
    let model = resource(&lift());
    let padded = model.clip_bounds.unwrap().hi;
    assert!(
        padded[0] > 3.0 && padded[2] > 2.0,
        "culling covers every pose"
    );
    on_page("", play, |scene, session| {
        scene.model_resource("boxes", Some(model.clone())).unwrap();
        let shown = show(scene, session, 0.0, &[-2.0, 0.0, 3.0]);
        assert_eq!(
            shown.top,
            [None, Some(4.0), None],
            "the padding for other poses can't be picked"
        );
    });
    on_page(
        "",
        &format!(r#"{play}.part("entry.c")"#),
        |scene, session| {
            scene.model_resource("boxes", Some(model.clone())).unwrap();
            let shown = show(scene, session, 0.0, &[0.0, 2.0]);
            assert_eq!((shown.triangles, shown.top), (24, vec![None, Some(2.0)]));
        },
    );
}

#[test]
fn a_model_that_is_already_loaded_moves_from_the_first_frame() {
    let model = resource(&lift());
    for is_loaded in [false, true] {
        on_page(
            "",
            r#"Model("boxes").play("lift", time: 0.5)"#,
            |scene, session| {
                if !is_loaded {
                    assert!(!show(scene, session, 0.0, &[]).lively);
                }
                scene.model_resource("boxes", Some(model.clone())).unwrap();
                let first = show(scene, session, 0.0, &[0.0]);
                assert!(first.lively, "the page has to ask for the next frame");
                assert_eq!(first.top, [Some(2.5)], "the first picture has the pose");
            },
        );
    }
}

fn tops(state: &str, nodes: &str, columns: &[f32]) -> Vec<Option<f32>> {
    let mut top = vec![];
    on_page(state, nodes, |scene, session| {
        scene
            .model_resource("boxes", Some(resource(&lift())))
            .unwrap();
        top = show(scene, session, 0.0, columns).top;
    });
    top.into_iter()
        .map(|y| y.map(|y| (y * 100.0).round() / 100.0))
        .collect()
}

#[test]
fn a_node_follows_the_joint_it_is_attached_to() {
    let sword = "Mesh(.box).size(0.2).position([0, 0.5, 0])";
    let model = r#"Model("boxes")"#;
    let still = r#".part("entry.c").id("hero").position([1, 0, 0]).size(2)"#;
    let lifted = format!(r#"{still}.play("lift", loop: false, time: 1).speed(0)"#);
    let to = r#"attach(to: "hero", joint: "hand")"#;
    for (hero, top) in [(still, 3.2), (&lifted, 9.2)] {
        for nodes in [
            format!(r#"{model} {{ {sword}.attach("hand") }}{hero}"#),
            format!(
                r#"{model} {{ Group {{ {sword}.attach("hand") }}.position([0, 9, 0]) }}{hero}"#
            ),
            format!(r#"{model} {{ Group {{ {sword} }}.attach("hand") }}{hero}"#),
            format!("{model}{hero}\n{sword}.{to}"),
            format!("Group {{ {sword}.{to} }}.position([0, 9, 0])\n{model}{hero}"),
        ] {
            assert_eq!(tops("", &nodes, &[1.0]), [Some(top)], "{nodes}");
        }
    }
}

#[test]
fn a_node_follows_the_node_it_is_attached_to() {
    for (nodes, top) in [
        (
            r#"Mesh(.box).attach(to: "base")
            Group { }.id("base").position([1, 3, 0])"#,
            Some(3.5),
        ),
        (
            r#"Mesh(.box).attach(to: "second")
            Group { }.id("second").position([0, 1, 0]).attach(to: "base")
            Group { }.id("base").position([1, 3, 0])"#,
            Some(4.5),
        ),
        (
            r#"Mesh(.box).position([1, 1, 0]).attach(to: "missing")"#,
            Some(1.5),
        ),
        (
            r#"Mesh(.box).position([1, 1, 0]).attach("hand")"#,
            Some(1.5),
        ),
        (
            r#"Mesh(.box).position([1, 1, 0]).attach(to: "hero", joint: "missing")
            Model("boxes").part("entry.a").id("hero").position([0, 5, 0])"#,
            Some(1.5),
        ),
        (
            r#"Mesh(.box).id("a").position([1, 1, 0]).attach(to: "b")
            Group { }.id("b").position([0, 5, 0]).attach(to: "a")"#,
            Some(1.5),
        ),
        (
            r#"Group { Mesh(.box).id("inner") }.position([1, 1, 0]).attach(to: "inner")"#,
            Some(1.5),
        ),
    ] {
        assert_eq!(tops("", nodes, &[1.0]), [top], "{nodes}");
    }
}

#[test]
fn an_attachment_can_change_and_end() {
    let nodes = r#"Group { }.id("low").position([0, 1, 0])
        Group { }.id("high").position([0, 4, 0])
        Mesh(.box).attach(to: to)
        if to == "low" { Mesh(.box).position([3, 0, 0]).attach(to: "low") }"#;
    on_page(r#"state to = "low""#, nodes, |scene, session| {
        for (to, top) in [
            ("low", [Some(1.5), Some(1.5)]),
            ("high", [Some(4.5), None]),
            ("", [Some(0.5), None]),
        ] {
            session
                .step(&[Event::Set(SlotId(0), Input::Text(to))])
                .unwrap();
            assert_eq!(show(scene, session, 0.0, &[0.0, 3.0]).top, top, "{to}");
        }
    });
}

#[test]
fn a_page_is_told_a_joint_of_a_model_that_is_not_drawn_yet() {
    let state = r#"state id = "hero"
        state joint = "hand""#;
    let nodes = r#"Model("boxes").play("lift", time: 0.5).speed(0).id("hero")"#;
    for (clip, height) in [(boxes(&[]), 1.0), (lift(), 2.5)] {
        on_page(state, nodes, |scene, session| {
            show(scene, session, 0.0, &[]);
            scene
                .model_resource("boxes", Some(resource(&clip)))
                .unwrap();
            let args = &session.state()[..2];
            let told = scene.world_query(session.values(), "g3d.jointPosition", args);
            assert_eq!(told, Some(GameAnswer::Point([0.0, height, 0.0])));
        });
    }
}

#[test]
fn another_part_goes_on_in_the_clip() {
    let nodes = r#"Model("boxes").part(part).id("hero").play("lift", loop: false)
        Mesh(.box).size(0.2).attach(to: "hero", joint: "hand")"#;
    on_page(r#"state part = "entry.b""#, nodes, |scene, session| {
        scene
            .model_resource("boxes", Some(resource(&lift())))
            .unwrap();
        let mut top = None;
        for _ in 0..5 {
            top = show(scene, session, 0.1, &[0.0]).top[0];
        }
        assert!((top.unwrap() - 2.6).abs() < 1e-3, "{top:?}");
        for part in ["entry.c", "entry.b"] {
            session
                .step(&[Event::Set(SlotId(0), Input::Text(part))])
                .unwrap();
            assert_eq!(show(scene, session, 0.0, &[0.0]).top[0], top, "{part}");
        }
    });
}

#[test]
fn a_body_takes_the_place_it_is_attached_to() {
    let nodes = r#"Group { }.id("shelf").position([0, 2, 0])
        Mesh(.box).size([4, 0.2, 4]).attach(to: "shelf").body3d(.static)
        Mesh(.sphere).size(1).position([0, 4, 0]).body3d(.dynamic)"#;
    on_page("", nodes, |scene, session| {
        let mut top = None;
        for _ in 0..120 {
            top = show(scene, session, 1.0 / 60.0, &[0.0]).top[0];
        }
        let top = top.unwrap();
        assert!(
            (top - 3.1).abs() < 0.05,
            "the ball lies on the shelf: {top}"
        );
    });

    let nodes = r#"Group { }.id("shelf").position([0, 2, 0])
        Mesh(.box).attach(to: "shelf").body3d(.dynamic, mass: mass)"#;
    on_page("state mass = 1", nodes, |scene, session| {
        for _ in 0..20 {
            show(scene, session, 1.0 / 60.0, &[]);
        }
        session
            .step(&[Event::Set(SlotId(0), Input::Int(2))])
            .unwrap();
        let top = show(scene, session, 0.0, &[0.0]).top[0].unwrap();
        assert!(
            (top - 2.5).abs() < 0.05,
            "a new body starts on the shelf: {top}"
        );
    });
}

#[test]
fn a_body_that_nothing_pushes_moves_with_its_joint() {
    for kind in [".static", ".kinematic"] {
        let nodes = format!(
            r#"Model("boxes").play("lift", loop: false).speed(0.5).id("hero")
            Mesh(.box).size([4, 0.2, 4]).position([5, 0, 0]).attach(to: "hero", joint: "hand").body3d({kind})
            Mesh(.sphere).size(1).position([5, 1.6, 0]).body3d(.dynamic)"#
        );
        on_page("", &nodes, |scene, session| {
            scene.model_resource("boxes", Some(resource(&lift()))).unwrap();
            let mut top = None;
            for _ in 0..180 {
                top = show(scene, session, 1.0 / 60.0, &[5.0]).top[0];
            }
            let top = top.unwrap();
            assert!((top - 5.1).abs() < 0.05, "{kind}: the ball rode up on the hand: {top}");
        });
    }
}

#[test]
fn a_moving_body_turns_with_the_group_that_holds_it() {
    let nodes = r#"Group { Mesh(.box).size([4, 0.2, 1]).body3d(.kinematic) }.rotation([0, turn, 0])
        Mesh(.sphere).size(1).position([1.5, 0.6, 0]).body3d(.dynamic)"#;
    on_page("state turn = 0", nodes, |scene, session| {
        for _ in 0..30 {
            show(scene, session, 1.0 / 60.0, &[]);
        }
        let ball = |shown: Shown| shown.places[1][1];
        let rested = ball(show(scene, session, 1.0 / 60.0, &[]));
        assert!((rested - 0.6).abs() < 0.05, "{rested}");
        session.step(&[Event::Set(SlotId(0), Input::Int(90))]).unwrap();
        for _ in 0..60 {
            show(scene, session, 1.0 / 60.0, &[]);
        }
        let fallen = ball(show(scene, session, 1.0 / 60.0, &[]));
        assert!(fallen < -1.0, "the plate turned away from under the ball: {fallen}");
    });
}

#[test]
fn a_body_that_the_page_places_stays_there_while_its_node_rests() {
    let state = r#"state id = "floor"
        state x = 0
        state y = 3
        state z = 0"#;
    let nodes = r#"Mesh(.box).size([4, 0.2, 4]).body3d(.static).id("floor")
        Mesh(.sphere).size(1).position([0, 5, 0]).body3d(.dynamic)"#;
    on_page(state, nodes, |scene, session| {
        show(scene, session, 1.0 / 60.0, &[]);
        let state = session.state().to_vec();
        assert!(scene.world_action(session.values(), "g3d.place", &state[..4]));
        let mut top = None;
        for _ in 0..180 {
            top = show(scene, session, 1.0 / 60.0, &[0.0]).top[0];
        }
        let top = top.unwrap();
        assert!((top - 4.1).abs() < 0.05, "the ball lies where the floor was placed: {top}");
    });
}

#[test]
fn a_model_that_was_a_part_is_picked_in_its_pose_on_pause() {
    let nodes = r#"Model("boxes").part(part).play("lift", loop: false, time: 1).speed(0)"#;
    on_page(r#"state part = "entry.c""#, nodes, |scene, session| {
        scene
            .model_resource("boxes", Some(resource(&lift())))
            .unwrap();
        assert_eq!(show(scene, session, 0.0, &[0.0]).top, [None]);
        session
            .step(&[Event::Set(SlotId(0), Input::Text(""))])
            .unwrap();
        assert_eq!(show(scene, session, 0.0, &[0.0]).top, [Some(4.0)]);
    });
}

#[test]
fn a_ball_on_a_plate_that_has_turned_falls_asleep() {
    let nodes = r#"Group { Mesh(.box).size([4, 0.2, 4]).body3d(.kinematic) }.rotation([0, turn, 0])
        Mesh(.sphere).size(1).position([0, 0.6, 0]).body3d(.dynamic)"#;
    for turn in [29, 120] {
        on_page("state turn = 0", nodes, |scene, session| {
            show(scene, session, 1.0 / 60.0, &[]);
            session
                .step(&[Event::Set(SlotId(0), Input::Int(turn))])
                .unwrap();
            let last = (0..180)
                .map(|_| show(scene, session, 1.0 / 60.0, &[]).lively)
                .last();
            assert_eq!(last, Some(false), "{turn}");
        });
    }
}

fn body(scene: &mut DocumentScene, session: &Session<'_>) -> BodyState {
    match scene.world_query(session.values(), "g3d.body", &session.state()[..1]) {
        Some(GameAnswer::Body(body)) => body,
        _ => panic!("the page has no such body"),
    }
}

#[test]
fn a_body_that_sways_in_the_wind_lets_its_neighbour_sleep() {
    let plate = "Mesh(.box).size([4, 0.2, 4]).body3d(.static)";
    for plate in [
        format!("{plate}.sway(wind: true)"),
        format!("Group {{ {plate} }}.sway(wind: true)"),
        format!("Group {{ {plate} }}.move([0, 0.1, 0])"),
    ] {
        let nodes = format!(
            r#"{plate}
            Mesh(.sphere).size(1).position([0, 0.6, 0]).body3d(.dynamic).id("ball")"#
        );
        on_page(r#"state id = "ball""#, &nodes, |scene, session| {
            for _ in 0..180 {
                show(scene, session, 1.0 / 60.0, &[]);
            }
            assert!(!body(scene, session).awake, "{plate}");
        });
    }
}

#[test]
fn a_moving_terrain_takes_its_body_along_and_a_static_mesh_does_not() {
    for (node, moved) in [
        ("Terrain(size: [4, 4], height: .flat(1)).body3d()", 0.1),
        ("Mesh(.box).body3d(.static)", 0.0),
    ] {
        let nodes = format!(
            r#"if on {{ Group {{ {node}.move([1, 0, 0]).id("floor") }}.position([0, up, 0]) }}"#
        );
        let state = r#"state id = "floor"
            state on = false
            state up = 0"#;
        on_page(state, &nodes, |scene, session| {
            show(scene, session, 0.1, &[]);
            session
                .step(&[Event::Set(SlotId(1), Input::Bool(true))])
                .unwrap();
            show(scene, session, 0.0, &[]);
            let start = body(scene, session).position[0];
            assert!((start - 0.1).abs() < 1e-3, "{node} starts where it is drawn: {start}");
            show(scene, session, 0.1, &[]);
            let end = body(scene, session).position[0];
            assert!((end - start - moved).abs() < 1e-3, "{node}: {start} {end}");
            session.step(&[Event::Set(SlotId(2), Input::Int(2))]).unwrap();
            show(scene, session, 0.1, &[]);
            let lifted = body(scene, session).position;
            assert!((lifted[0] - 0.3).abs() < 1e-3 && lifted[1] > 1.9, "{node}: {lifted:?}");
        });
    }
}

#[test]
fn a_question_after_a_command_changes_neither_the_next_frame_nor_a_turning_body() {
    let state = r#"state id = "blade"
        state low = "hero"
        state early = 0.2
        state high = "hero"
        state late = 0.7"#;
    let nodes = r#"Group {
            Model("boxes").play("lift").speed(0).id("hero")
            Mesh(.box).size([4, 0.2, 4]).position([9, 0, 0])
            Group { Mesh(.box).attach(to: "hero", joint: "hand").spin([0, 90, 0]).body3d(.kinematic).id("blade") }
        }"#;
    let [quiet, asked] = [false, true].map(|asks| {
        let mut seen = None;
        on_page(state, nodes, |scene, session| {
            scene
                .model_resource("boxes", Some(resource(&lift())))
                .unwrap();
            show(scene, session, 0.0, &[]);
            let state = session.state().to_vec();
            let command = |scene: &mut DocumentScene, frame: usize| {
                let time = &state[1 + frame % 2 * 2..][..2];
                assert!(scene.world_action(session.values(), "g3d.setTime", time));
                if asks {
                    scene.world_query(session.values(), "g3d.position", &state[..1]);
                }
            };
            for frame in 0..30 {
                command(scene, frame);
                show(scene, session, 1.0 / 60.0, &[]);
            }
            command(scene, 30);
            if asks {
                scene.driver.scene.step_physics();
                let spin = body(scene, session).spin[1];
                assert!(spin.abs() < 0.1, "the blade keeps its turn: {spin}");
            }
            seen = Some(show(scene, session, 0.0, &[]).changed);
        });
        seen.unwrap()
    });
    assert_eq!(asked, quiet);
}

#[test]
fn a_box_that_broke_before_a_question_is_not_drawn_after_it() {
    let state = r#"state id = "hero"
        state time = 0.5
        state orb = "orb""#;
    let nodes = r#"Model("boxes").play("lift").speed(0).id("hero")
        Mesh(.box).size(0.5).attach(to: "hero", joint: "hand").id("orb")
        Mesh(.box).size([4, 0.2, 4]).position([5, 0, 0]).body3d(.static)
        Mesh(.sphere).size(1).position([5, 0.7, 0]).body3d(.breakable, breakImpulse: 0.01)"#;
    on_page(state, nodes, |scene, session| {
        scene
            .model_resource("boxes", Some(resource(&lift())))
            .unwrap();
        let ball = |shown: &Shown| {
            shown
                .places
                .iter()
                .any(|place| place[0] == 5.0 && place[1] > 0.3)
        };
        assert!(ball(&show(scene, session, 0.0, &[])));
        let state = session.state().to_vec();
        for _ in 0..30 {
            scene.driver.scene.step_physics();
        }
        assert!(scene.world_action(session.values(), "g3d.setTime", &state[..2]));
        scene.world_query(session.values(), "g3d.position", &state[2..]);
        assert!(!ball(&show(scene, session, 0.0, &[])));
    });
}

fn face(skinned: bool) -> Vec<u8> {
    const SIDE: u32 = 12;
    let count = (SIDE + 1) * (SIDE + 1);
    let (mut places, mut moves, mut turns) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..count {
        let [u, v] = [i % (SIDE + 1), i / (SIDE + 1)].map(|k| k as f32 / SIDE as f32 * 2.0 - 1.0);
        let [(a, b), (c, d)] = [u, v].map(|x| (x * std::f32::consts::FRAC_PI_2).sin_cos());
        places.extend([u, v, 0.0]);
        moves.extend([0.0, 0.0, b * d]);
        turns.extend([a * d * std::f32::consts::FRAC_PI_2, b * c * std::f32::consts::FRAC_PI_2, 0.0]);
    }
    let mut out = Vec::new();
    words(&mut out, [0x334d_4754, 3, 0, 0, 1, u32::from(skinned), 0, 0]);
    words(&mut out, [count, SIDE * SIDE * 2, if skinned { 69 } else { 65 }, u32::MAX]);
    floats(&mut out, &places);
    floats(&mut out, &[0.0, 0.0, 1.0].repeat(count as usize));
    if skinned {
        out.extend(vec![0; count as usize * 8]);
        floats(&mut out, &[1.0, 0.0, 0.0, 0.0].repeat(count as usize));
    }
    words(&mut out, [1, 0, 3]);
    floats(&mut out, &moves);
    floats(&mut out, &turns);
    words(&mut out, (0..SIDE * SIDE).flat_map(|i| {
        let a = i / SIDE * (SIDE + 1) + i % SIDE;
        let b = a + SIDE + 1;
        [a, a + 1, b + 1, a, b + 1, b]
    }));
    if skinned {
        name(&mut out, "root");
        words(&mut out, [u32::MAX]);
        floats(&mut out, &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
        floats(&mut out, loom_scene_3d::IDENTITY.as_flattened());
    }
    words(&mut out, [1]);
    name(&mut out, "breathe");
    floats(&mut out, &[1.0]);
    words(&mut out, [1, 0, 2]);
    floats(&mut out, &[0.0, 1.0, 0.0, 1.0]);
    out
}

#[test]
fn a_morphed_model_bends_with_its_shadow_in_both_kinds_of_scene() {
    let sun = "Light(.directional, intensity: 0.8, direction: [1, -0.5, 0])";
    let lamp = "Light(.point, intensity: 6).position([-4, 2, 0])";
    let mut still = Vec::new();
    for (skinned, linear) in [(false, false), (true, false), (false, true), (true, true)] {
        let model = resource(&face(skinned));
        let view = format!(
            "camera: .ortho(size: 5, position: [0, 6, 0.01], target: [0, 0, 0]), shadows: {}, linear: {linear}",
            !linear
        );
        let [flat, bent] = [0, 1].map(|time| {
            let nodes = format!(
                r##"Light(.ambient, intensity: 0.3); {}
                Model("face").position([-1, 0, 0]).rotation([-90, 0, 0]).play("breathe", loop: false, time: {time}).speed(0)
                Mesh(.box).size([5, 0.2, 5]).position([0, -0.4, 0]).material(.lambert("#90a0b0"))"##,
                if linear { lamp } else { sun }
            );
            let mut shown = [0; 4];
            in_view(&view, "", &nodes, |scene, session| {
                scene.model_resource("face", Some(model.clone())).unwrap();
                let root = DocumentScene::containers(session, 0, None, 1)[0];
                let frame = scene.frame_session(session, 1, root, 0.0, [100.0; 2], &mut NoPhysics, &mut Rest).unwrap();
                let mut renderer = loom_raster_3d::Renderer::default();
                let pixels = renderer.draw(frame.picture, 100, 100).unwrap().pixels;
                shown = [20, 40, 72, 95].map(|x| i32::from(pixels[(50 * 100 + x) * 4]));
            });
            shown
        });
        assert_eq!(bent[3], flat[3]);
        let is_bent = bent[0] > flat[0] + 20 && bent[1] + 20 < flat[1];
        if !is_bent || (bent[2] + 20 < flat[2]) == linear {
            still.push((skinned, linear, flat, bent));
        }
    }
    assert!(still.is_empty(), "{still:?}");
}

#[test]
fn a_face_keeps_its_vertices_until_its_weights_change() {
    let nodes = r#"Model("face").play("breathe", loop: false).speed(0).time(at)"#;
    on_page("state at = 0.0", nodes, |scene, session| {
        scene.model_resource("face", Some(resource(&face(false)))).unwrap();
        let mut shown = |at| {
            session.step(&[Event::Set(SlotId(0), Input::Double(at))]).unwrap();
            let root = DocumentScene::containers(session, 0, None, 1)[0];
            let frame = scene.frame_session(session, 1, root, 0.0, [100.0; 2], &mut NoPhysics, &mut Rest).unwrap();
            let vertices = frame.picture.instances[0].mesh.vertices();
            (vertices.as_ptr(), vertices.iter().map(|v| v.position[2]).fold(0.0, f32::max))
        };
        let rest = shown(0.0);
        let half = shown(0.5);
        assert_eq!([rest.1, half.1], [0.0, 0.5]);
        assert_eq!(shown(0.5), half);
        assert_eq!(shown(1.0).1, 1.0);
        assert_eq!(shown(0.0), rest);
    });
}

#[test]
fn a_step_tells_at_most_sixteen_markers_in_either_direction() {
    let mut player = resource(&lift()).animation.clone().unwrap().player();
    player.configure(&Play {
        clip: "lift".into(),
        events: (0..20).map(|i| (String::new(), 0.5, i.to_string())).collect(),
        looped: true,
        layers: vec![],
        blend: 0.0,
        speed: None,
        start: Some(0.4),
        rate: None,
        time: None,
        stopped: false,
    });
    let told: Vec<_> = (0..16).map(|i| (i.to_string(), "lift".to_owned())).collect();
    for speed in [1.0, -1.0] {
        assert!(player.command(ModelCommand::Speed(speed)));
        player.advance(0.2);
        assert_eq!(player.take_events(), told, "{speed}");
    }
}

#[test]
fn a_custom_marker_at_the_end_of_a_wrapped_step_is_told_once() {
    let mut player = resource(&lift()).animation.clone().unwrap().player();
    let play = |start| Play {
        clip: "lift".into(),
        events: vec![(String::new(), 0.125, "step".into())],
        looped: true,
        layers: vec![],
        blend: 0.0,
        speed: None,
        start: Some(start),
        rate: None,
        time: None,
        stopped: false,
    };
    for start in [0.0, 0.875] {
        player.configure(&play(start));
        player.advance(0.25);
        assert_eq!(player.take_events(), [("step".to_owned(), "lift".to_owned())], "{start}");
    }
}

#[test]
fn a_hidden_mesh_of_a_model_is_not_hit() {
    let nodes = r#"Model("boxes").meshes(hide: hide)"#;
    on_page("state hide = []", nodes, |scene, session| {
        scene.model_resource("boxes", Some(resource(&boxes(&[])))).unwrap();
        for (hide, top) in [
            (&[][..], [Some(2.0); 3]),
            (&["body.*"], [None, Some(2.0), Some(2.0)]),
            (&["*"], [None; 3]),
            (&[], [Some(2.0); 3]),
        ] {
            let names: Vec<_> = hide.iter().map(|name| Input::Text(name)).collect();
            session.step(&[Event::Set(SlotId(0), Input::List(&names))]).unwrap();
            assert_eq!(show(scene, session, 0.0, &[-2.0, 0.0, 2.0]).top, top, "{hide:?}");
        }
    });
}

#[test]
fn meshes_hide_and_come_back_by_their_names() {
    let nodes = r#"Model("boxes").meshes(hide: hide, show: ["wear.top"])"#;
    on_page("state hide = []", nodes, |scene, session| {
        scene
            .model_resource("boxes", Some(resource(&boxes(&[]))))
            .unwrap();
        for (hide, triangles) in [
            (&["body.*"][..], 24),
            (&[], 48),
            (&["Body.Skin"], 24),
            (&["body.s*", "skin", "wear.*"], 48),
            (&["*"], 24),
        ] {
            let names: Vec<_> = hide.iter().map(|name| Input::Text(name)).collect();
            session
                .step(&[Event::Set(SlotId(0), Input::List(&names))])
                .unwrap();
            assert_eq!(
                show(scene, session, 0.0, &[]).triangles,
                triangles,
                "{hide:?}"
            );
        }
    });
}

#[test]
fn two_actors_keep_distinct_hand_poses_and_rays_hit_the_nearest_box() {
    let state = r#"state still = "still"
state joint = "rightHand"
state moving = "moving"
state other = "rightHand""#;
    let nodes = r#"Model("actors").id("still")
Model("actors").play("jump", loop: false).position([3, 0, 0]).id("moving")
Mesh(.box).position([0, 0, 2]).id("near")
Mesh(.box).position([0, 0, -2]).id("far")"#;
    on_page(state, nodes, |scene, session| {
        let model = resource(&loom_scene_3d::demo_model(false));
        scene.model_resource("actors", Some(model)).unwrap();
        show(scene, session, 0., &[]);
        for _ in 0..15 {
            show(scene, session, 1. / 60., &[]);
        }
        let mut hand = |i| {
            let args = &session.state()[i..i + 2];
            let Some(GameAnswer::Point(p)) =
                scene.world_query(session.values(), "g3d.jointPosition", args)
            else {
                panic!()
            };
            assert!(p.iter().all(|n| n.is_finite()));
            p
        };
        let (still, moving) = (hand(0), hand(2));
        assert!(
            moving[0] > still[0] + 2. && moving[1] > still[1],
            "{still:?} {moving:?}"
        );
        let snapshot = scene.driver.scene.snapshot();
        for sign in [1., -1.] {
            let (id, point) = snapshot
                .pick([0., 0., 6. * sign], [0., 0., -sign], |_| true)
                .unwrap();
            assert_eq!(snapshot.get(id).unwrap().world[3][2], 2. * sign);
            assert!((point[2] - 2.5 * sign).abs() < 1e-5);
        }
        assert!(
            snapshot
                .pick([0., 100., 6.], [0., 0., -1.], |_| true)
                .is_none()
        );
    });
}
