#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};
use std::cell::RefCell;
use std::collections::HashMap;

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

const SOURCE: &str = r##"
state effect = true
state paused = false
state stars = 0.0
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), paused: paused) {
    Mesh(.box).size([16, 16, 1]).material(.unlit("#ff0000"))
}.ascii(effect, cell: [8, 12], ramp: "#", edges: false, stars: stars, crisp: true).frame(width: 101, height: 83)
"##;

fn compile(source: &str, trust: loom_compiler::Trust) -> Vec<u8> {
    let options = Options {
        trust,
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

thread_local! {
    static COUNTS: RefCell<HashMap<char, usize>> = RefCell::new(HashMap::new());
}

fn corner_mask(ch: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    COUNTS.with(|c| *c.borrow_mut().entry(ch).or_insert(0) += 1);
    let mut mask = vec![0u8; w * h];
    mask[0] = 255;
    Some(mask)
}

fn solid_mask(ch: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    COUNTS.with(|c| *c.borrow_mut().entry(ch).or_insert(0) += 1);
    Some(vec![255u8; w * h])
}

fn zero_mask(_: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    Some(vec![0u8; w * h])
}

fn count_of(ch: char) -> usize {
    COUNTS.with(|c| c.borrow().get(&ch).copied().unwrap_or(0))
}

fn total_counts() -> usize {
    COUNTS.with(|c| c.borrow().values().sum())
}

fn clear_counts() {
    COUNTS.with(|c| c.borrow_mut().clear());
}

#[test]
fn switching_from_plain_to_ascii_keeps_target_size_and_restores_original_frame() {
    clear_counts();
    let bytes = compile(SOURCE, loom_compiler::Trust::App);
    let surface = Surface {
        viewport: Size { width: 101., height: 83. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let plain = scenes.images()[0].pixels.to_vec();
    assert_eq!(plain.len(), 101 * 83 * 4);
    assert_eq!(&plain[..4], &[255, 0, 0, 255]);

    page.step(&[Event::Set(SlotId(0), Input::Bool(false))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    scenes.glyph_mask = Some(corner_mask);
    page.step(&[Event::Set(SlotId(0), Input::Bool(true))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let image = scenes.images()[0].pixels.to_vec();
    assert_eq!(scenes.images()[0].width, 101);
    assert_eq!(scenes.images()[0].height, 83);
    assert_eq!(image.len(), plain.len());
    assert_ne!(image, plain);
    assert!(image[0] > image[4]);
    assert!(image[0] > image[2]);
    assert_eq!(image[0], image[8 * 4]);
    assert_eq!(image.last(), Some(&255));
    assert_eq!(count_of('#'), 1);

    assert!(!scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(!page.snapshot().unwrap().session.scene_moving());

    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 2., true).unwrap());
    assert_eq!(scenes.images()[0].width, 202);
    assert_eq!(scenes.images()[0].height, 166);
    assert_eq!(count_of('#'), 2);

    page.step(&[Event::Set(SlotId(0), Input::Bool(false))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert_eq!(scenes.images()[0].pixels.as_ref(), plain.as_slice());
    assert_eq!(count_of('#'), 2);

    scenes = ScenePictures::default();
    assert!(scenes.images().is_empty());
    assert!(scenes.raster_bytes() < 1024);
}

#[test]
fn animated_sky_requests_frames_only_when_running_and_reuses_the_atlas() {
    clear_counts();
    let bytes = compile(SOURCE, loom_compiler::Trust::App);
    let mut surface = Surface {
        viewport: Size { width: 101., height: 83. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    page.step(&[Event::Set(SlotId(2), Input::Double(0.1))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(page.snapshot().unwrap().session.scene_moving());
    let initial = total_counts();
    assert!(initial > 0);

    surface.now += 1. / 60.;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert_eq!(total_counts(), initial);

    page.step(&[Event::Set(SlotId(1), Input::Bool(true))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(!page.snapshot().unwrap().session.scene_moving());

    let mut raster = loom_raster_3d::Renderer::default();
    assert!(raster.draw(&loom_raster_3d::Scene::default(), usize::MAX, usize::MAX).is_err());
    assert!(raster.draw(&loom_raster_3d::Scene::default(), 0, 1).is_err());

    scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    assert!(scenes.images().is_empty());
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(total_counts() > initial);
}

#[test]
fn failed_resize_does_not_consume_a_pending_change() {
    let source = r##"
state effect = false
state w = 101
state h = 83
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) {
    Mesh(.box).size([16, 16, 1]).material(.unlit("#ff0000"))
}.ascii(effect, cell: [8, 12], ramp: "#", edges: false, crisp: true).frame(width: w, height: h)
"##;
    let bytes = compile(source, loom_compiler::Trust::Untrusted);
    let surface = Surface {
        viewport: Size { width: 101., height: 83. },
        ..Surface::default()
    };
    let mut page =
        Page::open_owned(&bytes, Trust::Untrusted, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(zero_mask);
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let previous = scenes.images()[0].pixels.to_vec();

    page.step(
        &[Event::Set(SlotId(0), Input::Bool(true))],
        &[],
        surface,
        &mut Host,
    )
    .unwrap();

    let snap = page.snapshot().unwrap();
    let root = snap.session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut doc_scene = loom_scene_3d::DocumentScene::new(loom_scene_3d::Trust::Untrusted);
    doc_scene.driver.glyphs_available = true;
    doc_scene.driver.glyph_mask = Some(zero_mask);
    doc_scene.driver.raster_size = Some([3000, 3000]);
    let oversized = doc_scene
        .frame(
            &snap,
            root,
            0.,
            [3000., 3000.],
            &mut loom_scene_3d::NoPhysics,
            &mut loom_scene_3d::Rest,
        )
        .unwrap();
    assert!(oversized.ascii.is_none());
    doc_scene.driver.raster_size = Some([101, 83]);
    let fitted = doc_scene
        .frame(
            &snap,
            root,
            0.,
            [101., 83.],
            &mut loom_scene_3d::NoPhysics,
            &mut loom_scene_3d::Rest,
        )
        .unwrap();
    assert!(fitted.ascii.is_some());

    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 0., true).unwrap());
    assert!(scenes.images().is_empty());

    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert_ne!(scenes.images()[0].pixels.as_ref(), previous.as_slice());
}
