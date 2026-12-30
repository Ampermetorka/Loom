#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::{Frame, list, scene_drawing::SceneDrawing, software::paint};
use loom_runtime::{
    access::AccessHost,
    display::Scene,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
};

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

/// The BGRA bytes of a page of 20 by 20 points at one pixel a point.
fn painted(source: &str) -> Vec<u8> {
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
    let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
    let side = 20.;
    let surface = Surface { viewport: Size { width: side, height: side }, ..Surface::default() };
    let page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let view = page.snapshot().unwrap();
    let frame = Frame { width: side, height: side, ..Frame::default() };
    // A plain page is painted from its layers; `loomc shot` draws every page as a scene.
    let mut scene = Scene::default();
    assert!(view.layout.display_scene(view.display, &mut scene));
    let drawing = SceneDrawing::new(&scene, frame, &(), view.display)
        .expect("one value out of range must not stop the page from drawing");
    let target = list::Surface { width: 20., height: 20., scale: 1., effects: true };
    paint(target, drawing.list(), &drawing.content).unwrap().bgra().to_vec()
}

fn at(pixels: &[u8], x: usize, y: usize) -> &[u8] {
    &pixels[(y * 20 + x) * 4..][..4]
}

/// Swift gives the value to `CALayer.opacity`, which shows anything above 1 as 1.
#[test]
fn an_opacity_above_one_shows_the_view_opaque() {
    let plain = painted(r##"Rect().fill("#ff0000").fillWidth().fillHeight()"##);
    assert_eq!(at(&plain, 10, 10), [0, 0, 255, 255]);
    let over = painted(r##"Rect().fill("#ff0000").fillWidth().fillHeight().opacity(1.5)"##);
    assert_eq!(over, plain);

    let half = r##"ZStack { Rect().fill("#ff0000").fillWidth().fillHeight().opacity(0.5) }.fillWidth().fillHeight()"##;
    assert_eq!(painted(&format!("{half}.opacity(3)")), painted(half));
}

/// `Canvas.swift` paints a radial gradient only when both of its radii are above zero.
#[test]
fn a_radial_gradient_without_a_radius_paints_nothing() {
    for end in ["[0.5, 1]", "[1, 0.5]", "[0.5, 0.5]"] {
        let pixels = painted(&format!(
            r##"ZStack {{
    Rect().gradient(colors: ["#ff0000", "#0000ff"], type: "radial", end: {end}).fillWidth().fillHeight()
    Rect().fill("#00ff00").frame(width: 4, height: 4)
}}.fillWidth().fillHeight()"##
        ));
        assert_eq!(at(&pixels, 10, 10), [0, 255, 0, 255], "end: {end}");
        assert_eq!(at(&pixels, 1, 1), [0, 0, 0, 0], "end: {end}");
    }
}

/// Core Animation and the Swift painter have no negative blur: the shadow is hard-edged.
#[test]
fn a_shadow_radius_below_zero_draws_a_hard_shadow() {
    let page = |radius: i32| {
        painted(&format!(
            r##"ZStack {{ Rect().fill("#ff0000").frame(width: 10, height: 10).shadow(color: "#000000", radius: {radius}, y: 4, opacity: 1) }}.fillWidth().fillHeight()"##
        ))
    };
    let hard = page(0);
    assert_eq!(at(&hard, 10, 10), [0, 0, 255, 255]);
    assert_eq!(at(&hard, 10, 17), [0, 0, 0, 255]);
    assert_eq!(page(-4), hard);
}
