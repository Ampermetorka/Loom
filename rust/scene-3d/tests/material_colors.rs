#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_model_payload::{Material, Mesh, Model, Texture, Words};
use loom_raster_3d::Renderer;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, ModelAsset, NoPhysics, Rest, Trust};

const NAMES: [&str; 5] = [" Hood.001", "coat", "Skin.Face", "skin.hand", "skinny"];
const COLORS: [[u8; 4]; 5] =
    [[200, 100, 50, 255], [255, 255, 255, 128], [1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255]];

fn figure() -> ModelAsset<'static> {
    let words = |values: Vec<u32>| {
        let bytes: Vec<_> = values.into_iter().map(u32::to_le_bytes).collect();
        Words::from_little_endian_words(bytes.leak())
    };
    let floats = |values: Vec<f32>| words(values.into_iter().map(f32::to_bits).collect());
    let materials = NAMES.iter().zip(COLORS).enumerate().map(|(i, (name, color))| Material {
        surface: Default::default(),
        normal: None,
        finish: None,
        name,
        color: color.map(|part| f32::from(part) / 255.),
        metalness: 0.,
        roughness: 1.,
        texture: if i == 0 { 0 } else { -1 },
        lighting: 4,
        double_sided: true,
    });
    let meshes = (0..6).map(|i| {
        let x = i as f32;
        Mesh {
            colors: &[],
            targets: Vec::new(),
            morph_weights: words(Vec::new()),
            name: "part",
            joint_indices: &[],
            joint_weights: words(Vec::new()),
            cards: words(Vec::new()),
            positions: floats(vec![x, 0., 0., x + 1., 0., 0., x + 1., 1., 0., x, 1., 0.]),
            normals: floats([0., 0., 1.].repeat(4)),
            texcoords: floats(vec![0.5; 8]),
            material: if i == 5 { -1 } else { i },
            indices: words(vec![0, 1, 2, 0, 2, 3]),
        }
    });
    let texture = Texture { width: 1, height: 1, rgba: &[255, 255, 0, 255] };
    let model = Model::rigged(materials.collect(), vec![texture], meshes.collect(), Vec::new(), Vec::new());
    ModelAsset::prepare(Box::leak(Box::new(model)), Trust::App).unwrap()
}

struct Stage {
    session: Session<'static>,
    scene: DocumentScene,
}

impl Stage {
    fn new(look: &str) -> Self {
        let source = format!(
            "state isLinear = false state isDressed = true
            Scene3D(camera: .ortho(size: 6, position: [3, 0.5, 5], target: [3, 0.5, 0]), shadows: false, linear: isLinear) {{
                Model(\"figure\"){look}
            }}.frame(width: 60, height: 60)"
        );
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
        let document = loom_compiler::compile(&source, &options).unwrap().document.encoded().unwrap().leak();
        let document = decode(document, DecodeProfile::Bundled).unwrap();
        let mut scene = DocumentScene::new(Trust::App);
        scene.model_asset("figure", Some(figure())).unwrap();
        Self { session: Session::open(document, loom_runtime::model::Trust::App).unwrap(), scene }
    }

    fn set(&mut self, state: u32, value: bool) {
        self.session.step(&[Event::Set(SlotId(state), Input::Bool(value))]).unwrap();
    }

    fn colors(&mut self) -> [[u8; 4]; 6] {
        let root = DocumentScene::containers(&self.session, 0, None, 1)[0];
        let frame = self.scene.frame_session(&self.session, 1, root, 0., [60.; 2], &mut NoPhysics, &mut Rest).unwrap();
        let pixels = Renderer::default().draw(frame.picture, 60, 60).unwrap().pixels.to_vec();
        let parts = &frame.picture.instances;
        std::array::from_fn(|i| {
            let [r, g, b, a] = parts[i].color.to_le_bytes();
            let shown = if parts[i].surface.texture.is_some() { [r, g, 0, a] } else { [r, g, b, a] };
            if a == 255 && i < NAMES.len() {
                assert_eq!(pixels[(30 * 60 + i * 10 + 5) * 4..][..4], shown);
            }
            shown
        })
    }
}

#[test]
fn the_materials_of_a_model_take_their_colors_by_name() {
    let own = [[200, 100, 0, 255], COLORS[1], COLORS[2], COLORS[3], COLORS[4], [255; 4]];
    let with = |changes: &[(usize, [u8; 4])]| {
        let mut all = own;
        for &(i, color) in changes {
            all[i] = color;
        }
        all
    };
    let (ink, gold) = ([16, 32, 48, 255], [192, 128, 64, 255]);
    for (look, expected) in [
        ("", own),
        (r##".materialColors(["HOOD.7": "#102030"])"##, with(&[(0, [16, 32, 0, 255])])),
        (r##".materialColors(["hood": ["color": "#102030", "texture": false]])"##, with(&[(0, ink)])),
        (r##".materialColors(["coat": "#102030"])"##, with(&[(1, [16, 32, 48, 128])])),
        (
            r##".materialColors(["skin.*": "#102030", "skin.hand": "#c08040", "*": "#ffffff"])"##,
            [[255, 255, 0, 255], [255, 255, 255, 128], ink, gold, [255; 4], [255; 4]],
        ),
        (
            r##".materialColors(["skin.face": "#ffffff", "skin.hand": ["color": "#ffffff", "tint": true]]).color("#c08040")"##,
            [[150, 50, 0, 255], [192, 128, 64, 128], [255; 4], gold, [5, 4, 2, 255], gold],
        ),
    ] {
        assert_eq!(Stage::new(look).colors(), expected, "{look}");
    }
}

#[test]
fn new_material_colors_show_at_once_and_a_linear_scene_has_none() {
    let mut stage = Stage::new(r##".materialColors(isDressed ? ["coat": "#102030"] : ["skinny": "#c08040"])"##);
    let dressed = stage.colors();
    assert_eq!((dressed[1], dressed[4]), ([16, 32, 48, 128], COLORS[4]));
    stage.set(0, true);
    assert_eq!(stage.colors()[1], COLORS[1]);
    stage.set(0, false);
    assert_eq!(stage.colors(), dressed);
    stage.set(1, false);
    let changed = stage.colors();
    assert_eq!((changed[1], changed[4]), (COLORS[1], [192, 128, 64, 255]));
}
