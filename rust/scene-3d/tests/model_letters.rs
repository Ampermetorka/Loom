#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_model_payload::{Material, Mesh, Model, Surface, Texture, Words};
use loom_raster_3d::Renderer;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, ModelAsset, NoPhysics, Rest, Trust};

const BLACK: [u8; 4] = [0, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const NAMED: &str = r##"Light(.ambient, intensity: 0)
    Model("model").material(.glyphs("#ffffff", alphabet: "A", grain: 0, inkFloor: 0.5, alphabets: ["TRIM.002": "B"]))
        .materialColors(["trim": "#ff0000"])"##;

fn material(name: &'static str) -> Material<'static> {
    Material {
        surface: Surface::default(),
        normal: None,
        finish: None,
        name,
        color: [1.; 4],
        metalness: 0.,
        roughness: 1.,
        texture: -1,
        lighting: 1,
        double_sided: false,
    }
}

fn quad(corners: [[f32; 3]; 4], normal: [f32; 3], material: i32) -> Mesh<'static> {
    let words = |values: Vec<u32>| {
        let bytes: Vec<_> = values.into_iter().map(u32::to_le_bytes).collect();
        Words::from_little_endian_words(bytes.leak())
    };
    let floats = |values: Vec<f32>| words(values.into_iter().map(f32::to_bits).collect());
    Mesh {
        colors: &[],
        targets: Vec::new(),
        morph_weights: words(Vec::new()),
        name: "quad",
        joint_indices: &[],
        joint_weights: words(Vec::new()),
        cards: words(Vec::new()),
        positions: floats(corners.concat()),
        normals: floats(normal.repeat(4)),
        texcoords: floats(vec![0., 0., 3., 0., 3., 3., 0., 3.]),
        material,
        indices: words(vec![0, 1, 2, 0, 2, 3]),
    }
}

fn asset(materials: Vec<Material<'static>>, meshes: Vec<Mesh<'static>>) -> ModelAsset<'static> {
    let texture = Texture { width: 2, height: 1, rgba: &[255, 0, 0, 0, 0, 255, 0, 0] };
    let model = Model::rigged(materials, vec![texture], meshes, Vec::new(), Vec::new());
    ModelAsset::prepare(Box::leak(Box::new(model)), Trust::App).unwrap()
}

fn sign(trim: Material<'static>) -> ModelAsset<'static> {
    let half = |x: f32, material| {
        quad([[x, -1., 0.], [x + 1., -1., 0.], [x + 1., 1., 0.], [x, 1., 0.]], [0., 0., 1.], material)
    };
    asset(vec![material("cloth"), trim], vec![half(-1., 0), half(0., 1)])
}

fn pond() -> ModelAsset<'static> {
    let corners = [[-10., 0., 10.], [10., 0., 10.], [10., 0., -10.], [-10., 0., -10.]];
    asset(vec![material("deep")], vec![quad(corners, [0., 1., 0.], 0)])
}

struct Stage {
    session: Session<'static>,
    scene: DocumentScene,
    renderer: Renderer,
    clocks: [bool; 2],
}

