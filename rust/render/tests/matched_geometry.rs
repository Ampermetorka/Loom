#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}},
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer { unreachable!() }
    fn image(&mut self, _: &str) -> Size { Size::default() }
}

fn surface(now: f64) -> Surface {
    Surface { viewport: Size { width: 200., height: 160. }, now, ..Surface::default() }
}

fn open(body: &str) -> Page<'static> {
    let source = format!(r#"
state on = false
on turn() {{ withAnimation(1) {{ on = !on }} }}
ZStack(alignment: .topLeading) {{ {body} }}.fillWidth().fillHeight()
"#);
    let options = Options {
        trust: loom_compiler::Trust::App, prelude: None, libraries: &Libraries::standard(),
        resolver: None, source_id: None, lints: false, pixels: false,
    };
    let bytes = loom_compiler::compile(&source, &options).unwrap().document.encoded().unwrap();
    Page::open_owned(&bytes, Trust::App, &[], &[], surface(0.), &mut Host).unwrap()
}

fn check(page: &mut Page<'_>, time: f64, expected: [f64; 4]) {
    let change = [Event::Set(SlotId(0), Input::Bool(true))];
    page.step(if time == 1. { &change } else { &[] }, &[], surface(time), &mut Host).unwrap();
    let target = page.named_instance("new").unwrap();
    let snap = page.snapshot().unwrap();
    let (index, layer) = snap.display.layers.iter().enumerate().find(|(_, layer)| layer.instance == target).unwrap();
    let rest = snap.layout.presentation(layer.element).0.frame;
    let group = snap.display.flight_groups().iter().find(|g| (g.start..g.start + g.count).contains(&(index as u32)));
    assert_eq!(group.is_some(), time < 2.);
    assert_eq!(snap.moves_on, time < 2.);
    let shown = group.map_or(layer.frame, |g| g.transform.bounds(layer.frame));
    let local = [
        rest.x + shown.x - layer.frame.x, rest.y + shown.y - layer.frame.y,
        rest.width + shown.width - layer.frame.width, rest.height + shown.height - layer.frame.height,
    ];
    assert!(local.iter().zip(expected).all(|(got, wanted)| (got - wanted).abs() <= 0.01), "at {time}: {local:?}, expected {expected:?}");
}

#[test]
fn a_picture_moves_without_its_padding() {
    let mut page = open(r#"
if on { Image("").matchedGeometry("m").animation("linear", duration: 1).frame(width: 100, height: 70).padding(leading: 20, top: 10).margin(leading: 100, top: 40).id("new") }
else { Image("").matchedGeometry("m").animation("linear", duration: 1).frame(width: 60, height: 40).padding(leading: 20, top: 20).id("old") }
"#);
    check(&mut page, 1., [20., 20., 40., 20.]);
    check(&mut page, 1.5, [70., 35., 60., 40.]);
    check(&mut page, 2., [120., 50., 80., 60.]);
}
