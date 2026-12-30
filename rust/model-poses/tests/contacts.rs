#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_model_poses::Model;
use loom_raster_3d::{Renderer, math::transform};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, Matrix, ModelBuilder, NoPhysics, Rest, Trust, demo_model};

fn rigid() -> Vec<u8> {
    let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let mut words = vec![0x334d_4754, 1, 1, 0, 1];
    words.extend(floats(&[1., 1., 1., 1., 0., 1.]));
    words.extend([u32::MAX, 1, 1, 4, 2, 3, 0]);
    words.extend(floats(&[-0.4, 0., -0.4, 0.4, 0., 0.4, 0.4, 1.7, 0.4, -0.4, 1.7, -0.4]));
    words.extend(floats(&[0.7, 0., -0.7].repeat(4)));
    words.extend(floats(&[0., 0., 1., 0., 1., 1., 0., 1.]));
    words.extend([0, 1, 2, 0, 2, 3]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

struct Stage {
    session: Session<'static>,
    scene: DocumentScene,
    root: usize,
    size: [usize; 2],
    renderer: Renderer,
    pixels: Vec<u8>,
    view_proj: Matrix,
    contacts: usize,
    is_lively: bool,
}

impl Stage {
    fn new(source: &str, size: [usize; 2]) -> Self {
        let libraries = Libraries::standard();
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap().leak();
        let document = decode(bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        let mut scene = DocumentScene::new(Trust::App);
        for (name, bytes) in [("rig.glb", demo_model(true)), ("rigid", rigid())] {
            let model = loom_model_payload::decode(&bytes, Trust::App.payload_limits()).unwrap();
            let model = Model::build(&model, Trust::App).unwrap();
            assert_eq!(model.joints.is_empty(), name == "rigid");
            scene.model_resource(name, Some(model)).unwrap();
        }
        Self {
            session,
            scene,
            root,
            size,
            renderer: Renderer::default(),
            pixels: Vec::new(),
            view_proj: Matrix::default(),
            contacts: 0,
            is_lively: false,
        }
    }

    fn draw(&mut self, elapsed: f64) -> Vec<u8> {
        let [width, height] = self.size;
        let size = [width as f32, height as f32];
        let frame =
            self.scene.frame_session(&self.session, 1, self.root, elapsed, size, &mut NoPhysics, &mut Rest).unwrap();
        self.is_lively = frame.lively;
        self.contacts = frame.light.contacts.len();
        self.view_proj = frame.picture.view.view_proj;
        self.pixels = self.renderer.draw(frame.picture, width, height).unwrap().pixels.to_vec();
        self.pixels.clone()
    }

    fn set(&mut self, slot: u32, value: Input<'_>) -> Vec<u8> {
        self.session.step(&[Event::Set(SlotId(slot), value)]).unwrap();
        self.draw(0.)
    }

    fn luma(&self, [x, y, z]: [f32; 3]) -> f64 {
        let [width, height] = self.size.map(|side| side as f32);
        let [x, y, _, w] = transform(self.view_proj, [x, y, z, 1.]);
        let (x, y) = ((x / w + 1.) * width / 2., (1. - y / w) * height / 2.);
        let i = (y as usize * self.size[0] + x as usize) * 4;
        self.pixels[i..i + 3].iter().map(|&v| f64::from(v)).sum()
    }
}

fn at(pixels: &[u8], x: usize, y: usize) -> u8 {
    pixels[(y * 100 + x) * 4]
}

#[test]
fn a_model_darkens_the_ground_under_its_feet_beside_the_shadow_of_the_sun() {
    let scene = |arguments: &str| {
        let mut stage = Stage::new(
            &format!(
                r##"Scene3D(camera: .perspective(fov: 40, position: [0, 9, 9], target: [0, 0, 0]),
                        background: "#000000"{arguments}) {{
                    Light(.ambient, intensity: 0.5)
                    Light(.directional, intensity: 1, direction: [1, -1, 0])
                    Mesh(.plane).size([30, 1, 30]).color("#707070")
                    Mesh(.box).size([2, 2, 2]).position([-3, 1, 0]).color("#707070")
                    Model("rig.glb").play("idle").speed(0).position([3, 0, 0]).id("hero")
                }}.frame(width: 240, height: 180)"##
            ),
            [240, 180],
        );
        stage.draw(0.);
        stage
    };
    let (shade, open, foot) = ([-1.1, 0., 0.3], [0., 0., 3.], [2.72, 0., 0.1]);
    let plain = scene(", contactShadows: false");
    let strong = scene(", shadowStrength: 1, shadowAmbient: 0.3");
    let contact = scene("");
    assert!(plain.luma(shade) < plain.luma(open) * 0.9);
    assert!(strong.luma(shade) < plain.luma(shade) * 0.6);
    assert!((strong.luma(open) - plain.luma(open)).abs() <= 6.);
    assert!(contact.luma(foot) < plain.luma(foot) * 0.95, "{} {}", contact.luma(foot), plain.luma(foot));
}

#[test]
fn the_shadow_of_a_lamp_follows_it_only_on_surfaces_that_receive_shadows() {
    let mut stage = Stage::new(
        r##"
        state contacts = false
        state receives = true
        state lightX = -1.5
        Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: false, contactShadows: contacts) {
            Light(.point, intensity: 1.5, range: 8).position([lightX, 1.8, 0])
            Mesh(.plane).size([3.6, 1, 3.6]).color("#ffffff").receiveShadow(receives)
            Model("rig.glb").material(.unlit("#cccccc")).move([0, 0, 18])
        }.frame(width: 100, height: 100)
        "##,
        [100; 2],
    );
    let plain = stage.draw(0.);
    let shaded = stage.set(0, Input::Bool(true));
    assert!(at(&plain, 75, 50) > 70);
    assert_eq!(at(&shaded, 75, 50), 0);
    assert!(at(&shaded, 75, 77) > 10 && at(&shaded, 75, 77) < at(&plain, 75, 77) - 10);
    assert!(at(&shaded, 24, 50) > 150);
    assert!(at(&shaded, 41, 50) < at(&plain, 41, 50) - 25);
    assert!(plain.chunks(4).zip(shaded.chunks(4)).all(|(a, b)| a[3] == b[3]));
    assert!(stage.set(1, Input::Bool(false)) == plain);
    stage.set(1, Input::Bool(true));
    let reversed = stage.set(2, Input::Double(1.5));
    assert_eq!(at(&reversed, 24, 50), 0);
    assert!(at(&reversed, 75, 50) > 150);
    assert!(at(&stage.draw(0.1), 24, 50) > 70);
}

#[test]
fn a_shadow_under_a_model_follows_it_and_clears_when_disabled() {
    let mut stage = Stage::new(
        r##"
        state x = -1.0
        state contacts = false
        state linearLight = false
        state casts = true
        state shown = true
        Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: false, contactShadows: contacts, linear: linearLight) {
            Light(.ambient, intensity: 1)
            Mesh(.plane).size([4, 1, 4]).color("#ffffff").receiveShadow(false)
            Model("rig.glb").position([x, 0, 0]).visible(shown).castShadow(casts)
        }.frame(width: 100, height: 100)
        "##,
        [100; 2],
    );
    let [x, contacts, linear_light, casts, shown] = [0, 1, 2, 3, 4];
    let plain = stage.draw(0.);
    let shaded = stage.set(contacts, Input::Bool(true));
    assert!(at(&shaded, 15, 50) < 220);
    assert_eq!(at(&shaded, 84, 50), 255);
    assert!(!stage.is_lively);
    for slot in [contacts, casts] {
        assert!(stage.set(slot, Input::Bool(false)) == plain, "{slot}");
        assert!(stage.set(slot, Input::Bool(true)) == shaded, "{slot}");
    }
    let linear = stage.set(linear_light, Input::Bool(true));
    assert!(stage.set(contacts, Input::Bool(false)) == linear);
    stage.set(linear_light, Input::Bool(false));
    stage.set(contacts, Input::Bool(true));
    let moved = stage.set(x, Input::Double(1.));
    assert_eq!(at(&moved, 15, 50), 255);
    assert!(at(&moved, 84, 50).abs_diff(at(&shaded, 15, 50)) <= 1);
    let hidden = stage.set(shown, Input::Bool(false));
    assert!(hidden.iter().all(|&v| v == 255));
    assert!(stage.set(contacts, Input::Bool(false)) == hidden);
    stage.renderer.release();
    assert!(stage.renderer.bytes() < 1000);
}