impl Stage {
    fn new(arguments: &str, nodes: &str, asset: ModelAsset<'static>) -> Self {
        let source = format!(
            r##"state step = 0
            Scene3D({arguments}, background: "#0000ff", shadows: false) {{ {nodes} }}.frame(width: 100, height: 100)"##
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
        let session = Session::open(decode(document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App);
        let mut scene = DocumentScene::new(Trust::App);
        scene.driver.glyph_mask =
            Some(|letter, [width, height], _| Some(vec![if letter == 'A' { 0 } else { 255 }; width * height]));
        scene.model_asset("model", Some(asset)).unwrap();
        Self { session: session.unwrap(), scene, renderer: Renderer::default(), clocks: [false; 2] }
    }

    fn front(nodes: &str, asset: ModelAsset<'static>) -> Self {
        let camera = "camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])";
        Self::new(&format!("{camera}, linear: step == 1, ascii: step == 9"), nodes, asset)
    }

    fn set(&mut self, step: i64) {
        self.session.step(&[Event::Set(SlotId(0), Input::Int(step))]).unwrap();
    }

    fn draw(&mut self, elapsed: f64) -> Vec<u8> {
        let root = DocumentScene::containers(&self.session, 0, None, 1)[0];
        let scene = &mut self.scene;
        let frame = scene.frame_session(&self.session, 1, root, elapsed, [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
        self.clocks = [frame.lively, frame.reads_time];
        self.renderer.draw(frame.picture, 100, 100).unwrap().pixels.to_vec()
    }

    fn halves(&mut self) -> [[u8; 4]; 2] {
        let pixels = self.draw(0.);
        [37, 62].map(|x| pixels[(50 * 100 + x) * 4..][..4].try_into().unwrap())
    }
}

#[test]
fn the_letters_of_a_model_follow_the_names_of_its_materials() {
    let mut stage = Stage::front(NAMED, sign(Material { lighting: 4, ..material("Trim.001") }));
    assert_eq!(stage.halves(), [BLACK, [128, 0, 0, 255]]);
    assert_eq!(stage.clocks, [false; 2]);
    stage.set(1);
    assert_eq!(stage.halves(), [BLACK; 2]);
    stage.set(0);
    assert_eq!(stage.halves(), [BLACK, [128, 0, 0, 255]]);
}

#[test]
fn letters_leave_out_the_glow_and_the_holes_of_a_material() {
    let nodes = r##"Light(.ambient) Model("model").material(.glyphs("#ffffff", alphabet: "B"))"##;
    let plain = || Material { texture: 0, ..material("Trim") };
    let surface = Surface { coverage: 1, cutoff: 0.5, wrap: 0b0101, emission: [0., 0., 1.], ..Surface::default() };
    for step in [0, 1, 9] {
        let [plain, rich] = [plain(), Material { surface, ..plain() }].map(|trim| {
            let mut stage = Stage::front(nodes, sign(trim));
            stage.set(step);
            stage.draw(0.)
        });
        assert_ne!(plain[(50 * 100 + 62) * 4..][..4], BLUE);
        assert!(plain == rich, "{step}");
    }
}

#[test]
fn a_new_alphabet_shows_at_once() {
    let nodes = r##"Light(.ambient, intensity: 0)
        Model("model").material(step == 0 ? .glyphs("#ffffff", alphabet: "A", grain: 0, inkFloor: 0.5)
            : step == 2 ? .glyphs("#ffffff", alphabet: "B", grain: 0, inkFloor: 0.5) : .unlit("#102030"))"##;
    let mut stage = Stage::front(nodes, sign(material("trim")));
    for (step, shown) in [(0, BLACK), (2, [128, 128, 128, 255]), (3, [16, 32, 48, 255]), (0, BLACK)] {
        stage.set(step);
        assert_eq!(stage.halves(), [shown; 2]);
    }
}

#[test]
fn a_model_keeps_its_letters_when_another_node_changes_its_own() {
    let nodes = r##"Light(.ambient, intensity: 0)
        Mesh(.box).position([0, 9, 0]).material(.glyphs("#ffffff", alphabet: step == 2 ? "A" : "B", grain: 0, inkFloor: 0.5))
        Model("model").material(.glyphs("#ffffff", alphabet: "B", grain: 0, inkFloor: 0.5))"##;
    let mut stage = Stage::front(nodes, sign(material("trim")));
    for step in [0, 2, 0] {
        stage.set(step);
        assert_eq!(stage.halves(), [[128, 128, 128, 255]; 2]);
    }
}

#[test]
fn a_model_of_water_looks_like_a_plane_of_water() {
    let stage = |node: &str| {
        let camera = "camera: .perspective(fov: 40, position: [0, 4, 8], target: [0, 0, 0])";
        let nodes = r##"Light(.ambient, intensity: 0.3)
            Light(.point, color: "#ff4000", intensity: 3, range: 6).position([0, 1.2, -3])
            Mesh(.box).size(0.5).id("buoy")"##;
        let water = r##".material(.water("#0c2030", alphabet: "B", ripples: ["buoy"])).visible(step == 0)"##;
        Stage::new(camera, &format!("{nodes} {node}{water}"), pond())
    };
    let [mut model, mut plane] = [r#"Model("model")"#, "Mesh(.plane).size([20, 1, 20])"].map(stage);
    for elapsed in [0., 0.1] {
        assert!(model.draw(elapsed) == plane.draw(elapsed));
        assert_eq!((model.clocks, plane.clocks), ([true; 2], [true; 2]));
    }
    model.set(1);
    assert_eq!(model.draw(0.)[(80 * 100 + 50) * 4..][..4], BLUE);
    assert_eq!(model.clocks, [false; 2]);
}

#[test]
fn a_scene_draws_more_letters_than_it_has_kinds_of_them() {
    let nodes = r##"Light(.ambient, intensity: 0)
        for i in range(150) key i {
            Mesh(.box).size([0.2, 0.2, 0.1]).position([(i % 15) * 0.25 - 1.75, 1.1 - floor(i / 15) * 0.25, 0])
                .material(.glyphs("#ffffff", alphabet: "B", grain: 0, inkFloor: 0.5, ink: step == 2 ? 1 + i * 0.01 : 1))
        }"##;
    let mut stage = Stage::front(nodes, pond());
    for (step, last) in [(0, [128, 128, 128, 255]), (2, BLACK), (0, [128, 128, 128, 255])] {
        stage.set(step);
        assert_eq!(stage.draw(0.)[(77 * 100 + 93) * 4..][..4], last);
    }
}

#[test]
fn a_map_of_letters_from_the_page_reaches_every_one_of_twenty_materials() {
    let names = (0..20).map(|i| &*format!("Part{i:02}.001").leak());
    let materials = names.map(material).collect();
    let square = [[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]];
    let meshes = (0..20).map(|i| quad(square, [0., 0., 1.], i)).collect();
    let looks = (0..20).map(|i| {
        let letters = "#".repeat(i % 8 + 1);
        format!(
            r#""part{i:02}": ["alphabet": "{letters}", "cutout": 0.{}]"#,
            i % 9 + 1
        )
    });
    let looks = looks.collect::<Vec<_>>().join(", ");
    let nodes = format!(
        r##"for looks in [[{looks}]] key 0 {{ Model("model").material(.glyphs("#ffffff", alphabets: looks, alphabet: "stone")) }}"##
    );
    let mut stage = Stage::front(&nodes, asset(materials, meshes));
    let root = DocumentScene::containers(&stage.session, 0, None, 1)[0];
    let frame = stage
        .scene
        .frame_session(
            &stage.session,
            1,
            root,
            0.,
            [100.; 2],
            &mut NoPhysics,
            &mut Rest,
        )
        .unwrap();
    let (picture, table) = (&frame.picture.instances, &frame.picture.detail.glyphs);
    assert_eq!(picture.len(), 20);
    for (i, instance) in picture.iter().enumerate() {
        let look = &table[instance.surface.glyph.unwrap()];
        assert_eq!(
            (look.codes.len(), look.cutout),
            (i % 8 + 1, (i % 9 + 1) as f32 / 10.),
            "{i}"
        );
    }
}

#[test]
fn the_maps_of_a_model_change_its_light_in_both_kinds_of_scene() {
    let nodes = r##"Light(.ambient, intensity: 0.35)
        Light(.directional, intensity: 1, direction: [-0.7, -0.6, -0.5])
        Model("model")"##;
    for step in [0, 1] {
        let [plain, relief, finish, flat] = [
            (None, None),
            (Some((0, 1.)), None),
            (None, Some(0)),
            (Some((0, 0.)), None),
        ]
        .map(|(normal, finish)| {
            let trim = Material {
                normal,
                finish,
                metalness: 0.5,
                roughness: 0.6,
                ..material("trim")
            };
            let mut stage = Stage::front(nodes, sign(trim));
            stage.set(step);
            stage.halves()
        });
        let apart = |other: [[u8; 4]; 2]| {
            (0..3)
                .map(|i| i32::from(plain[1][i].abs_diff(other[1][i])))
                .sum::<i32>()
        };
        assert_eq!([relief[0], finish[0], flat[0]], [plain[0]; 3], "{step}");
        assert_eq!(apart(flat), 0);
        assert!(
            apart(relief) > 9 && apart(finish) > 9,
            "{step}: {plain:?} {relief:?} {finish:?}"
        );
    }
}

#[test]
fn the_model_with_maps_that_the_mac_compares_has_colors_bumps_and_a_finish() {
    let picture = |texel: fn(usize, usize) -> [u8; 4]| {
        let rgba: Vec<_> = (0..64).flat_map(|i| texel(i % 8, i / 8)).collect();
        Texture { width: 8, height: 8, rgba: rgba.leak() }
    };
    let textures = vec![
        picture(|x, y| if (x / 4 + y / 4) % 2 == 0 { [220, 120, 60, 255] } else { [90, 140, 200, 255] }),
        picture(|x, y| [[70, 128, 186, 128][x / 2], [128, 70, 128, 186][y / 2], 220, 255]),
        picture(|x, _| [255, if x < 4 { 60 } else { 230 }, if x < 4 { 200 } else { 0 }, 255]),
    ];
    let trim = Material { texture: 0, normal: Some((1, 1.)), finish: Some(2), metalness: 1., ..material("trim") };
    let front = quad([[-1.2, -1., 0.6], [0.6, -1., 0.9], [0.6, 1., 0.9], [-1.2, 1., 0.6]], [-0.164, 0., 0.986], 0);
    let side = quad([[0.6, -1., 0.9], [1.4, -1., -0.6], [1.4, 1., -0.6], [0.6, 1., 0.9]], [0.882, 0., 0.471], 0);
    let bytes = Model::rigged(vec![trim], textures, vec![front, side], Vec::new(), Vec::new()).encoded();
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Tests/Fixtures/models/maps.payload");
    if std::env::var_os("LOOM_WRITE_MAPS").is_some() { std::fs::write(file, &bytes).unwrap(); }
    assert!(std::fs::read(file).unwrap() == bytes);
}
