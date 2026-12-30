use super::{
    Character, ClipEvents, Model, ModelPlayer, NodeFrame, Playback, Player, RigSpec, Scratch,
};
use loom_model_payload::{Limits, decode};
use loom_scene_3d::{Bones, Stride, Trust};
use loom_terrain_particles::rig::Spring;
use loom_terrain_particles::rig_math::{IDENTITY, IDENTITY_MATRIX, Quat, Vec3};
use std::sync::Arc;

include!("../../tests/rig_pose/fixture.rs");

fn fixture() -> Arc<Model<'static>> {
    let bytes = fixture_bytes();
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    Arc::new(Model::new(&payload, Trust::App).unwrap().split().1)
}

fn chain(joints: [&str; 2], damping: f32) -> Bones {
    Bones {
        joints: joints.map(str::to_owned).into(),
        spring: Spring {
            damping,
            ..Spring::default()
        },
    }
}

fn walking(clip: &str) -> RigSpec {
    RigSpec {
        walk: Some(Stride {
            walk: clip.into(),
            run: None,
            idle: None,
            lean_joint: None,
            gait: Default::default(),
            blend: 0.,
        }),
        ..RigSpec::default()
    }
}

fn frame(x: f32) -> NodeFrame {
    NodeFrame {
        position: [x, 0., 0.],
        instance: IDENTITY_MATRIX,
        is_still: false,
        dt: 1. / 60.,
        time: 0.,
        wind: [0.; 3],
        look_target: None,
    }
}

fn playback(model: &Arc<Model<'static>>) -> Playback {
    Playback {
        model: model.clone(),
        player: Player::new(model),
        scratch: Scratch::default(),
        skin: None,
        spec: None,
        events: ClipEvents::default(),
        character: None,
        hidden: vec![],
    }
}

fn scarf(damping: f32) -> RigSpec {
    RigSpec {
        springs: vec![chain(["head", "scarf"], damping)],
        ..RigSpec::default()
    }
}

fn check_scarf(playback: &mut Playback, damping: f32) {
    let model = &playback.model;
    let active = playback.character.as_mut().unwrap();
    assert_eq!(active.rig().spring_bindings().len(), 1);
    assert_eq!(active.rig().spring_bindings().next().unwrap().end, 5);
    let response = |character: &mut Character| {
        let mut tails = vec![];
        for x in [0., 0.05, 0.1, 0.15] {
            let mut node = frame(x);
            node.instance[3][0] = x;
            let rig = character.pose(model.bind(), &node, &mut |_| None);
            tails.push(rig.springs().next().unwrap().1[0].tail.map(f32::to_bits));
        }
        tails
    };
    let expected = response(&mut Character::new(model, &scarf(damping)).unwrap());
    assert_ne!(
        expected,
        response(&mut Character::new(model, &scarf(0.2)).unwrap())
    );
    assert_eq!(response(active), expected);
}

#[test]
fn the_same_asset_can_bind_again_after_a_refusal() {
    let mut player = playback(&fixture());
    let mut spec = scarf(2.);
    player.hold(Some(&spec));
    assert!(player.character.is_none());
    spec.springs[0].spring.damping = 0.4;
    player.hold(Some(&spec));
    check_scarf(&mut player, 0.4);
}

#[test]
fn a_spring_change_after_removing_a_chain_uses_the_new_binding() {
    let mut player = playback(&fixture());
    let mut spec = scarf(0.2);
    spec.springs.push(chain(["thigh", "shin"], 0.2));
    player.hold(Some(&spec));
    assert_eq!(
        player
            .character
            .as_ref()
            .unwrap()
            .rig()
            .spring_bindings()
            .len(),
        2
    );
    spec.springs.pop();
    player.hold(Some(&spec));
    spec.springs[0].spring.damping = 0.8;
    player.hold(Some(&spec));
    check_scarf(&mut player, 0.8);
}

#[test]
fn release_after_a_clip_change_only_restores_the_paused_player() {
    let model = fixture();
    let mut player = playback(&model);
    let mut replacement = playback(&model);
    player.hold(Some(&walking("walk")));
    player.settle(&frame(0.), &mut |_| None);
    assert_eq!(player.player.speed(), 0.);
    player.hold(Some(&walking("run")));
    replacement.player.set_speed(2.5);
    replacement.hold(None);
    assert_eq!(replacement.player.speed(), 2.5);
    player.hold(None);
    assert_eq!(player.player.speed(), 1.);
}
