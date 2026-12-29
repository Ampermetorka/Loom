#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::{Frame, list::Surface, scene_drawing::SceneDrawing, software::paint};
use loom_runtime::{
    binary::DecodeProfile,
    display::{Effect, Grid, Scene, Stage, Step},
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

struct Host;

impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn shown(view: &str) -> Vec<(usize, Vec<u8>)> {
    let source = format!(r##"
        state away = true
        ZStack {{
            Rect().fill("#0000ff").frame(width: 60, height: 40)
            ZStack {{ Rect().fill("#ff0000").frame(width: 34, height: 20) {view} }}.frame(width: 20, height: 20)
        }}.frame(width: 60, height: 40)
    "##);
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = loom_compiler::compile(&source, &options).unwrap().document.encoded().unwrap();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let (mut page, mut scene) = (PageLayout::default(), Scene::default());
    let size = Size { width: 60., height: 40. };
    [true, false, true].into_iter().zip(0..).map(|(away, time)| {
        session.step(&[Event::Set(SlotId(0), Input::Bool(away))]).unwrap();
        page.show(&mut session, &mut Host, size).unwrap();
        page.scene_at(Stage::at(f64::from(time)), size, Grid::default(), &mut scene);
        let groups = scene.commands.iter().filter(|command| matches!(command.step, Step::Group { effect: Effect::Composite(_), .. })).count();
        let bounds = Frame { x: 0., y: 0., width: size.width, height: size.height };
        let display = Default::default();
        let drawing = SceneDrawing::new(&scene, bounds, &(), &display).unwrap();
        let surface = Surface { width: 60., height: 40., scale: 1., effects: true };
        (groups, paint(surface, drawing.list(), &drawing.content).unwrap().bgra().to_vec())
    }).collect()
}

#[test]
fn a_cutout_that_is_not_drawn_leaves_its_siblings_as_they_are() {
    let cutter = r##"Rect().fill("#00ff00").frame(width: 10, height: 10).blend("destinationOut")"##;
    let [plain, ..] = &shown("")[..] else { panic!("three frames") };
    assert_eq!(plain.0, 0);
    for view in [
        format!("{cutter}.hidden(away)"),
        format!("Group {{ {cutter} }}.hidden(away)"),
        format!("if true {{ {cutter}.hidden(away) }}"),
        format!("if !away {{ {cutter} }}"),
    ] {
        let [before, cut, after] = &shown(&view)[..] else { panic!("three frames") };
        assert_eq!(cut.0, 1, "{view}");
        assert!(cut.1 != plain.1, "{view}");
        assert!(before == plain && after == plain, "{view}: {} {}", before.0, after.0);
    }
}
