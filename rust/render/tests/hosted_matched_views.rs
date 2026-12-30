#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::{Display, Grid},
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
    let shown = group.map_or(layer.frame, |g| g.transform.bounds(layer.frame));
    let local = [
        rest.x + shown.x - layer.frame.x, rest.y + shown.y - layer.frame.y,
        rest.width + shown.width - layer.frame.width, rest.height + shown.height - layer.frame.height,
    ];
    assert!(local.iter().zip(expected).all(|(got, wanted)| (got - wanted).abs() <= 0.01), "at {time}: {local:?}, expected {expected:?}");
}

const SWAP: &str = r##"
if on { ZStack(alignment: .topLeading) { Rect().fill("#0000ff").frame(width: 80, height: 60).cornerRadius(20).matchedGeometry("m").animation("linear", duration: 1).id("new") }.margin(leading: 100, top: 40) }
else { Rect().fill("#0000ff").frame(width: 40, height: 20).cornerRadius(4).margin(leading: 10, top: 20).matchedGeometry("m").animation("linear", duration: 1).id("old") }
"##;

#[test]
fn a_view_moves_and_grows_out_of_the_one_that_went() {
    let mut page = open(SWAP);
    check(&mut page, 1., [-90., -20., 40., 20.]);
    check(&mut page, 1.5, [-45., -10., 60., 40.]);
    check(&mut page, 2., [0., 0., 80., 60.]);
}

#[test]
fn a_picture_taken_between_frames_does_not_change_where_the_move_starts() {
    let mut page = open(SWAP);
    let old = page.named_instance("old").unwrap();
    let snap = page.snapshot().unwrap();
    let element = snap.layout.element(old as usize).unwrap();
    Display::default().show_picture(snap.layout, element, Grid::default(), Some(snap.viewport)).unwrap();
    check(&mut page, 1., [-90., -20., 40., 20.]);
}

#[test]
fn a_view_moves_out_of_a_list_row_repeated_from_the_last_frame() {
    let mut page = open(r##"
List(spacing: 0) { for i in range(3) key i { ZStack(alignment: .topLeading) {
    Rect().fill("#00ff00").frame(width: 100, height: 40)
    if on ? i == 2 : i == 0 { Rect().fill("#ff0000").frame(width: 40, height: 40).matchedGeometry("m").animation("linear", duration: 1).id("new") }
} } }.fillWidth()
"##);
    for tick in 1..6 {
        page.step(&[], &[], surface(f64::from(tick) * 0.1), &mut Host).unwrap();
    }
    check(&mut page, 1., [0., -80., 40., 40.]);
}
