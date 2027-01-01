#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{access::AccessHost, controls::Point, layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}}, model::Trust, page::{Page, Surface}};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: item.text.len() as f64 * 8., height: 16. }, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size { Size::default() }
}

fn open(source: &str, right_to_left: bool) -> Page<'static> {
    let libraries = Libraries::standard();
    let options = Options { trust: loom_compiler::Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap().leak();
    let surface = Surface { viewport: Size { width: 400., height: 400. }, reduces_motion: true, right_to_left, ..Surface::default() };
    Page::open_bytes(bytes, Trust::App, &[], &[], surface, &mut Host).unwrap()
}

fn across_top(page: &mut Page<'_>, mut hit: impl FnMut(&mut Page<'_>, Point) -> bool) -> [bool; 3] {
    let clip = page.named_instance("clip").unwrap();
    let frame = page.inspected_frame(clip).unwrap();
    assert_eq!(frame.width, 100.);
    [2., 50., 98.].map(|x| hit(page, Point { x: frame.x + x, y: frame.y + 2. }))
}

fn raised(shape: &str, parent: bool, right_to_left: bool) -> [bool; 3] {
    let (a, b) = if parent { (".aboveNatives()", "") } else { ("", ".aboveNatives()") };
    let mut page = open(&format!(r#"ZStack {{ ZStack {{ Rect().frame(width: 100, height: 100).background(.red){a} }}.frame(width: 100, height: 100){shape}.clip(){b}.id("clip") }}.fillWidth().fillHeight()"#), right_to_left);
    across_top(&mut page, |page, point| page.foreground_hit(point).unwrap())
}

#[test]
fn a_clip_with_uneven_corners_leaves_only_the_rounded_one() {
    let shape = ".cornerRadius(topLeading: 48, topTrailing: 0, bottomLeading: 0, bottomTrailing: 0)";
    assert_eq!(raised(shape, true, false), [false, true, true]);
}

#[test]
fn right_to_left_swaps_the_uneven_corners() {
    let shape = ".cornerRadius(topLeading: 48, topTrailing: 0, bottomLeading: 0, bottomTrailing: 0)";
    assert_eq!(raised(shape, true, true), [true, true, false]);
    assert_eq!(raised(shape, false, true), [true, true, false]);
}
