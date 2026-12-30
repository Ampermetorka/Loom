use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    host::{Kind, NamedBinding},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{Trust, Value},
    page::{Page, Surface},
    session::Event,
    values::Values,
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        panic!()
    }
    fn image(&mut self, _: &str) -> Size {
        panic!()
    }
}

fn written(values: Values<'_>, value: Value) -> String {
    match value {
        Value::Null => "nil".into(),
        Value::Bool(is) => is.to_string(),
        Value::String(id) => values.string(id).unwrap().into(),
        Value::List(id) => {
            let items = values.list(id).unwrap().iter().map(|&item| written(values, item));
            format!("[{}]", items.collect::<Vec<_>>().join(", "))
        }
        _ => values.double(value).unwrap().to_string(),
    }
}

pub struct ScenePage {
    page: Page<'static>,
    scenes: ScenePictures,
    surface: Surface,
}

impl ScenePage {
    pub fn open(source: &str) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let document = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let place = NamedBinding {
            name: "g3d.place",
            kind: Kind::Action,
            access: Trust::App,
            min_arguments: 4,
            max_arguments: 4,
            replies: &[],
        };
        let surface = Surface { viewport: Size { width: 64., height: 200. }, ..Surface::default() };
        let page = Page::open_owned(&document, Trust::App, &[], &[place], surface, &mut Host).unwrap();
        let mut scenes = ScenePictures::default();
        scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
        Self { page, scenes, surface }
    }

    pub fn state_after(&mut self, frames: usize, events: &[Event<'_>]) -> Vec<String> {
        for step in 0..frames {
            self.surface.now += 1. / 60.;
            let frame = self.page.step(if step == 0 { events } else { &[] }, &[], self.surface, &mut Host).unwrap();
            self.scenes.prepare_frame(&frame, 1., true).unwrap();
        }
        let frame = self.page.snapshot().unwrap();
        frame.session.state().iter().map(|&value| written(frame.session.values(), value)).collect()
    }
}
