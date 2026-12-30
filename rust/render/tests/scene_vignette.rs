#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::Renderer;
use loom_render::scene_pictures::{PanelTexture, ScenePictures};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust as SceneTrust};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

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

fn compile(source: &str) -> Vec<u8> {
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
    loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

fn expected(original: &[u8], width: usize, height: usize, intensity: f64) -> Vec<u8> {
    let mut result = original.to_vec();
    for y in 0..height {
        for x in 0..width {
            let u = (x as f64 + 0.5) / width as f64 - 0.5;
            let v = ((y as f64 + 0.5) / height as f64 - 0.5) * 1.12;
            let r = u.hypot(v);
            let t = ((r - 0.3) / 0.49).clamp(0., 1.);
            let multiplier = 1. - intensity * t * t * (3. - 2. * t);
            let at = (y * width + x) * 4;
            for c in at..at + 3 {
                result[c] = (f64::from(original[c]) * multiplier).round_ties_even() as u8;
            }
        }
    }
    result
}

fn assert_match(actual: &[u8], reference: &[u8]) {
    assert_eq!(actual.len(), reference.len());
    let max_diff = actual
        .iter()
        .zip(reference)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(max_diff <= 1, "max_diff={max_diff}");
    for i in (3..actual.len()).step_by(4) {
        assert_eq!(actual[i], reference[i], "alpha at {i}");
    }
}

fn stage_source(ascii_as_argument: bool) -> String {
    let ascii_argument = if ascii_as_argument { ", ascii: asciiMode" } else { "" };
    let ascii_modifier = if ascii_as_argument { "" } else { ".ascii(asciiMode)" };
    format!(
        r##"state shade = 0.0
state linearMode = false
state asciiMode = false
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#ffffff", shadows: false, vignette: shade, linear: linearMode{ascii_argument}) {{
    Mesh(.box).material(.unlit("#e5484d"))
}}.frame(width: 100, height: 100){ascii_modifier}"##
    )
}

struct DocStage {
    session: Session<'static>,
    scene: DocumentScene,
    root: usize,
    renderer: Renderer,
    pixels: Vec<u8>,
    lively: bool,
}

impl DocStage {
    fn new(ascii_as_argument: bool) -> Self {
        let bytes = compile(&stage_source(ascii_as_argument)).leak();
        let session = Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        let mut scene = DocumentScene::new(SceneTrust::App);
        scene.driver.glyphs_available = false;
        Self {
            session,
            scene,
            root,
            renderer: Renderer::default(),
            pixels: Vec::new(),
            lively: false,
        }
    }

    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.session.step(&[Event::Set(SlotId(slot), value)]).unwrap();
    }

    fn draw(&mut self, width: usize, height: usize) {
        let frame = self
            .scene
            .frame_session(&self.session, 1, self.root, 0., [width as f32, height as f32], &mut NoPhysics, &mut Rest)
            .unwrap();
        self.lively = frame.lively;
        self.pixels = self.renderer.draw(frame.picture, width, height).unwrap().pixels.to_vec();
    }
}

#[test]
fn vignette_changes_actual_scene_corners_and_preserves_center_and_alpha() {
    let mut stage = DocStage::new(false);
    stage.draw(100, 100);
    let before = stage.pixels.clone();
    assert_eq!(before.len(), 100 * 100 * 4);
    assert!(before.iter().copied().collect::<HashSet<_>>().len() > 2);
    assert_eq!(&before[..4], &[255, 255, 255, 255]);
    assert!(!stage.lively);

    stage.set(0, Input::Double(1.));
    stage.draw(100, 100);
    let after = stage.pixels.clone();
    assert_ne!(after, before);
    assert_match(&after, &expected(&before, 100, 100, 1.));
    assert_eq!(after[3], 255);
    assert!(after[0].abs_diff(7) <= 1, "{}", after[0]);
    let at = (50 * 100 + 50) * 4;
    assert_eq!(&after[at..at + 4], &before[at..at + 4]);
    assert!(!stage.lively);

    stage.set(0, Input::Double(0.4));
    stage.draw(100, 100);
    assert_match(&stage.pixels, &expected(&before, 100, 100, 0.4));

    stage.set(0, Input::Double(0.));
    stage.draw(100, 100);
    assert_eq!(stage.pixels, before);
}