#[test]
fn only_the_four_closest_models_with_joints_cast_around_the_camera_target() {
    let mut stage = Stage::new(
        r##"
        state center = 0.0
        Scene3D(camera: .ortho(size: 10, position: [center, 10, 0], target: [center, 0, 0])) {
            Light(.ambient, intensity: 1)
            Mesh(.plane).size([20, 1, 10]).color("#ffffff")
            Model("rig.glb").visible(false)
            Model("rig.glb").scale(0.001)
            Model("rig.glb").castShadow(false)
            Model("rigid")
            for i in range(5) key i {
                Model("rig.glb").position([i * 2 - 5, 0, 0])
            }
        }.frame(width: 120, height: 100)
        "##,
        [120, 100],
    );
    let cast =
        |pixels: Vec<u8>, start: usize| std::array::from_fn(|i| pixels[(50 * 120 + start + i * 20 + 3) * 4] < 220);
    assert_eq!(cast(stage.draw(0.), 10), [false, true, true, true, true]);
    assert_eq!(cast(stage.set(0, Input::Double(-2.)), 30), [true, true, true, true, false]);
}

#[test]
fn a_model_with_joints_casts_under_the_sun_alone() {
    let mut stage = Stage::new(
        r##"
        Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: false) {
            Light(.directional, intensity: 1, direction: [0, -1, 0])
            Model("rig.glb")
        }.frame(width: 100, height: 100)
        "##,
        [100; 2],
    );
    stage.draw(0.);
    assert_eq!(stage.contacts, 1);
}

#[test]
fn a_linear_scene_keeps_a_playing_model_in_its_rest_pose() {
    let rig = demo_model(true);
    let rig = loom_model_payload::decode(&rig, Trust::App.payload_limits()).unwrap();
    let clip = Model::build(&rig, Trust::App).unwrap().clips[0].clone();
    for (clip, is_linear) in [(&*clip, true), ("walk", true), ("walk", false)] {
        let mut stage = Stage::new(
            &format!(
                r#"Scene3D(camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0]), shadows: false, linear: {is_linear}) {{
                    Model("rig.glb").play("{clip}")
                }}.frame(width: 40, height: 40)"#
            ),
            [80; 2],
        );
        let first = stage.draw(0.);
        assert!(first.iter().any(|&byte| byte != 0));
        for _ in 0..4 {
            stage.draw(0.05);
        }
        assert_eq!(stage.pixels == first, is_linear, "{clip}");
    }
}
