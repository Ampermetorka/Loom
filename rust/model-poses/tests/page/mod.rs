use loom_compiler::{Options, libraries::Libraries};
use loom_model_poses::Model;
use loom_runtime::{binary::DecodeProfile, document, session::Session};
use loom_scene_3d::{Assets, DocumentScene, ModelResource, Trust};
use std::sync::Arc;

pub fn resource(payload: &[u8]) -> Arc<ModelResource> {
    Assets::<Model<'static>>::default()
        .asset("model", None, Some(payload), Trust::App)
        .unwrap()
}

pub fn on_page(state: &str, nodes: &str, check: impl FnOnce(&mut DocumentScene, &mut Session<'_>)) {
    on_scene(state, "", nodes, check);
}

pub fn in_view(view: &str, state: &str, nodes: &str, check: impl FnOnce(&mut DocumentScene, &mut Session<'_>)) {
    let libraries = Libraries::standard();
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let source = format!(
        "{state}\nScene3D({view}) {{\n{nodes}\n}}.frame(width: 320, height: 200)"
    );
    let bytes = loom_compiler::compile(&source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut session = Session::open(
        document::decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    check(&mut DocumentScene::new(Trust::App), &mut session);
}

pub fn on_scene(
    state: &str,
    arguments: &str,
    nodes: &str,
    check: impl FnOnce(&mut DocumentScene, &mut Session<'_>),
) {
    let view = "camera: .perspective(fov: 40, position: [0, 3, 8], target: [0, 0.5, 0]), shadows: false";
    in_view(&format!("{view}{arguments}"), state, nodes, check);
}