#[test]
fn vignette_configuration_resize_and_release() {
    let mut stage = DocStage::new(false);
    stage.draw(31, 23);
    let base = stage.pixels.clone();
    assert_eq!(base.len(), 31 * 23 * 4);

    stage.set(0, Input::Double(2.));
    stage.draw(31, 23);
    let enabled = stage.pixels.clone();
    assert_match(&enabled, &expected(&base, 31, 23, 1.));
    assert_ne!(enabled, base);
    let bytes = stage.renderer.bytes();

    stage.set(1, Input::Bool(true));
    stage.draw(31, 23);
    let linear = stage.pixels.clone();
    stage.set(0, Input::Double(0.));
    stage.draw(31, 23);
    assert_eq!(stage.pixels, linear);

    stage.set(0, Input::Double(2.));
    stage.set(1, Input::Bool(false));
    stage.set(2, Input::Bool(true));
    stage.draw(31, 23);
    assert_eq!(stage.pixels, base);

    stage.set(2, Input::Bool(false));
    stage.draw(31, 23);
    assert_eq!(stage.pixels, enabled);
    let settled = stage.renderer.bytes();
    stage.set(2, Input::Bool(true));
    stage.draw(31, 23);
    stage.set(2, Input::Bool(false));
    stage.draw(31, 23);
    assert_eq!(stage.pixels, enabled);
    assert!(stage.renderer.bytes().abs_diff(settled) <= 256);

    stage.renderer.release();
    assert!(stage.renderer.bytes() < 1000);
    stage.draw(31, 23);
    assert_eq!(stage.pixels, enabled);
    assert!(stage.renderer.bytes().abs_diff(bytes) <= 256);

    stage.draw(97, 129);
    let resized = stage.pixels.clone();
    stage.set(0, Input::Double(-1.));
    stage.draw(97, 129);
    assert_match(&resized, &expected(&stage.pixels, 97, 129, 1.));
    assert!(!stage.lively);
}

#[test]
fn ordinary_vignette_ignores_enabled_ascii_records_but_keeps_disabled_records() {
    let mut stage = DocStage::new(true);
    stage.draw(31, 23);
    let base = stage.pixels.clone();
    stage.set(0, Input::Double(1.));
    stage.draw(31, 23);
    let enabled = stage.pixels.clone();
    assert_ne!(enabled, base);
    let cell = [Input::Int(6), Input::Int(10)];
    let cases: [(Input<'_>, bool); 7] = [
        (Input::Record(&[("enabled", Input::Bool(false)), ("cell", Input::List(&cell))]), true),
        (Input::Record(&[("enabled", Input::Bool(true)), ("cell", Input::List(&cell))]), false),
        (Input::Record(&[("cell", Input::List(&cell))]), false),
        (Input::Record(&[]), false),
        (Input::Bool(true), false),
        (Input::Bool(false), true),
        (Input::Null, true),
    ];
    for (value, ordinary) in cases {
        stage.set(2, value);
        stage.draw(31, 23);
        assert_eq!(&stage.pixels, if ordinary { &enabled } else { &base });
    }
}

#[test]
fn vignette_multiplies_composited_emitter_sprites() {
    let bytes = compile(
        r##"state shade = 0.0
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#ffffff", shadows: false, vignette: shade, paused: true) {
    Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6).position([1.5, 1.5, 0])
}.frame(width: 100, height: 100)"##,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(SceneTrust::App);
    let sprite = loom_scene_3d::sprite(1, 1, vec![0, 0, 255, 255]).unwrap();
    scene.driver.texture("spark", Some(&sprite));
    let mut renderer = Renderer::default();
    let mut redraw = |shade: f64| -> Vec<u8> {
        session.step(&[Event::Set(SlotId(0), Input::Double(shade))]).unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let lively = frame.lively;
        let pixels = renderer.draw(frame.picture, 100, 100).unwrap().pixels.to_vec();
        assert!(scene.driver.paused);
        assert!(!(!scene.driver.paused && lively));
        pixels
    };
    let base = redraw(0.);
    assert_eq!(base.len(), 100 * 100 * 4);
    let reference = expected(&base, 100, 100, 1.);
    let red = (0..base.len())
        .step_by(4)
        .find(|&i| base[i..i + 4] == [255, 0, 0, 255] && reference[i] < 250)
        .unwrap();
    let enabled = redraw(1.);
    assert_eq!(enabled.len(), base.len());
    assert!(enabled[red] < base[red]);
    assert_match(&enabled, &reference);
    assert_eq!(redraw(0.), base);
}

