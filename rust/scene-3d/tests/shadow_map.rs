#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{Renderer, Texture};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::SlotId,
    page::{Page, Surface},
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, ModelAsset, NoPhysics, Rest, Trust};

const MAP: usize = 4 << 20;
const BOX: &str = r##"Mesh(.box).size([0.8, 1, 0.8]).position([boxX, 1, 0]).color("#e5484d").castShadow(casts)"##;
const FLAGS: [&str; 5] = ["shadowsOn", "sunShadows", "casts", "receives", "linearLight"];
const STATES: [&str; 9] =
    ["sunX", "boxX", "shadowsOn", "sunShadows", "casts", "receives", "linearLight", "strength", "ambient"];

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn surface() -> Surface {
    Surface { viewport: Size { width: 100., height: 100. }, ..Default::default() }
}

struct Stage {
    page: Page<'static>,
    root: usize,
    scene: DocumentScene,
    renderer: Renderer,
    triangles: usize,
    pixels: Vec<u8>,
    is_lively: bool,
}

impl Stage {
    fn new(source: &str, trust: Trust) -> Self {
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
        Self {
            page: Page::open(session, surface(), &mut Host).unwrap(),
            root,
            scene: DocumentScene::new(trust),
            renderer: Renderer::default(),
            triangles: usize::MAX,
            pixels: Vec::new(),
            is_lively: false,
        }
    }

    fn plane(caster: &str) -> Self {
        let source = format!(
            r##"
            state sunX = 1.0
            state boxX = 0.0
            state shadowsOn = true
            state sunShadows = true
            state casts = true
            state receives = true
            state linearLight = false
            state strength = 0.65
            state ambient = 1.0
            Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: shadowsOn, linear: linearLight,
                    shadowStrength: strength, shadowAmbient: ambient) {{
                Light(.ambient, intensity: 0.2)
                Light(.directional, intensity: 0.9, direction: [sunX, -1, 0], shadow: sunShadows)
                Mesh(.plane).size([4, 1, 4]).material(.lambert("#ffffff")).castShadow(false).receiveShadow(receives)
                {caster}
            }}.frame(width: 100, height: 100)
            "##
        );
        Self::new(&source, Trust::App)
    }

    fn drawn(mut self) -> Self {
        self.draw();
        self
    }

    fn draw(&mut self) {
        let view = self.page.snapshot().unwrap();
        let size = [100.; 2];
        let first = self.scene.frame(&view, self.root, 0., size, &mut NoPhysics, &mut Rest).unwrap();
        let panels: Vec<_> = first.panels.iter().map(|panel| panel.id).collect();
        let picture = Texture::new(1, 1, vec![255; 4]).unwrap();
        for id in panels {
            self.scene.driver.panel_pictures(&[(id, Some(&picture))]);
        }
        let frame = self.scene.frame(&view, self.root, 0., size, &mut NoPhysics, &mut Rest).unwrap();
        self.is_lively = frame.lively;
        let mut picture = frame.picture.clone();
        picture.view.triangles = picture.view.triangles.min(self.triangles);
        self.pixels = self.renderer.draw(&picture, 100, 100).unwrap().pixels.to_vec();
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        let slot = STATES.iter().position(|state| *state == name).unwrap();
        self.page.step(&[Event::Set(SlotId(slot as u32), value)], &[], surface(), &mut Host).unwrap();
        self.draw();
    }

    fn row(&self, x: usize, y: usize) -> i32 {
        self.pixels[(y * 100 + x) * 4].into()
    }

    fn at(&self, x: usize) -> i32 {
        self.row(x, 50)
    }
}

fn near(a: i32, b: i32) {
    assert!((a - b).abs() <= 1, "{a} is not {b}");
}

#[test]
fn reversing_the_sun_moves_the_shadow_across_the_plane() {
    let mut stage = Stage::plane(BOX).drawn();
    let (lit, shaded) = (stage.at(25), stage.at(75));
    assert!(lit - shaded > 60);
    near(stage.row(75, 35), lit);
    stage.set("sunX", Input::Double(-1.));
    near(stage.at(25), shaded);
    near(stage.at(75), lit);
    assert!(!stage.is_lively);
}

#[test]
fn glyph_cutouts_also_cut_their_directional_shadow() {
    let caster = r##"Mesh(.box).size([0.8, 1, 0.8]).position([boxX, 1, 0])
        .material(.glyphs("#ffffff", alphabet: "X", cutout: 0.5))"##;
    let shown = |mask| {
        let mut stage = Stage::plane(caster);
        stage.scene.driver.glyph_mask = Some(mask);
        stage.drawn()
    };
    let full = shown(|_, [width, height], _| Some(vec![255; width * height]));
    let shaded = full.at(75);
    assert!(full.at(25) - shaded > 60);
    let empty = shown(|_, [width, height], _| Some(vec![0; width * height]));
    near(empty.at(25), empty.at(75));
    assert!(empty.at(75) - shaded > 60);
}

