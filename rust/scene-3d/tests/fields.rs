#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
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
    loom_compiler::compile(source, &opts).unwrap().document.encoded().unwrap()
}

struct Stage<'a> {
    session: Session<'a>,
    scene: DocumentScene,
}

impl<'a> Stage<'a> {
    fn new(document: &'a [u8]) -> Self {
        let document = decode(document, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let mut stage = Self { session, scene: DocumentScene::new(Trust::App) };
        stage.frame(0.);
        stage
    }

    fn set(&mut self, slot: u32, value: f64) {
        self.session.step(&[Event::Set(SlotId(slot), Input::Double(value))]).unwrap();
    }

    fn frame(&mut self, dt: f64) -> loom_scene_3d::Frame<'_> {
        let root = self.session.instances().iter().position(|e| e.kind == 24).unwrap();
        self.scene.frame_session(&self.session, 1, root, dt, [64.; 2], &mut NoPhysics, &mut Rest).unwrap()
    }

    fn run(&mut self, frames: usize, ticking: bool) -> bool {
        let frame = |_| {
            if ticking {
                let steps = self.scene.driver.scene.fixed_steps(1. / 60.);
                steps.for_each(|_| self.scene.driver.scene.step_physics());
            }
            self.frame(1. / 60.).lively
        };
        (0..frames).map(frame).last().unwrap()
    }

    fn velocity(&mut self, name: usize) -> [f64; 3] {
        let args = [self.session.state()[name]];
        let answer = self.scene.world_query(self.session.values(), "g3d.velocity", &args);
        let Some(GameAnswer::Point(velocity)) = answer else { panic!("{answer:?}") };
        velocity
    }

    fn position(&mut self, name: usize) -> [f64; 3] {
        let args = [self.session.state()[name]];
        let answer = self
            .scene
            .world_query(self.session.values(), "g3d.body", &args);
        let Some(GameAnswer::Body(body)) = answer else {
            panic!("{answer:?}")
        };
        body.position.map(f64::from)
    }

    fn center(&mut self, slot: usize) -> [f32; 3] {
        let frame = self.frame(0.);
        let part = &frame.picture.instances[slot];
        let vertices = part.mesh.vertices();
        let sum = |axis: usize| vertices.iter().map(|v| v.position[axis]).sum::<f32>();
        [0, 1, 2].map(|axis| part.transform[3][axis] + sum(axis) / vertices.len() as f32)
    }
}

const NOTHING: [f64; 3] = [0.; 3];

#[test]
fn every_field_moves_the_bodies_it_holds() {
    let bodies = [
        ("[0, 0, 0]", "gravityScale: 2", [0., 0.3, 0.]),
        ("[3.5, 0, 0]", "gravityScale: 0", NOTHING),
        ("[20, 0, 0]", "gravityScale: 0", [0., 0., 0.6]),
        ("[20, 3, 0]", "gravityScale: 0, category: 2", NOTHING),
        ("[20, 12, 0]", "gravityScale: 0", NOTHING),
        ("[42, 0, 0]", "gravityScale: 0", [-0.3, 0., 0.]),
        ("[60, 0, 0]", "gravityScale: 0, velocity: [8, 0, 0]", [6.873, 0., 0.]),
        ("[100, 0, 0]", "", [0., 0.322, 0.]),
        ("[142, 0, 0]", "gravityScale: 0", [0., 0., -0.3]),
        ("[160, 2, 0]", "gravityScale: 0", [-0.3, 0., 0.]),
        ("[0, 1, 0]", "gravityScale: 0, collide: false", NOTHING),
        ("[20, -3, 0]", ".kinematic", NOTHING),
    ];
    let names: String = (0..bodies.len()).map(|i| format!("state n{i} = \"b{i}\"\n")).collect();
    let nodes: String = bodies
        .iter()
        .enumerate()
        .map(|(i, (position, body, _))| {
            let body = if body.starts_with('.') { body.to_string() } else { format!(".dynamic, {body}") };
            let body = body.trim_end_matches(", ");
            format!("Mesh(.sphere).size(1).position({position}).body3d({body}).id(\"b{i}\")\n")
        })
        .collect();
    let document = compile(&format!(
        "{names}
        Scene3D(gravity: [0, -10, 0], shadows: false, fields: [
            .gravity(size: [6, 60, 6], vector: [0, 3, 0]),
            .wind(center: [20, 0, 0], radius: 10, vector: [0, 0, 2], strength: 3, mask: 1),
            .magnet(center: [40, 0, 0], radius: 8, strength: 4),
            .drag(center: [60, 0, 0], radius: 10, strength: 1.5),
            .buoyancy(center: [100, 0, 0], size: [10, 100, 10], strength: 1.35),
            .vortex(center: [140, 0, 0], radius: 8, strength: 4, vector: [0, 1, 0]),
            .vortex(center: [160, 0, 0], radius: 8, strength: 4)
        ]) {{ {nodes} }}.frame(width: 64, height: 64)"
    ));
    for ticking in [false, true] {
        let mut stage = Stage::new(&document);
        stage.run(6, ticking);
        for (i, (position, body, expected)) in bodies.iter().enumerate() {
            let velocity = stage.velocity(i);
            let off = (0..3).map(|axis| (velocity[axis] - expected[axis]).abs()).fold(0., f64::max);
            assert!(off < 0.004, "{position} {body}: {velocity:?} instead of {expected:?}");
        }
    }
}