static GLYPH_REQUESTS: AtomicUsize = AtomicUsize::new(0);

fn test_glyph_mask(_: char, size: [usize; 2], _: bool) -> Option<Vec<u8>> {
    GLYPH_REQUESTS.fetch_add(1, Ordering::Relaxed);
    let mut mask = vec![0u8; size[0] * size[1]];
    if let Some(first) = mask.first_mut() {
        *first = 255;
    }
    Some(mask)
}

#[test]
fn ordinary_vignette_leaves_actual_ascii_pass_unchanged() {
    let source = stage_source(true).replace("width: 100, height: 100", "width: 64, height: 64");
    let bytes = compile(&source);
    let surface = Surface { viewport: Size { width: 64., height: 64. }, ..Surface::default() };
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut pictures = ScenePictures::default();
    let render = |page: &Page<'_>, pictures: &mut ScenePictures| -> Vec<u8> {
        pictures
            .prepare_with_sprites(
                &page.snapshot().unwrap(),
                1.,
                true,
                |_, _| Ok(None),
                |_| -> Option<PanelTexture> { None },
                |_| Ok(None),
            )
            .unwrap();
        pictures.images()[0].pixels.to_vec()
    };
    let plain = render(&page, &mut pictures);
    assert_eq!(plain.len(), 64 * 64 * 4);

    GLYPH_REQUESTS.store(0, Ordering::Relaxed);
    pictures.glyph_mask = Some(test_glyph_mask);
    let cell = [Input::Int(8), Input::Int(12)];
    let ascii = Input::Record(&[
        ("enabled", Input::Bool(true)),
        ("cell", Input::List(&cell)),
        ("ramp", Input::Text("#")),
        ("edges", Input::Bool(false)),
        ("animate", Input::Bool(false)),
        ("stars", Input::Double(0.)),
        ("crisp", Input::Bool(true)),
    ]);
    page.step(&[Event::Set(SlotId(2), ascii)], &[], surface, &mut Host).unwrap();
    let rendered_ascii = render(&page, &mut pictures);
    assert_eq!(rendered_ascii.len(), plain.len());
    assert_ne!(rendered_ascii, plain);
    let requests = GLYPH_REQUESTS.load(Ordering::Relaxed);
    assert!(requests > 0);

    page.step(&[Event::Set(SlotId(0), Input::Double(1.))], &[], surface, &mut Host).unwrap();
    let with_vignette = render(&page, &mut pictures);
    assert_eq!(with_vignette, rendered_ascii);
    assert_eq!(GLYPH_REQUESTS.load(Ordering::Relaxed), requests);
    assert!(!page.snapshot().unwrap().session.scene_moving());

    page.step(&[Event::Set(SlotId(2), Input::Bool(false))], &[], surface, &mut Host).unwrap();
    let unmasked = render(&page, &mut pictures);
    assert_match(&unmasked, &expected(&plain, 64, 64, 1.));

    page.step(&[Event::Set(SlotId(0), Input::Double(0.))], &[], surface, &mut Host).unwrap();
    assert_eq!(render(&page, &mut pictures), plain);
}