#[test]
fn shadow_switches_clear_the_shadow_and_restore_it() {
    let mut stage = Stage::plane(BOX).drawn();
    let shaded = stage.at(75);
    for flag in FLAGS {
        let off = flag == "linearLight";
        stage.set(flag, Input::Bool(off));
        near(stage.at(75), stage.at(25));
        assert!(stage.at(75) - shaded > 60, "{flag}");
        stage.set(flag, Input::Bool(!off));
        near(stage.at(75), shaded);
    }
}

#[test]
fn a_box_that_casts_nothing_leaves_the_shadow_of_another_one() {
    let mut stage = Stage::plane(&format!("{BOX}\nMesh(.box).size([0.4, 1, 0.4]).position([-1.2, 1, -1.2])")).drawn();
    assert!(stage.at(25) - stage.at(75) > 60);
    stage.set("casts", Input::Bool(false));
    near(stage.at(75), stage.at(25));
    assert!(stage.at(25) - stage.row(50, 20) > 60);
}

#[test]
fn strength_and_ambient_affect_only_the_shadow_on_the_plane() {
    let mut stage = Stage::plane(BOX);
    stage.set("strength", Input::Double(1.));
    near(stage.at(75), 51);
    let lit = stage.at(25);
    stage.set("ambient", Input::Double(0.5));
    near(stage.at(75), 26);
    assert_eq!(stage.at(25), lit);
}

#[test]
fn model_cards_cast_towards_the_light_instead_of_the_camera() {
    let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let mut words = vec![0x334d_4754, 2, 1, 0, 1, 0, 0, 0];
    words.extend(floats(&[1., 1., 1., 1., 0., 1.]));
    words.extend([u32::MAX, 4, 0, 4, 2, 17, 0]);
    words.extend(floats(&[0., 1., 0.].repeat(8)));
    words.extend(floats(&[-0.4, -0.4, 0.4, -0.4, 0.4, 0.4, -0.4, 0.4]));
    words.extend([0, 1, 2, 0, 2, 3]);
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let model = loom_model_payload::decode(&bytes, Trust::App.payload_limits()).unwrap();
    let mut stage = Stage::plane(r#"Model("card")"#);
    stage.scene.model_asset("card", Some(ModelAsset::prepare(&model, Trust::App).unwrap())).unwrap();
    let stage = stage.drawn();
    assert!(stage.at(87) < stage.at(25) - 60);
    near(stage.at(92), stage.at(25));
}

#[test]
fn a_box_just_outside_the_view_still_casts_onto_the_plane() {
    let mut stage = Stage::plane(BOX).drawn();
    let (lit, shaded) = (stage.at(10), stage.at(75));
    stage.set("boxX", Input::Double(-2.6));
    assert!(stage.at(10) < lit - 60);
    near(stage.at(75), lit);
    near(stage.at(10), shaded);
    stage.renderer.release();
    assert!(stage.renderer.bytes() < 1000);
}

#[test]
fn a_plane_with_no_casters_needs_no_depth_map() {
    let mut stage = Stage::plane("").drawn();
    assert!(stage.renderer.bytes() < MAP, "{}", stage.renderer.bytes());
    let picture = stage.pixels.clone();
    stage.set("shadowsOn", Input::Bool(false));
    assert!(stage.pixels == picture);
    let bytes = Stage::plane(BOX).drawn().renderer.bytes();
    assert!(bytes > MAP, "{bytes}");
}

#[test]
fn only_a_caster_and_a_lit_receiver_need_a_depth_map() {
    let ground = |look: &str| format!("Mesh(.plane).size([4, 1, 4]).castShadow(false){look}\n");
    let block = |look: &str| format!("Mesh(.box).position([0, 1, 0]){look}\n");
    let panel = |look: &str| format!("Panel3D(.texture, width: 2) {{ Rect() }}.frame(width: 100, height: 100){look}\n");
    let (unlit, blind) = (".material(.unlit)", ".receiveShadow(false)");
    let grass = "GlyphGrass(area: [1, 1], density: 1, height: 1)";
    for (nodes, arguments, expected) in [
        (ground("") + &block(""), "", true),
        (ground("") + &block(""), ", shadows: false", false),
        (ground(""), "", false),
        (ground(""), ", shadowAmbient: 0.5", true),
        (ground(unlit) + &block(unlit), "", false),
        (ground(unlit) + &block(unlit), ", shadowAmbient: 0.5", false),
        (ground(blind) + &block(blind), "", false),
        (ground("") + &panel(".castShadow(false)"), "", false),
        (ground("") + &panel(unlit), "", true),
        (block(unlit) + &panel(""), "", true),
        (block(unlit) + &panel(unlit), "", false),
        (block(blind) + grass, "", true),
        (block(blind) + grass + ".receiveShadow(false)", "", false),
        (block(blind) + grass + ".visible(false)", "", false),
        (ground("") + &block(".visible(false)"), "", false),
        (ground(blind) + &panel(".visible(false)") + &block(""), "", true),
        (ground("") + &panel(".visible(false)"), "", false),
    ] {
        let camera = "camera: .ortho(size: 4, position: [0, 8, 0])";
        let source = format!("Scene3D({camera}{arguments}) {{\n{nodes}\n}}.frame(width: 100, height: 100)");
        let stage = Stage::new(&source, Trust::App).drawn();
        assert_eq!(stage.renderer.bytes() > MAP, expected, "{nodes} {arguments}");
    }
}

#[test]
fn characters_get_the_memory_that_no_depth_map_takes() {
    let points = |caster: &str, arguments: &str| {
        let source = format!(
            "Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]){arguments}) {{
                Mesh(.plane).size([4, 1, 4]).castShadow(false)
                {caster}
            }}.ascii(true).frame(width: 100, height: 100)"
        );
        let mut stage = Stage::new(&source, Trust::Untrusted);
        stage.scene.driver.glyphs_available = true;
        stage.scene.driver.raster_size = Some([2048, 1024]);
        let view = stage.page.snapshot().unwrap();
        let frame = stage.scene.frame(&view, stage.root, 0., [2048., 1024.], &mut NoPhysics, &mut Rest).unwrap();
        let [width, height] = frame.ascii.unwrap().grid.scene;
        width * height
    };
    let free = points("", ", shadows: false");
    assert_eq!(points("", ""), free);
    assert!(points("Mesh(.box).position([0, 1, 0])", "") < free);
}

