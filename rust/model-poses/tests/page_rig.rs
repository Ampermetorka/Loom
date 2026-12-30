#![forbid(unsafe_code)]

mod page;

use loom_runtime::{
    host::SceneEvent,
    model::{SlotId, Value},
    session::{Event, Input, Session},
};
use loom_scene_3d::{
    DocumentScene, Frame, GameAnswer, Matrix, NoPhysics, Rest, RigSpec, demo_model,
};
use page::{on_page, on_scene, resource};

type Point = [f32; 3];

const FRAME: f64 = 1.0 / 60.0;
const WALK: usize = 54;
const ANKLE: f32 = 0.08;
const FLOOR: &str = "Mesh(.box).size([10, 0.2, 10]).position([0, -0.1, 0])";
const SCARF: [&str; 5] = ["scarf_1", "scarf_2", "scarf_3", "scarf_4", "scarf_5"];
const CHAIN: &str = r#"["scarf_1", "scarf_2", "scarf_3", "scarf_4", "scarf_5"]"#;

struct Actor<'a, 'b> {
    scene: &'a mut DocumentScene,
    session: &'a mut Session<'b>,
}

impl Actor<'_, '_> {
    fn frame(&mut self, dt: f64) -> Frame<'_> {
        let root = DocumentScene::containers(self.session, 0, None, 1)[0];
        self.scene
            .frame_session(
                self.session,
                1,
                root,
                dt,
                [320.0, 200.0],
                &mut NoPhysics,
                &mut Rest,
            )
            .unwrap()
    }

    fn joints(&mut self, dt: f64) -> Vec<Matrix> {
        let frame = self.frame(dt);
        let markers = frame
            .picture
            .instances
            .iter()
            .map(|instance| instance.transform);
        let markers: Vec<_> = markers
            .filter(|m| length([m[0][0], m[0][1], m[0][2]]) < 0.002)
            .collect();
        assert!(markers.iter().flatten().flatten().all(|v| v.is_finite()));
        markers
    }

    fn places(&mut self, dt: f64) -> Vec<Point> {
        self.joints(dt).iter().map(place).collect()
    }

    fn is_lively(&mut self) -> bool {
        self.frame(FRAME).lively
    }

    fn set(&mut self, input: Input<'_>) {
        self.session.step(&[Event::Set(SlotId(0), input)]).unwrap();
    }
}

fn act<R>(
    state: &str,
    nodes: &str,
    joints: &[&str],
    work: impl FnOnce(&mut Actor<'_, '_>) -> R,
) -> R {
    let markers = joints
        .iter()
        .map(|joint| format!("Mesh(.box).size(0.001).attach(to: \"hero\", joint: \"{joint}\")\n"));
    let nodes = format!("{nodes}.id(\"hero\")\n{}", markers.collect::<String>());
    let mut result = None;
    on_page(state, &nodes, |scene, session| {
        scene
            .model_resource("rig.glb", Some(resource(&demo_model(true))))
            .unwrap();
        result = Some(work(&mut Actor { scene, session }));
    });
    result.unwrap()
}

fn still(nodes: &str, joints: &[&str]) -> Vec<Matrix> {
    act("", nodes, joints, |actor| actor.joints(0.0))
}

