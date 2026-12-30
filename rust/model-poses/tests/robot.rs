#![forbid(unsafe_code)]

use loom_gltf::{encoded_payload, robot};
use loom_model_payload::{Limits, decode};
use loom_model_poses::{Model, Player, Scratch};
use loom_scene_3d::{Matrix, Trust};

struct Robot<'a> {
    model: Model<'a>,
    player: Player,
    scratch: Scratch,
    skin: Vec<Matrix>,
}

impl Robot<'_> {
    fn pose(&mut self) {
        self.player
            .evaluate(&self.model, &mut self.scratch, &mut self.skin);
    }

    fn joint(&self, name: &str) -> Matrix {
        self.scratch.global()[self.model.joint(name).unwrap()]
    }
}

fn on_robot(check: impl FnOnce(Robot<'_>)) {
    let bytes = encoded_payload(&robot(true), Limits::STANDARD.into(), None).unwrap();
    let model = Model::new(&decode(&bytes, Limits::STANDARD).unwrap(), Trust::App).unwrap();
    let mut robot = Robot {
        player: Player::new(&model),
        scratch: Scratch::default(),
        skin: vec![Matrix::default(); model.bind().len()],
        model,
    };
    robot.pose();
    check(robot);
}

fn near(a: f32, b: f32, distance: f32) -> bool {
    (a - b).abs() <= distance
}

#[test]
fn the_bind_pose_matches_the_nodes_and_moves_no_vertex() {
    on_robot(|robot| {
        let hand = robot.joint("rightHand")[3];
        assert!(
            near(hand[0], 0.25, 1e-5) && near(hand[1], 0.93, 1e-5),
            "{hand:?}"
        );
        for bone in &robot.skin {
            assert!(bone[3][..3].iter().all(|&v| near(v, 0.0, 1e-4)), "{bone:?}");
        }
        let meshes = &robot.model.asset().meshes;
        let antenna = meshes.iter().find(|mesh| mesh.material == 3).unwrap();
        let joint = robot.model.joint("antenna").unwrap() as u16;
        let joints = antenna.joints.as_chunks::<4>().0;
        assert!(
            joints
                .iter()
                .all(|joints| u16::from_le_bytes(joints[0]) == joint)
        );
        assert!(antenna.weights.iter().all(|weights| weights[0] == 1.0));
        assert!(antenna.bounds.lo[1] > 1.85);
    });
}

#[test]
fn the_walk_moves_the_joints_and_the_nodes_without_a_skin() {
    on_robot(|mut robot| {
        let walk = robot.model.clip("walk").unwrap();
        robot.player.play(&robot.model, walk, true, 0.0, None, None);
        robot.player.advance(&robot.model, 0.25);
        robot.pose();
        assert!(robot.joint("rightFoot")[3][2] < -0.1);
        assert!(near(
            robot.joint("rightThigh")[3][1],
            0.95 - 0.025 - 0.05,
            0.01
        ));
        let axis = robot.joint("antenna")[0];
        assert!(
            near(axis[0], 0.0, 0.15) && near(axis[2].abs(), 1.0, 0.05),
            "{axis:?}"
        );
    });
}

#[test]
fn a_step_in_the_dance_turns_the_hips_at_once() {
    on_robot(|mut robot| {
        let dance = robot.model.clip("dance").unwrap();
        robot
            .player
            .play(&robot.model, dance, false, 0.0, None, None);
        let [before, after] = [0.2499, 0.2501].map(|time| {
            robot.player.set_time(&robot.model, time);
            robot.pose();
            robot.joint("hips")[0]
        });
        let turn: f32 = before
            .iter()
            .zip(after)
            .map(|(a, b)| (a - b) * (a - b))
            .sum();
        assert!(turn.sqrt() > 0.5, "{before:?} {after:?}");
    });
}
