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
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

const MAP: usize = 4 << 20;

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
    pixels: Vec<u8>,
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
            pixels: Vec::new(),
        }
    }

    fn drawn(source: &str) -> Self {
        let mut stage = Self::new(source, Trust::App);
        stage.draw();
        stage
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
        self.pixels = self.renderer.draw(frame.picture, 100, 100).unwrap().pixels.to_vec();
    }
}

#[test]
fn a_plane_with_no_casters_needs_no_depth_map() {
    let shown = |caster: &str| {
        Stage::drawn(&format!(
            r##"
            state shadowsOn = true
            Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: shadowsOn,
                    shadowStrength: 0.65, shadowAmbient: 1) {{
                Light(.ambient, intensity: 0.2)
                Light(.directional, intensity: 0.9, direction: [1, -1, 0], shadow: true)
                Mesh(.plane).size([4, 1, 4]).material(.lambert("#ffffff")).castShadow(false).receiveShadow(true)
                {caster}
            }}.frame(width: 100, height: 100)
            "##
        ))
    };
    let mut stage = shown("");
    assert!(stage.renderer.bytes() < MAP, "{}", stage.renderer.bytes());
    let picture = stage.pixels.clone();
    stage.page.step(&[Event::Set(SlotId(0), Input::Bool(false))], &[], surface(), &mut Host).unwrap();
    stage.draw();
    assert!(stage.pixels == picture);
    let stage = shown(r##"Mesh(.box).size([0.8, 1, 0.8]).position([0, 1, 0]).color("#e5484d")"##);
    assert!(stage.renderer.bytes() > MAP, "{}", stage.renderer.bytes());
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
        let stage =
            Stage::drawn(&format!("Scene3D({camera}{arguments}) {{\n{nodes}\n}}.frame(width: 100, height: 100)"));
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
