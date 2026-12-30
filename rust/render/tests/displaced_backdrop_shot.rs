#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::{Frame, list, scene_drawing::SceneDrawing, software::paint};
use loom_runtime::{
    access::AccessHost,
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
    let drawing = SceneDrawing::new(view.display.drawing().unwrap(), frame, &(), view.display)
        .expect("a bending backdrop must not stop the page from drawing");
    let target = list::Surface { width: 20., height: 20., scale: 1., effects: true };
    paint(target, drawing.list(), &drawing.content).unwrap().bgra().to_vec()
}

fn at(pixels: &[u8], x: usize, y: usize) -> &[u8] {
    &pixels[(y * 20 + x) * 4..][..4]
}

/// `TurnedTests.testTheMapOfADisplacedBackdropIsNeverSeen`: the Swift shot is the red
/// behind, [255, 0, 0], and `surface.md` says nothing is drawn in `loom shot`.
#[test]
fn a_bending_backdrop_leaves_what_is_behind_it_without_a_window() {
    let map = r##"Rect().fill("#00ff00").frame(width: 10, height: 10)"##;
    for part in [
        map.to_string(),
        format!("for n in [1, 2] key n {{ {map} }}"),
        format!("for n in [1, 2] key n {{ if n > 1 {{ {map} }} }}"),
    ] {
        let pixels = painted(&format!(
            r##"ZStack {{
    Rect().fill("#ff0000").fillWidth().fillHeight()
    ZStack {{ {part} }}.backdrop(material: "displacement", displacement: 20)
}}.fillWidth().fillHeight()"##
        ));
        assert_eq!(at(&pixels, 10, 10), [0, 0, 255, 255], "{part}");
        assert_eq!(at(&pixels, 1, 1), [0, 0, 255, 255], "{part}");
    }
}
