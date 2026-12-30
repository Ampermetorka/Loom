#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_motion::{Rect, transforms::Affine};
use loom_runtime::{
    access::AccessHost,
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}, tree::Kind},
    model::{Frame, SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer { unreachable!() }
    fn image(&mut self, _: &str) -> Size { Size::default() }
}

fn check(scale: f64, expected: [f64; 4]) {
    let source = format!(r#"
state on = false
on turn() {{ withAnimation(1) {{ on = !on }} }}
ZStack(alignment: .topLeading) {{
    if on {{ ZStack(alignment: .topLeading) {{
        Rect().frame(width: 20, height: 20).offset(x: 5).matchedGeometry("m").animation("linear", duration: 1).id("new")
    }}.frame(width: 50, height: 50).scale({scale}).margin(leading: 50, top: 50) }}
    else {{ Rect().frame(width: 40, height: 20).scale(0.5).matchedGeometry("m") }}
}}.fillWidth().fillHeight()
"#);
    let options = Options {
        trust: loom_compiler::Trust::App, prelude: None, libraries: &Libraries::standard(),
        resolver: None, source_id: None, lints: false, pixels: false,
    };
    let bytes = loom_compiler::compile(&source, &options).unwrap().document.encoded().unwrap();
    let surface = |now| Surface { viewport: Size { width: 200., height: 160. }, now, ..Surface::default() };
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface(0.), &mut Host).unwrap();
    let old = page.snapshot().unwrap();
    let before = old.display.layers.iter().find(|l| old.layout.layout.tree.n(l.element).kind == Kind::Rect).unwrap();
    let turn = old.layout.mounted_transform(before.element, before.frame, false).unwrap().0.unwrap();
    let rect = |f: Frame| Rect::new(f.x, f.y, f.width, f.height);
    let original = turn.flattened(Default::default()).rect(rect(before.frame));
    assert_eq!(original, Rect::new(10., 5., 20., 10.));

    page.step(&[Event::Set(SlotId(0), Input::Bool(true))], &[], surface(1.), &mut Host).unwrap();
    let target = page.named_instance("new").unwrap();
    let snap = page.snapshot().unwrap();
    let layer = snap.display.layers.iter().find(|l| l.instance == target).unwrap();
    let parent = snap.layout.layout.tree.host(layer.element).unwrap();
    let container = snap.display.layers.iter().find(|l| l.element == parent).unwrap();
    let outer = snap.layout.mounted_transform(parent, container.frame, false).unwrap().0
        .map_or(Affine::IDENTITY, |m| m.flattened(Default::default()));
    let [flight] = snap.display.flight_groups() else { panic!("expected one matched view") };
    let shown = flight.transform.bounds(layer.frame);
    let local = [shown.x - container.frame.x, shown.y - container.frame.y, shown.width, shown.height];
    let child = snap.layout.mounted_transform(layer.element, shown, false).unwrap().0.unwrap();
    let painted = outer.rect(child.flattened(Default::default()).rect(rect(shown)));
    assert!(local.iter().zip(expected).all(|(got, wanted)| (got - wanted).abs() <= 0.01),
        "local {local:?}, expected {expected:?}, painted {painted:?}, old {original:?}");
    assert_eq!(painted, original);
}

#[test]
fn scaled_and_shifted_views_start_where_the_old_one_was_seen() {
    check(2., [-12.5, -10., 10., 5.]);
}

#[test]
fn a_shifted_view_in_an_unscaled_parent_keeps_the_old_bounds() {
    check(1., [-45., -45., 20., 10.]);
}