#[test]
fn visible_geometry_gets_the_triangle_budget_before_offscreen_casters() {
    let source = r##"
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 8])) {
            Mesh(.box).position([3, 0, 0])
            Mesh(.box).color("#ffffff")
        }.frame(width: 100, height: 100)
    "##;
    let mut stage = Stage::new(source, Trust::App);
    stage.triangles = 12;
    assert!(stage.drawn().at(50) > 90);
}

#[test]
fn a_caster_outside_the_view_gets_the_triangles_that_are_left() {
    let late = "Mesh(.plane).size([0.2, 1, 0.2]).position([1.8, 0.1, 1.8]).castShadow(false)";
    let nodes = format!("Mesh(.box).size([0.8, 1, 0.8]).position([-2.5, 1, 0])\n{late}");
    let lit = Stage::plane(late).drawn();
    let shaded = Stage::plane(&nodes).drawn();
    assert!(lit.at(10) - shaded.at(10) > 60);
    for (triangles, picture) in [(13, &lit), (15, &lit), (16, &shaded)] {
        let mut stage = Stage::plane(&nodes);
        stage.triangles = triangles;
        assert!(stage.drawn().pixels == picture.pixels, "{triangles}");
    }
}

#[test]
fn a_model_and_a_mesh_share_one_budget_of_triangles() {
    let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let mut words = vec![0x334d_4754, 1, 1, 0, 1];
    words.extend(floats(&[1., 1., 1., 1., 0., 1.]));
    words.extend([u32::MAX, 4, 1, 3, 1, 1, 0]);
    words.extend(floats(&[-0.5, -0.5, 0., 0.5, -0.5, 0., 0., 0.5, 0.]));
    words.extend(floats(&[0., 0., 1.].repeat(3)));
    words.extend([0, 1, 2]);
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let model = loom_model_payload::decode(&bytes, Trust::App.payload_limits()).unwrap();
    let sign = r#"Model("sign").position([-1, 0, 0])"#;
    let plane = "Mesh(.plane).rotation([90, 0, 0]).position([1, 0, 0])";
    for (nodes, triangles, seen) in [
        ([sign, plane], 0, [false, false]),
        ([sign, plane], 2, [true, false]),
        ([plane, sign], 2, [false, true]),
        ([sign, plane], 3, [true, true]),
    ] {
        let [first, second] = nodes;
        let mut stage = Stage::new(
            &format!(
                "Scene3D(camera: .ortho(size: 4, position: [0, 0, 8]), shadows: false) {{ Light(.ambient, intensity: 1) {first} {second} }}.frame(width: 100, height: 100)"
            ),
            Trust::App,
        );
        stage
            .scene
            .model_asset(
                "sign",
                Some(ModelAsset::prepare(&model, Trust::App).unwrap()),
            )
            .unwrap();
        stage.triangles = triangles;
        let stage = stage.drawn();
        assert_eq!(
            [25, 75].map(|x| stage.at(x) > 90),
            seen,
            "{nodes:?} {triangles}"
        );
    }
}
