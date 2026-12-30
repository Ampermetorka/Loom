#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::Renderer;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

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

fn mask(c: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    let mut ink = Vec::with_capacity(w * h);
    for row in 0..h {
        for col in 0..w {
            let x = ((col as f32 + 0.5) / w as f32 - 0.5).abs();
            let y = ((row as f32 + 0.5) / h as f32 - 0.5).abs();
            let stroke = match c {
                ' ' => false,
                '#' => (x - 0.18).abs() < 0.06 || (y - 0.14).abs() < 0.05,
                'o' | 'O' => ((x * x + y * y).sqrt() - 0.28).abs() < 0.07,
                '+' => x < 0.07 || y < 0.06,
                ':' => x < 0.09 && (y - 0.15).abs() < 0.08,
                '=' => (y - 0.1).abs() < 0.05,
                '*' => x < 0.06 || (x - y).abs() < 0.07,
                _ => x < 0.1 && y < 0.1,
            };
            ink.push(if stroke { 255 } else { 0 });
        }
    }
    Some(ink)
}

struct Stage<'a> {
    scene: DocumentScene,
    session: Session<'a>,
    root: usize,
    raster: Renderer,
    projection: loom_scene_3d::Matrix,
    swaying: Option<bool>,
}

impl<'a> Stage<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        let document = decode(bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = DocumentScene::containers(&session, 0, None, 1)[0];
        let mut scene = DocumentScene::new(Trust::App);
        scene.driver.glyphs_available = true;
        scene.driver.glyph_mask = Some(mask);
        Self {
            scene,
            session,
            root,
            raster: Renderer::default(),
            projection: loom_scene_3d::IDENTITY,
            swaying: None,
        }
    }

    fn frame(&mut self, time: f64, height: usize) -> Vec<u8> {
        self.scene.driver.time = time;
        self.scene.driver.raster_size = Some([480, height]);
        let frame = self
            .scene
            .frame_session(
                &self.session,
                1,
                self.root,
                0.,
                [240., height as f32 / 2.],
                &mut NoPhysics,
                &mut Rest,
            )
            .unwrap();
        self.projection = frame.projection.matrix;
        let fields = &frame.picture.detail.grass;
        self.swaying = (!fields.is_empty()).then(|| fields.iter().any(|field| field.sway != 0.));
        let image = self.raster.draw(frame.picture, 480, height).unwrap();
        assert_eq!(image.pixels.len(), 480 * height * 4);
        assert!(image.pixels.chunks_exact(4).any(|p| luma(p) > 0));
        image.pixels.to_vec()
    }
}

fn luma(p: &[u8]) -> i32 {
    p[..3].iter().map(|&v| i32::from(v)).sum()
}

fn changed(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let count = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| (luma(p) - luma(q)).abs() > 60)
        .count();
    count as f64 / (a.len() / 4) as f64
}

#[test]
fn a_new_gust_eases_without_rerolling_every_glyph() {
    let bytes = compile(
        r##"
state gust = 1
Scene3D(camera: .perspective(fov: 40, position: [0, 6, 5], target: [0, 0, 0]), background: "#000000", shadows: false, gust: gust) {
    Light(.ambient, intensity: 1)
    Mesh(.plane).size([8, 1, 6]).material(.glyphs("#ffffff", alphabet: "#o+:=", scale: 3, ink: 3, live: ["rate": 0, "wind": 1, "motion": 0]))
}.frame(width: 240, height: 160)"##,
    );
    let mut stage = Stage::open(&bytes);
    let before = stage.frame(1000., 320);
    let mid = stage.frame(1000.02, 320);
    let calm = changed(&before, &mid);
    stage
        .session
        .step(&[Event::Set(SlotId(0), Input::Double(2.5))])
        .unwrap();
    let after = stage.frame(1000.04, 320);
    let jump = changed(&mid, &after);
    assert!(
        jump < (calm * 3.).max(0.03),
        "{jump} after change, {calm} calm"
    );
    let gust = stage.scene.driver.phases.gust;
    assert!(gust > 1. && gust < 1.2, "{gust}");
    stage.frame(1004., 320);
    assert!((stage.scene.driver.phases.gust - 2.5).abs() <= 0.01);
}

fn check_wrap(source: &str, centers: [f64; 3], threshold: f64) {
    let bytes = compile(source);
    let mut stage = Stage::open(&bytes);
    for center in centers {
        let frames: Vec<_> = (-3..=3)
            .map(|k| stage.frame(center + f64::from(k) * 0.02 + 0.01, 320))
            .collect();
        let steps: Vec<_> = frames
            .windows(2)
            .map(|pair| changed(&pair[0], &pair[1]))
            .collect();
        let calm = steps
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 2)
            .map(|(_, v)| *v)
            .fold(0., f64::max);
        assert!(
            steps[2] < (calm * 2.5).max(threshold),
            "at {center}: {steps:?}"
        );
        assert!(
            frames.windows(2).any(|p| p[0] != p[1]),
            "frozen at {center}"
        );
    }
}

#[test]
fn live_glyphs_water_and_particles_cross_the_clock_wrap_smoothly() {
    let wrap = 4096.;
    check_wrap(
        r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 6, 5], target: [0, 0, 0]), background: "#000000", shadows: false, gust: 1.4) {
    Light(.ambient, intensity: 0.8)
    Light(.directional, intensity: 0.8, direction: [0, -1, -0.4])
    Mesh(.plane).size([4, 1, 6]).position([-2.2, 0, 0]).material(.glyphs("#ffffff", alphabet: "#o+:=", scale: 3, ink: 3, live: ["rate": 0.5, "wind": 1, "motion": 0]))
    Mesh(.plane).size([4, 1, 6]).position([2.2, 0, 0]).material(.water("#3060a0", live: ["rate": 0.3]))
}.frame(width: 240, height: 160)"##,
        [wrap * 0.5, wrap, wrap * 3.],
        0.02,
    );
    check_wrap(
        r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 3, 8], target: [0, 1, 0]), background: "#000000", shadows: false) {
    Particles3D(count: 300, at: [0, 1.5, 0], area: [6, 2, 4], velocity: [[-0.2, -0.1, 0], [0.2, 0.1, 0]], life: 7.3, glyphs: "*", color: "#ffffff", size: [0.2, 0.2], lit: false, seed: 5)
}.frame(width: 240, height: 160)"##,
        [wrap * 0.5, wrap, wrap * 2.],
        0.01,
    );
}

#[path = "scene_clock_pixels/materials.rs"]
mod materials;
