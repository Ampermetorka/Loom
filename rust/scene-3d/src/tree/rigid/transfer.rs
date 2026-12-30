use super::*;
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Value},
    session::{Event, Input, Session},
};

fn compile(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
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

struct Stage<'a> {
    scene: DocumentScene,
    session: Session<'a>,
    root: usize,
}

impl<'a> Stage<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        let document = decode(bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = session
            .instances()
            .iter()
            .position(|e| e.kind == 24)
            .unwrap();
        let mut stage = Self {
            scene: DocumentScene::new(Trust::App),
            session,
            root,
        };
        stage.frame(0.);
        stage
    }

    fn frame(&mut self, dt: f64) {
        self.scene
            .frame_session(
                &self.session,
                1,
                self.root,
                dt,
                [400., 300.],
                &mut NoPhysics,
                &mut Rest,
            )
            .unwrap();
    }

    fn bodies(&self) -> &Bodies {
        &self.scene.driver.scene.data.bodies
    }

    fn counts(&self) -> (usize, usize) {
        let bodies = self.bodies();
        (
            bodies.world.as_ref().unwrap().step_count,
            bodies.reports.collections,
        )
    }

    fn measure(&mut self) {
        self.frame(1. / 60.);
        for step in 1..=20 {
            let (done, asked) = self.counts();
            self.frame(1. / 60.);
            assert_eq!(self.counts(), (done + 1, asked + 1), "step {step}");
        }
    }

    fn body(&mut self, slot: usize) -> BodyState {
        let Some(GameAnswer::Body(body)) = self.scene.world_query(
            self.session.values(),
            "g3d.body",
            &self.session.state()[slot..=slot],
        ) else {
            panic!("missing body at slot {slot}")
        };
        body
    }
}

#[test]
fn a_field_collects_the_world_once_each_step() {
    let names: String = (0..120)
        .map(|i| format!("state n{i} = \"b{i}\"\n"))
        .collect();
    let boxes: String = (0..120)
        .map(|i| {
            format!(
                "Mesh(.box).size(0.5).position([{}, 3, {}]).body3d(.dynamic).id(\"b{i}\")\n",
                i % 12 - 6,
                i / 12 - 5
            )
        })
        .collect();
    let bytes = compile(&format!(
        "{names}Scene3D(camera: .perspective(position: [0, 8, 12], target: [0, 0, 0]), fields: [.wind(vector: [4, 0, 0])]) {{\n{boxes}}}.frame(height: 300)"
    ));
    let mut stage = Stage::open(&bytes);
    assert_eq!(stage.bodies().fields.len(), 1);
    stage.measure();
    for i in 0..120 {
        assert!(stage.body(i).velocity[0] > 0.5, "b{i}");
    }
}

#[test]
fn moving_platforms_collect_the_world_once_each_step() {
    let names: String = (0..40)
        .map(|i| format!("state n{i} = \"p{i}\"\n"))
        .collect();
    let platforms:String=(0..40).map(|i|format!("Mesh(.box).size([0.8, 0.2, 0.8]).position([{}, lift, {}]).animation(1).body3d(.kinematic).id(\"p{i}\")\n",i%8,i/8)).collect();
    let bytes = compile(&format!(
        "state lift = 0\n{names}Scene3D(camera: .perspective(position: [0, 8, 12], target: [0, 0, 0])) {{\n{platforms}}}.frame(height: 300)"
    ));
    let mut stage = Stage::open(&bytes);
    stage
        .session
        .step(&[Event::Set(SlotId(0), Input::Int(4))])
        .unwrap();
    stage.frame(0.);
    stage.measure();
    for _ in 0..120 {
        stage.frame(1. / 60.);
    }
    for i in 0..40 {
        let y = stage.body(i + 1).position[1];
        assert!((y - 4.).abs() <= 0.01, "p{i} at {y}");
    }
}

#[test]
fn the_watchdog_leaves_a_sculpted_ridge_waiting_until_the_scene_resumes() {
    let bytes = compile(
        r#"state gust = 0
        state name = "ridge"
        Scene3D(gust: gust, shadows: false) {
            Terrain(size: [96, 96], height: .flat(0)).body3d().id("ridge")
        }.frame(width: 400, height: 300)"#,
    );
    let mut stage = Stage::open(&bytes);
    let top = |stage: &Stage<'_>| {
        let scene = &stage.scene.driver.scene;
        scene.snapshot().at(0).unwrap().1.bounds.unwrap().hi[1]
    };
    assert_eq!(top(&stage), 0.);
    let args = [
        stage.session.state()[1],
        Value::Int(0),
        Value::Int(0),
        Value::Int(5),
        Value::Int(2),
    ];
    assert!(
        stage
            .scene
            .world_action(stage.session.values(), "g3d.sculpt", &args)
    );
    stage
        .scene
        .driver
        .scene
        .bodies()
        .watchdog()
        .record(1., 0., 1);
    for _ in 0..2 {
        stage.frame(1. / 120.);
        assert!(stage.bodies().world.as_ref().unwrap().watchdog.paused);
        assert_eq!(top(&stage), 0.);
    }
    stage
        .session
        .step(&[Event::Set(SlotId(0), Input::Int(1))])
        .unwrap();
    stage.frame(1. / 120.);
    assert_eq!(top(&stage), 2.);
}
