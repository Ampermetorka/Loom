#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};

fn compiles(source: &str) -> bool {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile(source, &options).is_ok()
}

#[test]
fn unknown_fields_labels_materials_and_kinds_are_errors() {
    for (wrong, right) in [
        ("Physics(fields: [.updraft(strength: 1)]) { Rect() }", "Physics(fields: [.wind(strength: 1)]) { Rect() }"),
        ("Physics(fields: [.wind(power: 1)]) { Rect() }", "Physics(fields: [.wind(strength: 1)]) { Rect() }"),
        ("Physics { Rect().body(.soft, minVolume: 1) }", "Physics { Rect().body(.soft, minArea: 1) }"),
        ("Physics { Rect().body(.dynamic, material: .foam) }", "Physics { Rect().body(.dynamic, material: .rubber) }"),
        ("Scene3D(fields: [.drag(force: 2)]) { Mesh(.box) }", "Scene3D(fields: [.drag(strength: 2)]) { Mesh(.box) }"),
        ("Scene3D(gravity: [0, -10, 0]) { Mesh(.box).body3d(.fluid) }", "Scene3D(gravity: [0, -10, 0]) { Mesh(.box).body3d(.soft) }"),
    ] {
        assert!(!compiles(wrong), "{wrong}");
        assert!(compiles(right), "{right}");
    }
}
