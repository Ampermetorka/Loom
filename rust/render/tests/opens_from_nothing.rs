#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::Step,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
    session::Event,
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size::default(),
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn halfway(views: &str) -> Vec<[f64; 2]> {
    let source = format!(
        "state open = false\nstate page = 0\non toggle() {{ withAnimation(0.4) {{ open = !open; page = 1 }} }}\nVStack(spacing: 0, align: .leading) {{ {views} }}"
    );
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = loom_compiler::compile(&source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut surface = Surface {
        viewport: Size {
            width: 160.,
            height: 200.,
        },
        ..Surface::default()
    };
    let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let _ = page.snapshot().unwrap();
    surface.now = 1.;
    page.step(&[Event::Handler("toggle", &[])], &[], surface, &mut Host)
        .unwrap();
    surface.now = 1.2;
    let shown = page.step(&[], &[], surface, &mut Host).unwrap();
    let commands = &shown.display.drawing().unwrap().commands;
    let boxes = commands.iter().filter_map(|command| match command.step {
        Step::Fill { shell, .. } if shell.frame.width != 100. => {
            Some([shell.frame.width, shell.frame.height])
        }
        _ => None,
    });
    boxes.collect()
}

const GROWS: &str =
    r##"Rect().fill("#ff0000").frame(width: open ? 60 : 0, height: open ? 40 : 0)"##;

#[test]
fn a_box_grows_from_nothing_in_the_corner_of_its_parent() {
    let within = |align: &str| {
        halfway(&format!(
            "ZStack(align: {align}) {{ {GROWS} }}.frame(width: 100, height: 40, align: {align})"
        ))
    };
    let center = within(".center");
    let [[width, height]] = center[..] else {
        panic!("one box is drawn: {center:?}")
    };
    assert!(width > 0. && width < 60. && height > 0. && height < 40.);
    assert_eq!(within(".topLeading"), center);
}

#[test]
fn a_box_that_was_not_shown_before_does_not_grow() {
    for views in [
        format!("if open {{ {GROWS} }}"),
        format!(
            "ViewThatFits {{ Rect().fill(\"#0000ff\").frame(width: open ? 400 : 100, height: 40) ZStack(align: .topLeading) {{ {GROWS} }} }}"
        ),
        format!(
            "Pager(selection: page) {{ Rect().fill(\"#0000ff\").frame(width: 100, height: 40) ZStack(align: .topLeading) {{ {GROWS} }}.frame(width: 100, height: 40, align: .topLeading) }}.frame(width: 100, height: 40)"
        ),
    ] {
        assert_eq!(halfway(&views), [[60., 40.]], "{views}");
    }
}