#[test]
fn a_new_wind_wakes_the_bodies_and_blows_the_soft_ones_too() {
    let document = compile(
        r#"state power = 0.0
        state ball = "ball"
        Scene3D(gravity: [0, 0, 0], shadows: false, fields: [.wind(size: [40, 40, 2], vector: [0, 0, 1], strength: power, mask: 2)]) {
            Mesh(.sphere).size(1).body3d(.soft, category: 2)
            Mesh(.sphere).size(1).position([3, 0, 0]).body3d(.soft)
            Mesh(.plane).size(1).position([6, 0, 0]).body3d(.cloth, category: 2)
            Mesh(.sphere).size(1).position([9, 0, 0]).body3d(.dynamic, category: 2).id("ball")
        }.frame(width: 64, height: 64)"#,
    );
    let mut stage = Stage::new(&document);
    assert!(!stage.run(200, false));
    assert_eq!(stage.velocity(1), NOTHING);
    stage.set(0, 6.);
    assert!(stage.run(15, false));
    assert_eq!(stage.velocity(1), [0., 0., 1.5]);
    let moved = [0, 1, 2].map(|slot| stage.center(slot)[2]);
    for (z, expected) in moved.into_iter().zip([0.138, 0., 0.138]) {
        assert!((z - expected).abs() < 0.002, "{moved:?}");
    }
}

#[test]
fn a_field_takes_the_place_of_gravity_for_the_soft_body_in_it() {
    let document = compile(
        r#"Scene3D(gravity: [0, -10, 0], shadows: false, fields: [.gravity(size: [4, 4, 4])]) {
            Mesh(.sphere).size(1).body3d(.soft, gravityScale: 2)
            Mesh(.sphere).size(1).position([5, 0, 0]).body3d(.soft, gravityScale: 2)
        }.frame(width: 64, height: 64)"#,
    );
    let mut stage = Stage::new(&document);
    stage.run(15, false);
    let [floating, falling] = [0, 1].map(|slot| stage.center(slot)[1]);
    assert!(floating.abs() < 0.002 && (falling + 0.46).abs() < 0.01, "{floating} {falling}");
}

#[test]
fn a_scene_takes_sixteen_fields() {
    for (before, expected) in [(15, 0.1), (16, 0.)] {
        let idle = ".drag(strength: 0), ".repeat(before);
        let document = compile(&format!(
            "state ball = \"ball\"
            Scene3D(gravity: [0, 0, 0], shadows: false, fields: [{idle} .wind(vector: [1, 0, 0])]) {{
                Mesh(.sphere).body3d(.dynamic).id(\"ball\")
            }}.frame(width: 64, height: 64)"
        ));
        let mut stage = Stage::new(&document);
        stage.run(6, false);
        assert_eq!(stage.velocity(0), [expected, 0., 0.]);
    }
}

#[test]
fn a_platform_on_a_looping_path_comes_back_to_its_start() {
    let document = compile(
        r#"state lift = "lift"
        state rider = "rider"
        Scene3D(gravity: [0, -10, 0], shadows: false) {
            Mesh(.box).size([3, 0.2, 3]).position([-6, 0.1, 0]).body3d(.kinematic, velocity: [0, 0, 1.2])
                .move([0, 0, 1.2], wrap: [-6, 6]).id("lift")
            Mesh(.box).size(0.5).position([-6, 0.45, 0]).body3d(.dynamic, friction: 1).id("rider")
        }.frame(width: 64, height: 64)"#,
    );
    for ticking in [false, true] {
        let mut stage = Stage::new(&document);
        stage.run(240, ticking);
        let rider = stage.position(1);
        assert!(
            (4. ..5.).contains(&rider[2]) && rider[1] > 0.4,
            "the platform carries its rider: {rider:?}"
        );
        stage.run(240, ticking);
        let (drawn, body, rider) = (stage.center(0), stage.position(0), stage.position(1));
        assert!(
            (drawn[2] + 2.4).abs() < 0.05,
            "drawn at {drawn:?}, ticking {ticking}"
        );
        assert!(
            (body[2] + 2.4).abs() < 0.05,
            "solid at {body:?}, ticking {ticking}"
        );
        assert!(rider[2] > 4., "the way back throws nobody: {rider:?}");
    }
}

#[test]
fn a_platform_in_a_scaled_group_wraps_without_a_velocity_spike() {
    let document = compile(
        r#"state lift = "lift"
        Scene3D(gravity: [0, 0, 0], shadows: false) {
            Group {
                Mesh(.box).body3d(.kinematic, velocity: [0, 0, 1.2])
                    .move([0, 0, 1.2], wrap: [-6, 6]).id("lift")
            }.scale([1, 1, 0.25])
        }.frame(width: 64, height: 64)"#,
    );
    for ticking in [false, true] {
        let mut stage = Stage::new(&document);
        stage.run(295, ticking);
        assert!(stage.position(0)[2] > 1.4);
        for _ in 0..12 {
            stage.run(1, ticking);
            let velocity = stage.velocity(0)[2];
            assert!(velocity.abs() < 1., "velocity {velocity}, ticking {ticking}");
        }
        assert!(stage.position(0)[2] < -1.4);
    }
}
