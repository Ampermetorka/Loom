#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{
    Bounds, Command, DocumentScene, Id, Matrix, Motion, NoPhysics, Node, Physics, Pose, Rest,
    Scene, Snapshot, Trust, V,
};

const BOX_BOUNDS: Bounds = Bounds {
    lo: [-0.5, -0.5, -0.5],
    hi: [0.5, 0.5, 0.5],
};
const PLANE_BOUNDS: Bounds = Bounds {
    lo: [-0.5, 0., -0.5],
    hi: [0.5, 0., 0.5],
};
const SPHERE_BOUNDS: Bounds = Bounds {
    lo: [-0.5, -0.5, -0.5],
    hi: [0.5, 0.5, 0.5],
};

fn bits_v(v: V) -> [u32; 3] {
    v.map(f32::to_bits)
}

fn bits_m(m: Matrix) -> Vec<u32> {
    m.iter().flat_map(|col| col.map(f32::to_bits)).collect()
}

fn snapshot_bits(snapshot: &Snapshot<'_>, ids: &[Id]) -> Vec<Vec<u32>> {
    let mut rows: Vec<Vec<u32>> = ids
        .iter()
        .map(|&id| {
            let n = snapshot.get(id).unwrap();
            let mut fields = Vec::with_capacity(40);
            fields.extend(bits_m(n.world));
            if n.shown {
                fields.extend(bits_m(n.instance));
            } else {
                fields.extend(std::iter::repeat_n(0u32, 16));
            }
            let (lo, hi, has_bounds) = match n.bounds {
                Some(b) => (b.lo, b.hi, 1u32),
                None => ([0.; 3], [0.; 3], 0u32),
            };
            fields.extend(bits_v(lo));
            fields.extend(bits_v(hi));
            fields.push(u32::from(n.shown));
            fields.push(has_bounds);
            fields
        })
        .collect();
    rows.push(vec![
        u32::from(snapshot.moving),
        u32::from(snapshot.tweening),
    ]);
    rows
}

struct Graph {
    scene: Scene,
    ids: Vec<Id>,
    nodes: Vec<Node>,
    time: f64,
}

impl Graph {
    fn new(count: usize) -> Self {
        let mut scene = Scene::new(Trust::App);
        let mut nodes = Vec::with_capacity(count);
        let mut ids = Vec::with_capacity(count);
        for i in 0..count {
            let node = Node {
                pose: Pose {
                    position: [i as f32, (i % 3) as f32, -(i as f32) * 0.25],
                    rotation: [(i * 7) as f32, (i * 11) as f32, i as f32],
                    scale: [1., (i % 3 + 1) as f32, 0.5],
                },
                visible: true,
                size: [0.5, 1., 2.],
                shape: if i < 2 { None } else { Some(BOX_BOUNDS) },
            };
            let parent = if i < 2 { None } else { Some(ids[i % 2]) };
            let id = scene.frame(0., 0., &[Command::Add(parent, node)], &mut NoPhysics).added[0];
            nodes.push(node);
            ids.push(id);
        }
        Self {
            scene,
            ids,
            nodes,
            time: 0.,
        }
    }
}

struct DrivenPhysics {
    override_pose: Option<(Id, Pose)>,
}

impl Physics for DrivenPhysics {
    fn step(&mut self, _: f32, _: &[Command], outputs: &mut Vec<(Id, Pose)>) {
        if let Some((id, pose)) = self.override_pose {
            outputs.push((id, pose));
        }
    }
}

