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

#[test]
fn sculpt_matches_latest_samples_at_untrusted_cap() {
    use loom_terrain_particles::terrain::{Brush, Grid, GridParams, sculpt};
    use loom_terrain_particles::tiles::{Tile, TileScratch};
    use loom_terrain_particles::{Mesh, Vertex};

    for (style, blocks) in [("smooth", false), ("blocks", true)] {
        let document = compile(&format!(
            r#"state ridge = "ridge"
Scene3D(camera: .ortho) {{
    Terrain(size: [200, 111], height: .flat(1), style: .{style}).id("ridge")
}}.frame(width: 400, height: 300)"#
        ));
        let session = Session::open(
            decode(&document, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap();
        let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
        let mut scene = DocumentScene::new(Trust::Untrusted);
        let initial = scene
            .frame_session(&session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert_eq!(initial.picture.instances.len(), 16, "{style}");
        let bounds = initial.snapshot.at(0).unwrap().1.bounds.unwrap();
        assert_eq!(bounds.lo[0], -64.);
        assert_eq!(bounds.hi[0], 64.);

        let params = GridParams {
            width: 128,
            depth: 111,
            cell: 1.,
            step: 0.5,
            blocks,
            stops: &[],
            steep: None,
        };
        let mut heights = vec![1.0_f32; 129 * 112];
        let mut dirty = Vec::new();
        for amount in [2., -1., 3.] {
            let args = [
                session.state()[0],
                Value::Double(-32.),
                Value::Double(-23.5),
                Value::Double(3.),
                Value::Double(amount),
            ];
            assert!(scene.world_action(session.values(), "g3d.sculpt", &args));
            let brush = Brush {
                center: [-32., -23.5],
                radius: 3.,
                amount: amount as f32,
                scale_y: 1.,
                local_min: [-35., -26.5],
                local_max: [-29., -20.5],
                world_x: [1., 0., 0., 0.],
                world_z: [0., 0., 1., 0.],
            };
            dirty.clear();
            sculpt(params, &mut heights, brush, &mut dirty).unwrap();
        }
        let frame = scene
            .frame_session(&session, 1, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert_eq!(frame.picture.instances.len(), 16, "{style}");
        let grid = Grid::new(params, &heights).unwrap();
        let mut scratch = TileScratch::default();
        let mut expected = Mesh::default();
        for (index, instance) in frame.picture.instances.iter().enumerate() {
            Tile::new(&grid, index).unwrap().mesh(&mut scratch, &mut expected).unwrap();
            let actual_verts: Vec<Vertex> = instance
                .mesh
                .vertices()
                .iter()
                .map(|v| Vertex::from_packed(v.position, Vertex::pack_normal(v.normal), v.color))
                .collect();
            assert_eq!(actual_verts, expected.vertices, "{style} chunk {index}");
            assert_eq!(instance.mesh.indices(), expected.indices.as_slice(), "{style} chunk {index}");
            assert_eq!(instance.mesh.indices().len() / 3, expected.triangles(), "{style} chunk {index}");
        }
    }
}

#[test]
fn continuous_brush_updates_both_terrains() {
    let document = compile(
        r#"state a = "a"
state b = "b"
Scene3D(camera: .ortho) {
    Terrain(size: [64, 64]).id("a")
    Terrain(size: [64, 64]).id("b")
}.frame(width: 64, height: 64)"#,
    );
    let mut stage = Stage::new(&document);
    let before = stage.parts().0;
    assert_eq!(before.len(), 8);
    assert!(stage.sculpt(1, [0., 0.], 3., 1.));
    for _ in 0..8 {
        assert!(stage.sculpt(0, [0., 0.], 3., 0.02));
        stage.frame(1. / 120.);
    }
    let after = stage.parts().0;
    assert_ne!(after[4], before[4]);
    assert!((stage.height(1, 0., 0.) - 1.).abs() < 1e-4);
    assert!((stage.height(0, 0., 0.) - 0.16).abs() < 1e-3);
}

#[test]
fn a_large_terrain_carries_bodies_from_the_first_step_in_all_its_parts() {
    let document = compile(
        r#"state ridge = "ridge"
state ball = "ball"
Scene3D(camera: .ortho, shadows: false) {
    Terrain(size: [256, 256], height: .noise(seed: 2, amplitude: 0)).body3d().id("ridge")
    Mesh(.sphere).size(1).position([100, 2, 100]).body3d(.dynamic).id("ball")
}.frame(width: 64, height: 64)"#,
    );
    let mut stage = Stage::new(&document);
    let ground = |stage: &mut Stage<'_>, [x, z]: [f64; 2]| {
        let GameAnswer::Ray { point, .. } = stage.ask("g3d.raycast", 0, &[x, 5., z, x, -5., z])
        else {
            panic!("{x} {z}")
        };
        point[1]
    };
    let parts = [-112., -80., -48., -16., 16., 48., 80., 112.];
    for place in parts.into_iter().flat_map(|x| parts.map(|z| [x, z])) {
        assert_eq!(ground(&mut stage, place), 0., "{place:?}");
    }
    assert!(stage.sculpt(0, [112.; 2], 1., 2.));
    assert!((ground(&mut stage, [112.; 2]) - 2.).abs() < 1e-3);
    for _ in 0..120 {
        stage.frame(1. / 60.);
    }
    let GameAnswer::Body(ball) = stage.ask("g3d.body", 1, &[]) else {
        panic!()
    };
    assert!((ball.position[1] - 0.5).abs() < 0.03, "{:?}", ball.position);
}

#[test]
fn terrain_picks_and_queries_match_sculpted_samples() {
    let document = compile(
        r#"state ridge = "ridge"
Scene3D(camera: .ortho(size: 10, position: [1, 8, 0.001], target: [1, 0, 0])) {
    Terrain(size: [65, 33], height: .flat(3)).id("ridge")
}.frame(width: 100, height: 100)"#,
    );
    let mut stage = Stage::new(&document);
    assert_eq!(stage.height(0, 0., 0.), 3.);
    let (id, point) = stage.scene.pointer_hit([32., 32.], false).unwrap();
    assert_eq!(id, "ridge");
    assert!((point[0] - 1.).abs() < 1e-2 && (point[1] - 3.).abs() < 1e-4 && point[2].abs() < 1e-2, "{point:?}");
    assert!(stage.sculpt(0, [0.5, 0.5], 1., 2.));
    assert_eq!(stage.height(0, 0.5, 0.5), 5.);
}


#[test]
fn an_untrusted_scene_keeps_its_first_terrain_only() {
    let document = compile(
        r#"state first = "first"
state second = "second"
Scene3D(camera: .ortho) {
    Terrain(size: [256, 256], height: .flat(1)).id("first")
    Terrain(size: [32, 32], height: .flat(2)).id("second")
}.frame(width: 64, height: 64)"#,
    );
    for (trust, places) in [(Trust::App, [Some(1.), Some(2.)]), (Trust::Untrusted, [Some(1.), None])] {
        let mut stage = Stage::new(&document);
        stage.scene = DocumentScene::new(trust);
        stage.frame(0.);
        let height = |id: usize| {
            let args = [Value::Double(0.), Value::Double(0.), stage.session.state()[id]];
            match stage.scene.world_query(stage.session.values(), "g3d.height", &args) {
                Some(GameAnswer::Height(height)) => Some(height),
                _ => None,
            }
        };
        assert_eq!([0, 1].map(height), places, "{trust:?}");
    }
}
