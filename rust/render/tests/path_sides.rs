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

#[test]
fn a_path_does_not_draw_the_sides_of_the_box_around_it() {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let surface = Surface {
        viewport: Size {
            width: 60.,
            height: 42.,
        },
        ..Surface::default()
    };
    for (shape, blend, strokes, sides) in [
        (r#"Path("M0 0 L60 0 L0 42 Z")"#, "", vec![None], 0),
        (
            r#"Path("M0 0 L60 0 L0 42 Z")"#,
            r#".blend("multiply")"#,
            vec![None],
            0,
        ),
        ("Rect()", "", vec![], 2),
    ] {
        let source = format!(
            r##"{shape}.fill("#085c96").frame(width: 60, height: 42).border("#ff7638", leading: 4, bottom: 3){blend}"##
        );
        let document = loom_compiler::compile(&source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut Host).unwrap();
        let snapshot = page.snapshot().unwrap();
        let commands = &snapshot.display.drawing().unwrap().commands;
        let paths = commands.iter().filter_map(|command| match command.step {
            Step::Path { stroke, .. } => Some(stroke.map(|stroke| stroke.width)),
            _ => None,
        });
        assert_eq!(paths.collect::<Vec<_>>(), strokes, "{source}");
        let drawn = commands.iter().filter(|command| match command.step {
            Step::Fill { shell, .. } => shell.frame.width < 60. || shell.frame.height < 42.,
            _ => false,
        });
        assert_eq!(drawn.count(), sides, "{source}");
    }
}