fn place(m: &Matrix) -> Point {
    [m[3][0], m[3][1], m[3][2]]
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn length(v: Point) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

fn forward(m: &Matrix) -> Point {
    let v = [m[2][0], m[2][1], m[2][2]];
    v.map(|x| x / length(v))
}

fn yaw(m: &Matrix) -> f32 {
    let [x, _, z] = forward(m);
    x.atan2(z).to_degrees()
}

#[track_caller]
fn near(a: f32, b: f32, tolerance: f32, what: &str) {
    assert!(
        (a - b).abs() <= tolerance,
        "{what}: {a} is not within {tolerance} of {b}"
    );
}

#[test]
fn each_foot_stands_on_the_ground_under_it() {
    let nodes = format!(
        r#"{FLOOR}
        Mesh(.box).size([0.5, 0.2, 1]).position([0.25, 0.1, 0])
        Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"])"#
    );
    let places: Vec<_> = still(&nodes, &["foot_L", "foot_R", "shin_L", "thigh_L"])
        .iter()
        .map(place)
        .collect();
    let [left, right, knee, hip] = places[..] else {
        panic!("{places:?}")
    };
    near(
        left[1],
        0.2 + ANKLE,
        0.01,
        "the left foot stands on the step",
    );
    near(right[1], ANKLE, 0.01, "the right foot stays on the floor");
    near(left[0], 0.1, 0.02, "the left foot stays at its side");
    assert!(knee[2] > 0.02, "the raised leg bends its knee forwards");
    near(
        length(sub(knee, hip)),
        length([0.0, 0.42, 0.01]),
        1e-3,
        "the thigh keeps its length",
    );
    near(
        length(sub(left, knee)),
        length([0.0, 0.42, 0.01]),
        1e-3,
        "the shin keeps its length",
    );
}

#[test]
fn a_page_is_told_the_place_of_a_joint_that_is_drawn() {
    let state = "state hero = \"hero\"\nstate foot = \"foot_L\"";
    let nodes = format!(
        r#"{FLOOR}
        Mesh(.box).size([0.5, 0.2, 1]).position([0.25, 0.1, 0])
        Model("rig.glb").play("idle").speed(0).footIK(["foot_L"])"#
    );
    act(state, &nodes, &["foot_L"], |actor| {
        let drawn = actor.places(0.0)[0];
        let (values, args) = (actor.session.values(), &actor.session.state()[..2]);
        let answer = actor.scene.world_query(values, "g3d.jointPosition", args);
        let Some(GameAnswer::Point(told)) = answer else {
            panic!("the page gets no place")
        };
        near(
            length(sub(told.map(|v| v as f32), drawn)),
            0.0,
            1e-3,
            "told",
        );
    });
}

#[test]
fn a_part_takes_the_colors_of_its_materials() {
    let nodes = r##"Model("rig.glb").part("head").materialColors(["*": "#102030"])"##;
    act("", nodes, &[], |actor| {
        let frame = actor.frame(0.0);
        let parts = &frame.picture.instances;
        assert!(!parts.is_empty(), "the head is drawn");
        for part in parts {
            assert_eq!(part.color.to_le_bytes(), [16, 32, 48, 255]);
        }
    });
}

#[test]
fn a_body_starts_at_a_joint_of_a_model_with_a_rig() {
    let nodes = r#"Mesh(.box).size(0.001).attach(to: "hero", joint: "head").body3d(.dynamic)
        Model("rig.glb").play("idle").speed(0).footIK(["foot_L"])"#;
    let places = still(nodes, &["head"]);
    let [body, head] = places[..] else {
        panic!("{places:?}")
    };
    assert!(place(&head)[1] > 1.0, "the head is above the ground");
    near(length(sub(place(&body), place(&head))), 0.0, 1e-3, "body");
}

#[test]
fn the_hips_follow_lower_ground_and_a_high_step_is_limited() {
    let low = still(
        r#"Mesh(.box).size([10, 0.2, 10]).position([0, -0.25, 0])
        Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"])"#,
        &["foot_L", "hips"],
    );
    near(
        place(&low[0])[1],
        ANKLE - 0.15,
        0.01,
        "the foot reaches the lower ground",
    );
    near(
        place(&low[1])[1],
        0.95 - 0.03 - 0.15,
        0.02,
        "the hips follow it",
    );
    let high = format!(
        r#"{FLOOR}
        Mesh(.box).size([0.5, 2, 1]).position([0.25, 0, 0])
        Model("rig.glb").play("idle").speed(0).footIK(feet: ["foot_L", "foot_R"], maxStep: 0.3)"#
    );
    assert!(
        place(&still(&high, &["foot_L"])[0])[1] <= 0.3 + ANKLE + 0.01,
        "a step above maxStep is limited"
    );
}

#[test]
fn a_foot_leans_with_a_slope_and_finds_terrain() {
    let slope = still(
        r#"Mesh(.box).size([4, 0.2, 4]).position([0, -0.1, 0]).rotation([-15, 0, 0])
        Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"])"#,
        &["foot_L"],
    );
    near(
        forward(&slope[0])[1].asin().to_degrees(),
        15.0,
        3.0,
        "the foot has the pitch of the slope",
    );
    for (terrain, height) in [
        ("Terrain(height: .flat(0.2), size: [8, 8])", 0.2),
        (
            "Terrain(height: .flat(0.1), size: [8, 8]).position([0, 0.05, 0])",
            0.15,
        ),
    ] {
        let feet = still(
            &format!(
                r#"{terrain}
            Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"])"#
            ),
            &["foot_L", "foot_R"],
        );
        for foot in &feet {
            near(place(foot)[1], height + ANKLE, 0.01, terrain);
        }
    }
}

#[test]
fn feet_ignore_what_is_not_ground() {
    for other in [
        r#"Mesh(.box).size([0.2, 0.2, 1]).position([0.1, 0.1, 0])"#,
        r#"Mesh(.box).size([1, 0.2, 1]).position([0.1, 0.1, 0]).move([0, 0, 0.001])"#,
        r#"Mesh(.box).size([1, 0.2, 1]).position([0.1, 0.1, 0]).visible(false)"#,
    ] {
        let nodes = format!(
            "{FLOOR}\n{other}\nModel(\"rig.glb\").play(\"idle\").speed(0).footIK([\"foot_L\", \"foot_R\"])"
        );
        near(place(&still(&nodes, &["foot_L"])[0])[1], ANKLE, 0.01, other);
    }
    let own = format!(
        r#"{FLOOR}
        Model("rig.glb") {{ Mesh(.box).size([1, 0.2, 1]).position([0.1, 0.1, 0]) }}.play("idle").speed(0).footIK(["foot_L", "foot_R"])"#
    );
    near(
        place(&still(&own, &["foot_L"])[0])[1],
        ANKLE,
        0.01,
        "a child of the model",
    );
}

#[test]
fn the_head_turns_to_its_target_within_limits() {
    let head = |look: &str| {
        still(
            &format!(r#"Model("rig.glb").play("idle").speed(0).lookAt({look}, smoothing: 0)"#),
            &["head"],
        )[0]
    };
    let joints = r#"joints: ["head", "neck", "spine_3"]"#;
    near(
        yaw(&head(&format!("target: [1.73, 1.65, 3], {joints}"))),
        30.0,
        2.0,
        "a target to the left",
    );
    near(
        yaw(&head(&format!("target: [5, 1.65, 0.01], {joints}"))),
        70.0,
        2.0,
        "a target past the limit",
    );
    near(
        yaw(&head(&format!("target: [0.3, 1.65, -5], {joints}"))),
        0.0,
        5.0,
        "a target behind",
    );
    let up = forward(&head(
        r#"target: [0, 4, 2], joints: ["head", "neck"], limits: [60, 20]"#,
    ));
    near(
        up[1].asin().to_degrees(),
        20.0,
        2.0,
        "the pitch stops at its limit",
    );
}

#[test]
fn the_head_eases_towards_a_node_that_moves() {
    let nodes = r#"Mesh(.sphere).size(0.2).position([x, 1.6, 3]).id("ball")
        Model("rig.glb").play("idle").speed(0).lookAt(target: "ball", smoothing: 0.2)"#;
    act("state x = 0.0", nodes, &["head"], |actor| {
        near(
            yaw(&actor.joints(FRAME)[0]),
            0.0,
            1.0,
            "the first look is at the target",
        );
        actor.set(Input::Double(3.0));
        let turns: Vec<_> = (0..60).map(|_| yaw(&actor.joints(FRAME)[0])).collect();
        assert!(turns.is_sorted_by(|a, b| *b >= a - 1e-2), "{turns:?}");
        assert!(turns[0] < 10.0, "the head starts slowly: {}", turns[0]);
        near(turns[59], 45.0, 4.0, "the head arrives");
    });
}

#[test]
fn a_spring_chain_keeps_its_lengths_and_repeats_itself() {
    let run = |steps: &[f64]| {
        let nodes = format!(
            r#"Model("rig.glb").position([x, 0, 0]).play("idle").springBones({CHAIN}, stiffness: 0.5, damping: 0.15, wind: [4, 0, 1])"#
        );
        act("state x = 0.0", &nodes, &SCARF, |actor| {
            let mut x = 0.0;
            let mut last = vec![];
            for (i, dt) in steps.iter().enumerate() {
                x += if i % 90 < 45 { 3.0 * dt } else { -3.0 * dt };
                actor.set(Input::Double(x));
                last = actor.places(*dt);
                for pair in last.windows(2) {
                    near(length(sub(pair[1], pair[0])), 0.12, 0.02, "a link");
                }
                assert!(length(sub(last[4], last[0])) < 0.5);
            }
            last
        })
    };
    let mixed: Vec<_> = (0..400)
        .map(|i| 1.0 / [30.0, 60.0, 120.0, 144.0][i % 4])
        .collect();
    assert_eq!(run(&mixed), run(&mixed));
    run(&[1.0 / 20.0; 200]);
}

#[test]
fn a_scarf_trails_behind_a_run() {
    let nodes =
        format!(r#"Model("rig.glb").position([0, 0, z]).play("idle").springBones({CHAIN})"#);
    act("state z = 0.0", &nodes, &SCARF, |actor| {
        let lag = |scarf: Vec<Point>| scarf[4][2] - scarf[0][2];
        let rest = lag(actor.places(FRAME));
        let mut moving = rest;
        for i in 1..=20 {
            actor.set(Input::Double(f64::from(i) * 0.05));
            moving = lag(actor.places(FRAME));
        }
        assert!(moving < rest - 0.02, "{moving} is not behind {rest}");
    });
}

#[test]
fn a_change_of_one_chain_goes_on_from_where_it_hangs() {
    let nodes = r#"Model("rig.glb").play("idle").speed(0)
        .springBones(["missing_1", "missing_2"], stiffness: 0.9)
        .springBones(["scarf_1", "scarf_2", "scarf_3"], stiffness: soft, wind: [9, 0, 0])"#;
    let run = |stiffness| {
        act("state soft = 0.2", nodes, &["scarf_3"], |actor| {
            (0..120).for_each(|_| _ = actor.joints(FRAME));
            actor.set(Input::Double(stiffness));
            let next = actor.places(FRAME)[0];
            (0..120).for_each(|_| _ = actor.joints(FRAME));
            [next, actor.places(FRAME)[0]]
        })
    };
    let ([same, same_later], [stiff, stiff_later]) = (run(0.2), run(2.0));
    assert!(
        length(sub(stiff, same)) < 0.02,
        "{stiff:?} is far from {same:?}"
    );
    assert!(
        length(sub(stiff_later, same_later)) > 0.03,
        "{stiff_later:?} is the same as {same_later:?}"
    );
}

#[test]
fn a_planted_foot_does_not_slide() {
    for speed in [1.2, 2.0, 2.8] {
        let nodes = format!(
            r#"Model("rig.glb").move([0, 0, {speed}]).play("idle").locomotion(walk: "walk", run: "jog", idle: "idle", speeds: [1.2, 2.8])"#
        );
        act("", &nodes, &["foot_L"], |actor| {
            let mut planted: Option<Point> = None;
            let (mut worst, mut plants) = (0.0f32, 0);
            for i in 0..240 {
                let foot = actor.places(FRAME)[0];
                if i <= 60 {
                    continue;
                }
                if foot[1] >= ANKLE + 0.004 {
                    planted = None;
                } else if let Some(start) = planted {
                    worst = worst.max((foot[0] - start[0]).hypot(foot[2] - start[2]));
                } else {
                    planted = Some(foot);
                    plants += 1;
                }
            }
            assert!(
                plants > 1,
                "the foot plants again and again at {speed} m/s: {plants}"
            );
            assert!(
                worst < if speed == 2.0 { 0.06 } else { 0.02 },
                "the foot slides {worst} at {speed} m/s"
            );
        });
    }
}

#[test]
fn a_walk_faces_its_motion_and_ends_in_idle() {
    let nodes = format!(
        r#"{FLOOR}
        Model("rig.glb").position([x, 0, 0]).locomotion(walk: "walk", idle: "idle", face: true).footIK(["foot_L", "foot_R"])"#
    );
    act("state x = 0.0", &nodes, &["head", "foot_L"], |actor| {
        let stride = |actor: &mut Actor<'_, '_>| {
            let feet: Vec<_> = (0..60).map(|_| actor.places(FRAME)[1][1]).collect();
            feet.iter().copied().fold(f32::MIN, f32::max)
                - feet.iter().copied().fold(f32::MAX, f32::min)
        };
        let mut highest = 0.0f32;
        for i in 1..=150 {
            actor.set(Input::Double(f64::from(i) * 0.02));
            highest = highest.max(actor.places(FRAME)[1][1]);
        }
        assert!(
            forward(&actor.joints(FRAME)[0])[0] > 0.85,
            "the body turns to where it walks"
        );
        assert!(highest > ANKLE + 0.03, "the walk lifts the foot: {highest}");
        for _ in 0..90 {
            actor.joints(FRAME);
        }
        assert!(stride(actor) < 0.01, "standing still ends the walk");
    });
}

#[test]
fn a_walk_between_tweened_places_is_the_walk_of_a_steady_motion() {
    let limbs = ["foot_L", "shin_R", "head"];
    let walk = r#".rotation([0, 90, 0]).play("idle").locomotion(walk: "walk", idle: "idle", speeds: [1.2, 2.8])"#;
    let steady = format!(r#"Model("rig.glb").move([2, 0, 0]){walk}"#);
    let legs = format!(
        r#"Model("rig.glb").position([leg, 0, 0]).animation(duration: 0.5, curve: "linear"){walk}"#
    );
    let frames = 0..160;
    let steady = act("", &steady, &limbs, |actor| {
        actor.frame(0.0);
        frames
            .clone()
            .map(|_| actor.places(1.0 / 16.0))
            .collect::<Vec<_>>()
    });
    let high = steady[64..].iter().map(|places| places[0][1]);
    assert!(high.fold(f32::MIN, f32::max) > ANKLE + 0.03);
    act("state leg = 0", &legs, &limbs, |actor| {
        actor.frame(0.0);
        for frame in frames {
            if frame % 8 == 0 {
                actor.set(Input::Int(frame / 8 + 1));
                actor.frame(0.0);
            }
            let places = actor.places(1.0 / 16.0);
            for (place, steady) in places.iter().zip(&steady[frame as usize]) {
                for (a, b) in place.iter().zip(steady) {
                    near(*a, *b, 1e-3, "a joint of the tweened body");
                }
            }
        }
    });
}

#[test]
fn another_clip_wins_over_locomotion_and_has_its_own_speed() {
    let limbs = ["foot_L", "thigh_R", "head"];
    let run = |actor: &mut Actor<'_, '_>| (0..40).map(|_| actor.places(FRAME)).collect::<Vec<_>>();
    let jog = act("", r#"Model("rig.glb").play("jog", speed: 2)"#, &limbs, run);
    act(
        r#"state gait = "walk""#,
        r#"Model("rig.glb").play(gait, speed: 2).locomotion(walk: "walk")"#,
        &limbs,
        |actor| {
            let stand = run(actor);
            assert_eq!(stand[0], stand[39], "a walk that stands has no speed");
            actor.set(Input::Text("jog"));
            assert_eq!(run(actor), jog);
        },
    );
}

#[test]
fn a_walk_goes_on_at_its_own_speed_without_locomotion() {
    let ik = r#".footIK(["foot_L", "foot_R"])"#;
    for (feet, rate) in [("", 1), (ik, 1), ("", 2)] {
        let nodes = format!(
            r#"Model("rig.glb").speed({rate}).move([0, 0, 0.6]).locomotion(walk: gait){feet}"#
        );
        act(
            r#"state gait = "walk""#,
            &nodes,
            &["foot_L", "hips"],
            |actor| {
                let stride = |actor: &mut Actor<'_, '_>, frames: usize| {
                    let steps = (0..=frames).map(|_| actor.places(FRAME));
                    let steps: Vec<_> = steps.map(|p| sub(p[0], p[1])).collect();
                    [frames / 2, frames].map(|i| length(sub(steps[i], steps[0])))
                };
                stride(actor, WALK);
                let [_, slow] = stride(actor, WALK);
                assert!(slow > 0.2, "half the speed takes half a stride: {slow}");
                actor.set(Input::Text(""));
                let [half, whole] = stride(actor, WALK / rate);
                assert!(
                    half > 0.2 && whole < 0.01,
                    "{feet} at {rate}: {half} and {whole}"
                );
            },
        );
    }
}

#[test]
fn a_rig_stands_and_looks_where_attachments_are() {
    let feet = still(
        r#"Mesh(.box).size([2, 0.2, 2]).position([3, 0.1, 0])
        Group { }.id("base").position([3, 0, 0])
        Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"]).attach(to: "base")"#,
        &["foot_L", "foot_R"],
    );
    for foot in &feet {
        near(
            place(foot)[1],
            0.2 + ANKLE,
            0.01,
            "a foot on the ground there",
        );
    }
    let head = still(
        r#"Group { }.id("hand").position([3, 0, 3])
        Mesh(.sphere).size(0.2).position([0, 1.6, 0]).id("ball").attach(to: "hand")
        Model("rig.glb").play("idle").speed(0).lookAt(target: "ball", smoothing: 0)"#,
        &["head"],
    );
    near(yaw(&head[0]), 45.0, 4.0, "the head looks at a held ball");
}

#[test]
fn a_panel_stays_on_a_joint_that_moves() {
    let nodes = r#"Model("rig.glb") {
            Panel3D(width: 1.4) { Text("Hero") }.position([0, 0.3, 0]).attach("hand_L")
        }.position([2, 0, 0]).play("jog")"#;
    act("", nodes, &["hand_L"], |actor| {
        let mut path = vec![];
        for _ in 0..20 {
            let frame = actor.frame(FRAME);
            let panel = frame.snapshot.panels()[0].0;
            let panel = place(&frame.snapshot.get(panel).unwrap().world);
            let hand = actor.joints(0.0)[0];
            let up = [hand[1][0], hand[1][1], hand[1][2]];
            let above = up.map(|v| 0.3 * v / length(up));
            assert!(length(sub(sub(panel, above), place(&hand))) < 1e-3);
            path.push(panel);
        }
        assert!(length(sub(path[0], path[19])) > 0.1, "the hand moves");
    });
}

#[test]
fn a_change_is_seen_before_time_passes() {
    let nodes = r#"Model("rig.glb").play("idle").speed(0).lookAt(target: at, joints: ["head"], smoothing: 0)"#;
    act("state at = [0, 1.65, 3]", nodes, &["head"], |actor| {
        near(yaw(&actor.joints(0.0)[0]), 0.0, 1.0, "the first target");
        actor.set(Input::List(&[1.73, 1.65, 3.0].map(Input::Double)));
        for _ in 0..2 {
            near(yaw(&actor.joints(0.0)[0]), 30.0, 2.0, "the next target");
        }
    });
}

#[test]
fn a_hidden_model_asks_for_no_frames() {
    let nodes = format!(
        r#"Model("rig.glb").play("idle").speed(0).springBones({CHAIN}, wind: [4, 0, 1]).visible(shown)"#
    );
    act("state shown = true", &nodes, &[], |actor| {
        for is_shown in [true, false, true] {
            actor.set(Input::Bool(is_shown));
            actor.joints(FRAME);
            assert_eq!(actor.is_lively(), is_shown);
        }
    });
}

#[test]
fn a_model_without_clips_can_look_and_the_page_rests_after_it() {
    let nodes = r#"Model("rig.glb").lookAt(target: at, joints: ["head"], smoothing: 0.05)"#;
    act("state at = [0, 1.6, 5]", nodes, &["head"], |actor| {
        for _ in 0..120 {
            actor.joints(FRAME);
        }
        near(
            yaw(&actor.joints(FRAME)[0]),
            0.0,
            2.0,
            "the head looks ahead",
        );
        assert!(!actor.is_lively(), "a settled model asks for no frames");
        actor.set(Input::List(&[
            Input::Double(5.0),
            Input::Double(1.6),
            Input::Double(5.0),
        ]));
        assert!(actor.is_lively(), "a new target wakes the model");
    });
}

fn options(rig: &str) -> RigSpec {
    let mut spec = None;
    on_page("", &format!("Model(\"rig.glb\"){rig}"), |_, session| {
        let values = session.values();
        spec = session.properties().iter().find_map(|property| {
            let Value::Record(id) = property.value else {
                return None;
            };
            let (keys, fields) = values.record(id).unwrap();
            let field = |name| keys.iter().position(|key| values.string(*key) == Ok(name));
            RigSpec::read(
                values,
                RigSpec::FIELDS.map(|name| field(name).map_or(Value::Null, |i| fields[i])),
            )
        });
    });
    spec.unwrap()
}

#[test]
fn options_stay_within_their_limits() {
    let spec = options(
        r#".footIK(feet: ["foot_L"], weight: 5, maxStep: 99)
        .lookAt(target: "a", limits: [400, -5])
        .springBones(["a", "b"], damping: 3, gravity: [0, -100, 0])
        .locomotion(walk: "walk", speeds: [-1, 0])"#,
    );
    let (feet, look, gait) = (
        spec.feet.unwrap(),
        spec.look.unwrap(),
        spec.walk.unwrap().gait,
    );
    assert_eq!((feet.ik.weight, feet.ik.max_step), (1.0, 5.0));
    assert_eq!(look.aim.limits, [179.0, 0.0]);
    let spring = &spec.springs[0].spring;
    assert_eq!((spring.damping, spring.gravity), (1.0, [0.0, -50.0, 0.0]));
    assert_eq!(gait.walk_speed, 0.05);
    assert!(gait.run_speed > gait.walk_speed);
}

#[test]
fn a_model_keeps_eight_chains() {
    let chain = |i| format!(".springBones([\"{i}\", \"end_{i}\"], stiffness: {i})");
    let springs = options(&(1..=8).map(chain).collect::<String>()).springs;
    let kept: Vec<_> = springs
        .iter()
        .map(|bones| (bones.joints.clone(), bones.spring.stiffness))
        .collect();
    let all: Vec<_> = (1..=8u8)
        .map(|i| (vec![i.to_string(), format!("end_{i}")], f32::from(i)))
        .collect();
    assert_eq!(kept, all);

    let hang = |last: &str| {
        let nodes = format!(
            r#"Model("rig.glb").play("idle").speed(0){}{last}"#,
            (1..=7).map(chain).collect::<String>()
        );
        act("", &nodes, &["scarf_5"], |actor| {
            (0..120).for_each(|_| _ = actor.joints(FRAME));
            actor.places(FRAME)[0]
        })
    };
    let blown = hang(&format!(".springBones({CHAIN}, wind: [9, 0, 0])"));
    assert!(
        length(sub(blown, hang(""))) > 0.03,
        "the eighth chain moves too"
    );
}

#[test]
fn the_wind_of_the_scene_moves_a_scarf_that_asks_for_it() {
    let hang = |fields: &str, wind: &str| {
        let nodes = format!(
            r#"Model("rig.glb").play("idle").speed(0).springBones({CHAIN}{wind}).id("hero")
            Mesh(.box).size(0.001).attach(to: "hero", joint: "scarf_5")"#
        );
        let mut end = Point::default();
        on_scene("", fields, &nodes, |scene, session| {
            scene
                .model_resource("rig.glb", Some(resource(&demo_model(true))))
                .unwrap();
            let mut actor = Actor { scene, session };
            (0..120).for_each(|_| _ = actor.joints(FRAME));
            end = actor.places(FRAME)[0];
        });
        end
    };
    let gale = ", fields: [.wind(vector: [0, 0, -30])]";
    let calm = hang("", ", wind: true");
    assert!(length(sub(hang(gale, ", wind: true"), calm)) > 0.03);
    assert_eq!(hang(gale, ""), calm);
}

#[test]
fn a_foot_that_lands_is_told_and_leaves_a_puff() {
    let walk = |options: &str| {
        let nodes = format!(
            r#"{FLOOR}
            Model("rig.glb").position([x, 0, 0]).locomotion(walk: "walk").footIK(["foot_L", "foot_R"]{options}).id("hero")"#
        );
        act("state x = 0.0", &nodes, &["foot_L", "foot_R"], |actor| {
            let (mut steps, mut puffs, mut shown) = (vec![], vec![], 0);
            for i in 1..=150 {
                actor.set(Input::Double(f64::from(i) * 0.02));
                let feet = actor.places(FRAME);
                let events = actor.scene.take_events();
                if !options.is_empty() {
                    assert!(events.is_empty());
                }
                for event in events {
                    if let SceneEvent::Animation(name, id, foot) = event
                        && name == "footstep"
                    {
                        steps.push(format!("{id} {foot}"));
                    }
                }
                let frame = actor.frame(0.0);
                let fields = &frame.picture.detail.grass;
                assert!(fields.iter().all(|field| field.is_dust));
                let blades: Vec<_> = fields.iter().flat_map(|field| &field.blades).collect();
                assert!(blades.iter().all(|blade| {
                    b".:'o*~".contains(&(blade.glyph as u8)) && blade.height < 0.25
                }));
                if blades.len() > shown {
                    assert_eq!(blades.len(), shown + 6);
                    let from = blades[blades.len() - 6].root;
                    let far = |foot: &Point| (foot[0] - from[0]).hypot(foot[2] - from[2]);
                    puffs.push(far(&feet[0]).min(far(&feet[1])));
                    assert!(blades.iter().all(|blade| blade.color == 0xff8a_b4c9));
                }
                shown = blades.len();
            }
            for _ in 0..120 {
                actor.frame(FRAME);
            }
            assert!(actor.frame(0.).picture.detail.grass.is_empty());
            (steps, puffs)
        })
    };
    let (steps, puffs) = walk("");
    assert!(steps.len() > 3 && puffs.is_empty());
    assert!(
        steps
            .iter()
            .all(|step| ["hero foot_L", "hero foot_R"].contains(&&**step)),
        "{steps:?}"
    );
    assert!(steps.windows(2).all(|pair| pair[0] != pair[1]));
    let (told, puffs) = walk(r##", events: false, dust: "#c9b48a""##);
    assert!(told.is_empty());
    assert_eq!(puffs.len(), steps.len());
    assert!(puffs.iter().all(|&far| far < 0.1), "{puffs:?}");
}

#[test]
fn dust_settles_after_its_body_is_gone() {
    let nodes = format!(
        r##"{FLOOR}
        if x < 9 {{
            Model("rig.glb").position([x, 0, 0]).locomotion(walk: "walk").footIK(["foot_L", "foot_R"], dust: "#fff")
        }}"##
    );
    on_page("state x = 0.0", &nodes, |scene, session| {
        let rig = resource(&demo_model(true));
        scene.model_resource("rig.glb", Some(rig)).unwrap();
        let mut actor = Actor { scene, session };
        let mut look = |x: f64| {
            actor.set(Input::Double(x));
            let frame = actor.frame(FRAME);
            (frame.picture.detail.grass.len(), frame.lively)
        };
        let raised = (1..150).find(|&i| look(f64::from(i) * 0.02).0 > 0);
        assert!(raised.is_some());
        assert_eq!(look(9.0), (1, true));
        let settled = (0..60).map(|_| look(9.0)).last();
        assert_eq!(settled, Some((0, false)));
    });
}

#[test]
fn the_shown_stride_of_a_linear_tween_matches_two_metres_per_second() {
    let joints = ["foot_L", "foot_R", "hips"];
    let state = "state leg = 0\nstate actor = \"hero\"\nstate phase = 0.0";
    let walk = |play: &str| {
        let nodes = format!(
            r#"Model("rig.glb").position([leg, 0, 0]).rotation([0, 90, 0]).animation(duration: 0.5, curve: "linear"){play}"#
        );
        act(state, &nodes, &joints, |actor| {
            let mut steps = Vec::new();
            actor.frame(0.);
            for frame in 0..160 {
                if frame % 8 == 0 {
                    actor.set(Input::Int(frame / 8 + 1));
                    actor.frame(0.);
                }
                if frame == 64 {
                    let args = &actor.session.state()[1..3];
                    assert!(
                        actor
                            .scene
                            .world_action(actor.session.values(), "g3d.setTime", args)
                    );
                }
                let places = actor.places(1. / 16.);
                let [left, right, hips] = places[..] else {
                    panic!()
                };
                if frame >= 64 {
                    steps.push([sub(left, hips), sub(right, hips)]);
                }
            }
            steps
        })
    };
    let expected = walk(r#".play("walk", speed: 2.0 / 1.2)"#);
    let shown = walk(r#".play("idle").locomotion(walk: "walk", idle: "idle", speeds: [1.2, 2.8])"#);
    assert_eq!(shown.len(), 96);
    for (frame, (actual, wanted)) in shown.iter().zip(&expected).enumerate() {
        for foot in 0..2 {
            let error = length(sub(actual[foot], wanted[foot]));
            assert!(
                error < 0.001,
                "frame {frame}, foot {foot}: {actual:?} {wanted:?}"
            );
        }
    }
}
