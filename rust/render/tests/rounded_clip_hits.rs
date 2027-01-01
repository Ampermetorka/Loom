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

fn open(source: &str) -> Page<'static> {
    let libraries = Libraries::standard();
    let options = Options { trust: loom_compiler::Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap().leak();
    let surface = Surface { viewport: Size { width: 400., height: 400. }, reduces_motion: true, ..Surface::default() };
    Page::open_bytes(bytes, Trust::App, &[], &[], surface, &mut Host).unwrap()
}

fn across_top(page: &mut Page<'_>, mut hit: impl FnMut(&mut Page<'_>, Point) -> bool) -> [bool; 3] {
    let clip = page.named_instance("clip").unwrap();
    let frame = page.inspected_frame(clip).unwrap();
    assert_eq!(frame.width, 100.);
    [2., 50., 98.].map(|x| hit(page, Point { x: frame.x + x, y: frame.y + 2. }))
}

fn raised(shape: &str, parent: bool) -> [bool; 3] {
    let (a, b) = if parent { (".aboveNatives()", "") } else { ("", ".aboveNatives()") };
    let mut page = open(&format!(r#"ZStack {{ ZStack {{ Rect().frame(width: 100, height: 100).background(.red){a} }}.frame(width: 100, height: 100){shape}.clip(){b}.id("clip") }}.fillWidth().fillHeight()"#));
    across_top(&mut page, |page, point| page.foreground_hit(point).unwrap())
}

#[test]
fn rounded_clip_leaves_its_corners_to_the_native_view() {
    assert_eq!(raised(".cornerRadius(48)", true), [false, true, false]);
    assert_eq!(raised(".cornerRadius(48)", false), [false, true, false]);
}

#[test]
fn rounded_clip_takes_no_click_in_its_corners() {
    let mut page = open(r#"ZStack { ZStack { Rect().frame(width: 100, height: 100).background(.red).onTap {} }.frame(width: 100, height: 100).cornerRadius(48).clip().id("clip") }.fillWidth().fillHeight()"#);
    assert_eq!(across_top(&mut page, |page, point| page.takes_click(point, false).unwrap()), [false, true, false]);
}
