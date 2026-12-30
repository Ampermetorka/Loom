#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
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
        self.frame(0.);
    }

    fn frame(&mut self, dt: f64) -> loom_scene_3d::Frame<'_> {
        let root = self.session.instances().iter().position(|e| e.kind == 24).unwrap();
        self.scene.frame_session(&self.session, 1, root, dt, [64.; 2], &mut NoPhysics, &mut Rest).unwrap()
    }

    fn sculpt(&mut self, name: usize, place: [f64; 2], radius: f64, amount: f64) -> bool {
        let numbers = [place[0], place[1], radius, amount].map(Value::Double);
        let args: Vec<_> = [self.session.state()[name]].into_iter().chain(numbers).collect();
        self.scene.world_action(self.session.values(), "g3d.sculpt", &args)
    }

    fn ask(&mut self, name: &str, id: usize, numbers: &[f64]) -> GameAnswer {
        let numbers = numbers.iter().map(|&n| Value::Double(n));
        let args: Vec<_> = numbers.chain([self.session.state()[id]]).collect();
        self.scene.world_query(self.session.values(), name, &args).unwrap()
    }

    fn height(&mut self, id: usize, x: f64, z: f64) -> f64 {
        let GameAnswer::Height(height) = self.ask("g3d.height", id, &[x, z]) else { panic!() };
        height
    }

    fn parts(&mut self) -> (Vec<*const loom_raster_3d::Vertex>, f32) {
        let frame = self.frame(0.);
        let top = frame.snapshot.at(0).unwrap().1.bounds.unwrap().hi[1];
        (frame.picture.instances.iter().map(|part| part.mesh.vertices().as_ptr()).collect(), top)
    }
}

#[test]
fn a_brush_moves_the_ground_under_the_bodies_at_once() {
    let document = compile(
        r#"state floor = "floor"
        state ball = "ball"
        state nobody = "nobody"
        Scene3D(shadows: false) {
            Terrain(size: [64, 8], height: .flat(1), style: .blocks).body3d().id("floor")
            Mesh(.sphere).size(1).position([0, 4, 0]).body3d(.dynamic).id("ball")
        }.frame(width: 64, height: 64)"#,
    );
    let mut stage = Stage::new(&document);
    fn rest(stage: &mut Stage<'_>) -> f32 {
        let lively = (0..210).map(|_| stage.frame(1. / 60.).lively).last();
        assert_eq!(lively, Some(false));
        ball(stage)
    }
    fn ball(stage: &mut Stage<'_>) -> f32 {
        let GameAnswer::Body(ball) = stage.ask("g3d.body", 1, &[]) else { panic!() };
        ball.position[1]
    }
    fn hit(stage: &mut Stage<'_>) -> f64 {
        let GameAnswer::Ray { point, .. } = stage.ask("g3d.raycast", 0, &[1., 5., 0., 1., -5., 0.]) else { panic!() };
        point[1]
    }
    let mut old = rest(&mut stage);
    assert!((old - 1.5).abs() < 0.03, "{old}");
    for (name, radius, amount) in [(2, 5., 1.), (1, 5., 1.), (0, 5., f64::NAN), (0, 5., 0.), (0, 0., 1.)] {
        assert!(!stage.sculpt(name, [0.; 2], radius, amount));
    }
    assert!(!stage.frame(1. / 60.).lively);
    assert_eq!(hit(&mut stage), 1.);
    for (amount, rise, ground) in [(-1., 0., 0.), (2., 2., 2.)] {
        assert!(stage.sculpt(0, [0.; 2], 5., amount));
        assert_eq!([hit(&mut stage), stage.height(0, 0., 0.)], [ground; 2]);
        assert_eq!(ball(&mut stage), old + rise);
        old = rest(&mut stage);
        assert!((old - ground as f32 - 0.5).abs() < 0.08, "{old}");
    }
}

#[test]
fn only_the_changed_parts_of_a_terrain_are_made_anew_and_the_change_stays() {
    let document = compile(
        r##"state x = 3.0
        state level = 0.0
        state ridge = "ridge"
        Scene3D(camera: .ortho(size: 10, position: [3, 10, 0.01], target: [3, 0, 0]), shadows: false) {
            Terrain(size: [128, 32], height: .flat(level), colors: [[0, "#00ff00"], [1, "#ff0000"]])
                .position([x, 0, 0]).scale([1, 2, 1]).id("ridge")
        }.frame(width: 64, height: 64)"##,
    );
    let mut stage = Stage::new(&document);
    let mut renderer = loom_raster_3d::Renderer::default();
    let mut is_red = |stage: &mut Stage<'_>| {
        let pixels = renderer.draw(stage.frame(0.).picture, 64, 64).unwrap().pixels;
        let middle = (32 * 64 + 32) * 4;
        pixels[middle] > pixels[middle + 1]
    };
    let (flat, top) = stage.parts();
    assert_eq!((flat.len(), top, is_red(&mut stage)), (4, 0., false));
    assert!(stage.sculpt(2, [3., 0.], 4., 2.));
    assert_eq!([3., 5., 7.].map(|x| stage.height(2, x, 0.)), [2., 1., 0.]);
    let (raised, top) = stage.parts();
    assert_eq!([0, 1, 2, 3].map(|i| raised[i] == flat[i]), [true, false, false, true]);
    assert_eq!((top, is_red(&mut stage)), (2., true));
    stage.set(0, 4.);
    assert_eq!(stage.parts(), (raised, 2.));
    assert_eq!(stage.height(2, 4., 0.), 2.);
    stage.set(1, 0.5);
    assert_eq!((stage.height(2, 4., 0.), stage.parts().1, is_red(&mut stage)), (1., 1., false));
}
