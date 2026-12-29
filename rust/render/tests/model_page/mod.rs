use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::{
    ModelLibrary, ModelResource, ScenePictures, Trust as SceneTrust, demo_model,
};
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
};
use std::sync::Arc;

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

pub fn hero() -> Arc<ModelResource> {
    ModelLibrary::default()
        .asset("hero.glb", None, Some(&demo_model(false)), SceneTrust::App)
        .unwrap()
}

pub fn played(
    model: &str,
    frames: usize,
    events: &[(usize, Event<'_>)],
) -> (Vec<Arc<[u8]>>, String) {
    played_by(hero(), model, frames, events)
}

pub fn played_by(
    hero: Arc<ModelResource>,
    model: &str,
    frames: usize,
    events: &[(usize, Event<'_>)],
) -> (Vec<Arc<[u8]>>, String) {
    let source = format!(
        "import g3d\nstate paused = false\nstate rate = 0\nstate heard = \"\"\n\
         on animationEvent(name, id, clip) {{ heard = \"\\(heard)\\(name) \\(id) \\(clip), \" }}\n\
         on play(clip) {{ g3d.play(\"hero\", clip) }}\non stop() {{ g3d.stop(\"hero\") }}\n\
         on speed(value) {{ g3d.setSpeed(\"hero\", value) }}\non seek(value) {{ g3d.setTime(\"hero\", value) }}\n\
         on joint(name) {{ heard = \"\\(g3d.jointPosition(\"hero\", name))\" }}\n\
         Scene3D(camera: .ortho(size: 4, position: [0, 1.5, 10], target: [0, 1.5, 0]), shadows: false) {{\n\
         Model(\"hero.glb\"){model}\n}}.frame(width: 96, height: 96)"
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
    let bytes = loom_compiler::compile(&source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut surface = Surface {
        viewport: Size {
            width: 96.,
            height: 96.,
        },
        now: 1.,
        ..Surface::default()
    };
    let actions =
        ["g3d.play", "g3d.stop", "g3d.setSpeed", "g3d.setTime"].map(|name| NamedBinding {
            name,
            kind: Kind::Action,
            access: Trust::App,
            min_arguments: 1,
            max_arguments: 5,
            replies: &[],
        });
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &actions, surface, &mut Host).unwrap();
    let mut pictures = ScenePictures::default();
    pictures.models.push(("hero.glb".into(), hero));
    let shown = (0..frames)
        .map(|frame| {
            surface.now = 1. + frame as f64 / 16.;
            let now: Vec<_> = events
                .iter()
                .filter(|(at, _)| *at == frame)
                .map(|(_, event)| event.clone())
                .collect();
            pictures
                .prepare_frame(&page.step(&now, &[], surface, &mut Host).unwrap(), 1., true)
                .unwrap();
            pictures.images()[0].pixels.clone()
        })
        .collect();
    let heard = page.with_session(|session| match session.state()[2] {
        Value::String(text) => Ok(session.values().string(text)?.to_owned()),
        _ => panic!("no text"),
    });
    (shown, heard.unwrap())
}