#[test]
fn rest_pose_matches_recomputation_across_mutations() {
    let mut cached = Graph::new(8);
    let mut fresh = Graph::new(8);
    let mut physics_a = DrivenPhysics { override_pose: None };
    let mut physics_b = DrivenPhysics { override_pose: None };

    let compare = |label: &str,
                       delta: f64,
                       cmds_a: &[Command],
                       cmds_b: &[Command],
                       cached: &mut Graph,
                       fresh: &mut Graph,
                       pa: &mut DrivenPhysics,
                       pb: &mut DrivenPhysics| {
        cached.time += delta;
        fresh.time += delta;
        let mut all_b = Vec::with_capacity(cmds_b.len() + fresh.ids.len());
        all_b.extend_from_slice(cmds_b);
        for (&id, &node) in fresh.ids.iter().zip(&fresh.nodes) {
            all_b.push(Command::Set(id, node));
        }
        let sa = cached.scene.frame(cached.time, delta as f32, cmds_a, pa);
        let sb = fresh.scene.frame(fresh.time, delta as f32, &all_b, pb);
        assert_eq!(
            snapshot_bits(&sa, &cached.ids),
            snapshot_bits(&sb, &fresh.ids),
            "{label}"
        );
    };

    for _ in 0..4 {
        compare("warm rest", 0., &[], &[], &mut cached, &mut fresh, &mut physics_a, &mut physics_b);
    }

    for g in [&mut cached, &mut fresh] {
        g.nodes[0].pose.position[0] += 2.;
        g.nodes[0].pose.position[1] += 1.;
        g.nodes[0].pose.position[2] += -3.;
        g.nodes[0].pose.rotation[0] += 23.;
        g.nodes[0].pose.rotation[1] += 41.;
        g.nodes[0].pose.rotation[2] += 12.;
    }
    let c0_a = [Command::Set(cached.ids[0], cached.nodes[0])];
    let c0_b = [Command::Set(fresh.ids[0], fresh.nodes[0])];
    compare("parent movement", 0., &c0_a, &c0_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);
    compare("parent rests again", 0., &[], &[], &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[3].size = [2., 0.25, 3.];
        g.nodes[3].pose.scale = [-1., 0.5, 2.];
    }
    let c3_a = [Command::Set(cached.ids[3], cached.nodes[3])];
    let c3_b = [Command::Set(fresh.ids[3], fresh.nodes[3])];
    compare("size, reflected scale", 0., &c3_a, &c3_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[4].pose.position[0] = -0.0;
    }
    let c4_a = [Command::Set(cached.ids[4], cached.nodes[4])];
    let c4_b = [Command::Set(fresh.ids[4], fresh.nodes[4])];
    compare("signed zero", 0., &c4_a, &c4_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[4].shape = Some(PLANE_BOUNDS);
    }
    let c4p_a = [Command::Set(cached.ids[4], cached.nodes[4])];
    let c4p_b = [Command::Set(fresh.ids[4], fresh.nodes[4])];
    compare("geometry changes inside the same mesh entry", 0., &c4p_a, &c4p_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[4].shape = Some(SPHERE_BOUNDS);
    }
    let c4s_a = [Command::Set(cached.ids[4], cached.nodes[4])];
    let c4s_b = [Command::Set(fresh.ids[4], fresh.nodes[4])];
    compare("new mesh identity", 0., &c4s_a, &c4s_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[0].visible = false;
    }
    let h0_a = [Command::Show(cached.ids[0], false)];
    let h0_b = [Command::Show(fresh.ids[0], false)];
    compare("ancestor hidden", 0., &h0_a, &h0_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);
    compare("hidden at rest", 0., &[], &[], &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[0].visible = true;
        g.nodes[2].visible = false;
    }
    let pv_a = [Command::Show(cached.ids[0], true), Command::Show(cached.ids[2], false)];
    let pv_b = [Command::Show(fresh.ids[0], true), Command::Show(fresh.ids[2], false)];
    compare("parent visible, child hidden", 0., &pv_a, &pv_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes[2].visible = true;
    }
    let rep_a = [Command::Show(cached.ids[2], true), Command::Parent(cached.ids[2], Some(cached.ids[1]))];
    let rep_b = [Command::Show(fresh.ids[2], true), Command::Parent(fresh.ids[2], Some(fresh.ids[1]))];
    compare("reparent", 0., &rep_a, &rep_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    for g in [&mut cached, &mut fresh] {
        g.nodes.swap(0, 1);
    }
    let swap_a = [
        Command::Set(cached.ids[0], cached.nodes[0]),
        Command::Set(cached.ids[1], cached.nodes[1]),
    ];
    let swap_b = [
        Command::Set(fresh.ids[0], fresh.nodes[0]),
        Command::Set(fresh.ids[1], fresh.nodes[1]),
    ];
    compare("parent index reused by a different group", 0., &swap_a, &swap_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    let motion = Motion {
        velocity: [1., 0., 2.],
        spin: [0., 14., 0.],
        wrap: [0.; 2],
    };
    let mv_a = [Command::Move(cached.ids[3], Some(motion))];
    let mv_b = [Command::Move(fresh.ids[3], Some(motion))];
    for step in 0..4 {
        if step == 0 {
            compare("moving node", 0.125, &mv_a, &mv_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);
        } else {
            cached.time += 0.125;
            fresh.time += 0.125;
            let sa = cached.scene.frame(cached.time, 0.125, &[], &mut physics_a);
            let sb = fresh.scene.frame(fresh.time, 0.125, &[], &mut physics_b);
            assert_eq!(snapshot_bits(&sa, &cached.ids), snapshot_bits(&sb, &fresh.ids), "moving node");
        }
    }

    let target_pose = Pose {
        position: [9., 8., 7.],
        rotation: cached.nodes[3].pose.rotation,
        scale: cached.nodes[3].pose.scale,
    };
    let tw_a = [
        Command::Move(cached.ids[3], None),
        Command::Tween(cached.ids[3], target_pose, 0.5, None),
    ];
    let tw_b = [
        Command::Move(fresh.ids[3], None),
        Command::Tween(fresh.ids[3], target_pose, 0.5, None),
    ];
    for step in 0..6 {
        cached.time += 0.125;
        fresh.time += 0.125;
        let sa = cached.scene.frame(
            cached.time,
            0.125,
            if step == 0 { &tw_a } else { &[] },
            &mut physics_a,
        );
        let sb = fresh.scene.frame(
            fresh.time,
            0.125,
            if step == 0 { &tw_b } else { &[] },
            &mut physics_b,
        );
        assert_eq!(snapshot_bits(&sa, &cached.ids), snapshot_bits(&sb, &fresh.ids), "tween then rest");
    }
    for g in [&mut cached, &mut fresh] {
        g.nodes[3].pose = target_pose;
    }

    let driven1 = Pose {
        position: [5., 4., 3.],
        ..Pose::default()
    };
    physics_a.override_pose = Some((cached.ids[1], driven1));
    physics_b.override_pose = Some((fresh.ids[1], driven1));
    compare("driven parent", 0., &[], &[], &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    let driven2 = Pose {
        position: [-5., 2., 1.],
        ..Pose::default()
    };
    physics_a.override_pose = Some((cached.ids[1], driven2));
    physics_b.override_pose = Some((fresh.ids[1], driven2));
    compare("driven parent moves", 0., &[], &[], &mut cached, &mut fresh, &mut physics_a, &mut physics_b);

    physics_a.override_pose = None;
    physics_b.override_pose = None;
    let nd_a = [Command::Set(cached.ids[1], cached.nodes[1])];
    let nd_b = [Command::Set(fresh.ids[1], fresh.nodes[1])];
    compare("no longer driven", 0., &nd_a, &nd_b, &mut cached, &mut fresh, &mut physics_a, &mut physics_b);
    compare("resume ordinary cache", 0., &[], &[], &mut cached, &mut fresh, &mut physics_a, &mut physics_b);
}

#[test]
fn repeated_parent_motion_and_mostly_moving_recovery_matches_recomputation() {
    let mut cached = Graph::new(64);
    let mut fresh = Graph::new(64);

    let mut init_a = Vec::new();
    let mut init_b = Vec::new();
    for g in [&mut cached, &mut fresh] {
        g.nodes[2].shape = None;
    }
    init_a.push(Command::Set(cached.ids[2], cached.nodes[2]));
    init_b.push(Command::Set(fresh.ids[2], fresh.nodes[2]));
    init_a.push(Command::Parent(cached.ids[2], Some(cached.ids[0])));
    init_b.push(Command::Parent(fresh.ids[2], Some(fresh.ids[0])));
    for i in (4..64).step_by(2) {
        init_a.push(Command::Parent(cached.ids[i], Some(cached.ids[2])));
        init_b.push(Command::Parent(fresh.ids[i], Some(fresh.ids[2])));
    }
    cached.scene.frame(0., 0., &init_a, &mut NoPhysics);
    fresh.scene.frame(0., 0., &init_b, &mut NoPhysics);

    let step_pair = |label: &str,
                     cmds_a: &[Command],
                     cmds_b: &[Command],
                     force_fresh: bool,
                     cached: &mut Graph,
                     fresh: &mut Graph| {
        cached.time += 1. / 60.;
        fresh.time += 1. / 60.;
        let mut all_b = Vec::with_capacity(cmds_b.len() + if force_fresh { fresh.ids.len() } else { 0 });
        all_b.extend_from_slice(cmds_b);
        if force_fresh {
            for (&id, &node) in fresh.ids.iter().zip(&fresh.nodes) {
                all_b.push(Command::Set(id, node));
            }
        }
        let sa = cached.scene.frame(cached.time, 1. / 60., cmds_a, &mut NoPhysics);
        let sb = fresh.scene.frame(fresh.time, 1. / 60., &all_b, &mut NoPhysics);
        assert_eq!(
            snapshot_bits(&sa, &cached.ids),
            snapshot_bits(&sb, &fresh.ids),
            "{label}"
        );
        sa.tweening
    };

    for _ in 0..4 {
        step_pair("warm rest", &[], &[], true, &mut cached, &mut fresh);
    }

    for frame in 0..32 {
        let f = frame as f32;
        let mut ca = Vec::new();
        let mut cb = Vec::new();
        for (g, cmds) in [(&mut cached, &mut ca), (&mut fresh, &mut cb)] {
            g.nodes[0].pose.position = [f * 0.125, -f, 1.];
            g.nodes[0].pose.rotation = [f * 2., f * 7., -f * 3.];
            g.nodes[2].pose.position = [f * -0.5, 2., f * 0.2];
            g.nodes[2].pose.scale = [(frame % 5 + 1) as f32 * 0.25, 1.25, 0.5];
            cmds.push(Command::Set(g.ids[0], g.nodes[0]));
            cmds.push(Command::Set(g.ids[2], g.nodes[2]));
            if frame == 7 {
                g.nodes[8].shape = Some(PLANE_BOUNDS);
                cmds.push(Command::Set(g.ids[8], g.nodes[8]));
            }
            if frame == 12 {
                cmds.push(Command::Parent(g.ids[4], Some(g.ids[1])));
            }
            if frame == 15 {
                cmds.push(Command::Parent(g.ids[4], Some(g.ids[2])));
            }
            if frame == 17 {
                g.nodes[0].visible = false;
                cmds.push(Command::Show(g.ids[0], false));
            }
            if frame == 19 {
                g.nodes[0].visible = true;
                cmds.push(Command::Show(g.ids[0], true));
            }
            if frame == 21 {
                g.nodes[6].visible = false;
                cmds.push(Command::Show(g.ids[6], false));
            }
            if frame == 23 {
                g.nodes[6].visible = true;
                cmds.push(Command::Show(g.ids[6], true));
            }
        }
        step_pair(&format!("parent frame {frame}"), &ca, &cb, true, &mut cached, &mut fresh);
    }

    for _ in 0..4 {
        step_pair("after parent rests", &[], &[], true, &mut cached, &mut fresh);
    }

    let motion = Motion {
        velocity: [0.1, 0.15, -0.2],
        spin: [0.; 3],
        wrap: [0.; 2],
    };
    let mv_a: Vec<_> = cached.ids[2..].iter().map(|&id| Command::Move(id, Some(motion))).collect();
    let mv_b: Vec<_> = fresh.ids[2..].iter().map(|&id| Command::Move(id, Some(motion))).collect();
    for step in 0..8 {
        step_pair(
            "mostly moving",
            if step == 0 { &mv_a } else { &[] },
            if step == 0 { &mv_b } else { &[] },
            false,
            &mut cached,
            &mut fresh,
        );
    }

    let mix_a: Vec<_> = cached.ids[10..].iter().map(|&id| Command::Move(id, None)).collect();
    let mix_b: Vec<_> = fresh.ids[10..].iter().map(|&id| Command::Move(id, None)).collect();
    for step in 0..8 {
        step_pair(
            "mixed recovery",
            if step == 0 { &mix_a } else { &[] },
            if step == 0 { &mix_b } else { &[] },
            false,
            &mut cached,
            &mut fresh,
        );
    }

    let stop_a: Vec<_> = cached.ids.iter().map(|&id| Command::Move(id, None)).collect();
    let stop_b: Vec<_> = fresh.ids.iter().map(|&id| Command::Move(id, None)).collect();
    for step in 0..8 {
        step_pair(
            "fully at rest again",
            if step == 0 { &stop_a } else { &[] },
            if step == 0 { &stop_b } else { &[] },
            false,
            &mut cached,
            &mut fresh,
        );
    }

    let tw_a: Vec<_> = cached.ids[2..]
        .iter()
        .zip(&cached.nodes[2..])
        .map(|(&id, n)| {
            Command::Tween(
                id,
                Pose {
                    position: [
                        n.pose.position[0] + 2.,
                        n.pose.position[1] + 1.,
                        n.pose.position[2] - 3.,
                    ],
                    rotation: [
                        n.pose.rotation[0] + 11.,
                        n.pose.rotation[1] + 4.,
                        n.pose.rotation[2] - 7.,
                    ],
                    scale: [
                        n.pose.scale[0] * 1.25,
                        n.pose.scale[1] * 1.25,
                        n.pose.scale[2] * 1.25,
                    ],
                },
                0.15,
                None,
            )
        })
        .collect();
    let tw_b: Vec<_> = fresh.ids[2..]
        .iter()
        .zip(&fresh.nodes[2..])
        .map(|(&id, n)| {
            Command::Tween(
                id,
                Pose {
                    position: [
                        n.pose.position[0] + 2.,
                        n.pose.position[1] + 1.,
                        n.pose.position[2] - 3.,
                    ],
                    rotation: [
                        n.pose.rotation[0] + 11.,
                        n.pose.rotation[1] + 4.,
                        n.pose.rotation[2] - 7.,
                    ],
                    scale: [
                        n.pose.scale[0] * 1.25,
                        n.pose.scale[1] * 1.25,
                        n.pose.scale[2] * 1.25,
                    ],
                },
                0.15,
                None,
            )
        })
        .collect();
    let mut is_tweening = false;
    for step in 0..5 {
        is_tweening = step_pair(
            "mostly tweening",
            if step == 0 { &tw_a } else { &[] },
            if step == 0 { &tw_b } else { &[] },
            false,
            &mut cached,
            &mut fresh,
        );
    }
    assert!(is_tweening);
    for _ in 0..10 {
        is_tweening = step_pair("tween recovery", &[], &[], false, &mut cached, &mut fresh);
    }
    assert!(!is_tweening);
    for _ in 0..8 {
        step_pair("rest after tweens", &[], &[], false, &mut cached, &mut fresh);
    }
}

#[test]
fn retained_scene_matches_recomputation_after_runtime_changes() {
    let source = r#"
state pos = 0
state big = false
state shown = true
Scene3D(camera: .ortho(size: 8)) {
    Mesh(.box).position([pos, 0, 0]).size(big ? 2 : 1).visible(shown).id("a")
    Mesh(.sphere).position([2, 0, 0]).id("b")
}.frame(width: 400, height: 200)
"#;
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
    let bytes = loom_compiler::compile(source, &opts)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut cached = DocumentScene::new(Trust::App);

    let capture = |scene: &mut DocumentScene, session: &Session<'_>| {
        let frame = scene
            .frame_session(session, 1, root, 0., [400., 200.], &mut NoPhysics, &mut Rest)
            .unwrap();
        let keys = [
            session.instances()[root + 1].identity.0,
            session.instances()[root + 2].identity.0,
        ];
        let ids: Vec<_> = keys.iter().map(|&k| frame.snapshot.authored(k).unwrap()).collect();
        snapshot_bits(&frame.snapshot, &ids)
    };

    let mut compare = |label: &str, session: &Session<'_>| {
        let mut fresh = DocumentScene::new(Trust::App);
        assert_eq!(capture(&mut cached, session), capture(&mut fresh, session), "{label}");
    };

    compare("initial", &session);
    compare("warm", &session);

    let changes = [
        ("pos", Event::Set(SlotId(0), Input::Int(3))),
        ("big", Event::Set(SlotId(1), Input::Bool(true))),
        ("shown", Event::Set(SlotId(2), Input::Bool(false))),
        ("shown", Event::Set(SlotId(2), Input::Bool(true))),
        ("pos", Event::Set(SlotId(0), Input::Int(-2))),
    ];
    for (name, event) in changes {
        session.step(&[event]).unwrap();
        compare(name, &session);
        compare(&format!("{name} at rest"), &session);
    }
}
