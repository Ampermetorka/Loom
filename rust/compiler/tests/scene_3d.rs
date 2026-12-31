#![forbid(unsafe_code)]

use loom_compiler::{
    CompileError, Compiled, Options, PropKey, PropValue, Record, Trust, Value, compile, libraries::Libraries,
};

fn compiled(source: &str, trust: Trust) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust,
            libraries: &libraries,
            prelude: None,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
}

fn accepts(source: &str, trust: Trust) {
    if let Err(error) = compiled(source, trust) {
        panic!("{source}: {error}");
    }
}

fn rejects(source: &str, trust: Trust) -> String {
    match compiled(source, trust) {
        Ok(_) => panic!("compiled: {source}"),
        Err(error) => error.to_string(),
    }
}

fn refuses(source: &str, message: &str) {
    let error = rejects(source, Trust::App);
    assert!(error.contains(message), "{source}: {error}");
}

fn scene(node: &str) -> String {
    format!(r##"Scene3D(background: "#000") {{ {node} }}.frame(height: 100)"##)
}

fn accepts_node(node: &str) {
    accepts(&scene(node), Trust::App);
}

fn rejects_node(node: &str) -> String {
    rejects(&scene(node), Trust::App)
}

#[test]
fn scenes_and_their_nodes_have_properties_of_their_own() {
    let numbers = [PropKey::Allow, PropKey::Scene3d, PropKey::Node3d].map(|key| key as u16);
    assert_eq!(numbers, [161, 162, 163]);
    let keys = |source: &str| -> Vec<_> {
        let nodes = compiled(source, Trust::App).unwrap().document.nodes;
        nodes
            .iter()
            .flat_map(|node| &node.props)
            .map(|prop| prop.key)
            .filter(|key| numbers[1..].contains(&(*key as u16)))
            .collect()
    };
    let flat = r#"VStack { Text("a"); Scene3D(perspective: 400) { Rect().frame(width: 10, height: 10) } }"#;
    assert_eq!(keys(flat), []);
    assert_eq!(keys(&scene("Mesh(.box)")), [PropKey::Node3d, PropKey::Scene3d]);
}

#[test]
fn voxel_palette_matches_equivalent_characters_in_the_grid() {
    let page = scene("Voxels(palette: [\"é\": 1, \"a\u{308}\": 2], size: [4, 1, 1], data: \"e\u{301}é.ä\")");
    let document = compiled(&page, Trust::App).unwrap().document;
    let model = document.nodes.iter().find_map(|node| match node.prop(PropKey::Node3d) {
        Some(PropValue::Constant(Value::Record(record))) => record.get("model")?.as_record(),
        _ => None,
    });
    assert_eq!(model.unwrap().get("grid").and_then(Value::as_str), Some("2CAB"));
}

#[test]
fn scene_structure_and_voxel_data_are_checked() {
    for source in [
        r#"Scene3D(camera: .ortho(size: 4)) { Text("x") }"#,
        r#"Scene3D(camera: .fisheye(fov: 4)) { }"#,
        r#"Scene3D(camera: .ortho(size: 4), wind: 2) { }"#,
        r#"Scene3D(camera: .ortho(size: 4)) { Voxels("missing") }"#,
        "voxels a(palette: [\"x\": \"#fff\"], size: [2, 1, 1], data: \"x\")\nScene3D(camera: .ortho(size: 4)) { Voxels(\"a\") }",
        "voxels a(palette: [\"x\": \"#fff\"], size: [1, 1, 1], data: \"y\")\nScene3D(camera: .ortho(size: 4)) { Voxels(\"a\") }",
        r#"Scene3D(camera: .ortho(size: 4)) { Mesh(.box) { Mesh(.box) } }"#,
    ] {
        rejects(source, Trust::App);
    }
    accepts(
        "component Tree(x) { Mesh(.cylinder).position([x, 0.5, 0]) }\nScene3D(camera: .ortho(size: 4)) { Tree(x: 1); if true { Light(.ambient) } }",
        Trust::App,
    );
}

#[test]
fn a_camera_and_a_body_refuse_what_a_game_does_not_have() {
    for (source, message) in [
        ("import g3d\nScene3D(camera: .follow(\"a\", wobble: 1)) { }", "wobble"),
        ("import g3d\nScene3D { Mesh(.box).body3d(.platformer) }", "body3d type is one of"),
        ("import g3d\nScene3D { Mesh(.box).body3d(.dynamic, layers: \"a\") }", "layers"),
    ] {
        refuses(source, message);
    }
}

#[test]
fn a_body_and_its_joints_are_kept_in_the_record_of_their_node() {
    let page = r#"Scene3D(camera: .ortho(size: 8), gravity: [0, -5, 0]) {
    Mesh(.box).body3d(.kinematic, shape: .capsule, friction: 0.2).joint3d(to: "a", kind: .hinge, motor: 90).joint3d(kind: .spring, hertz: 3).id("b")
}.frame(height: 100)"#;
    let document = compiled(page, Trust::App).unwrap().document;
    let node = document
        .nodes
        .iter()
        .find_map(|node| match node.prop(PropKey::Node3d) {
            Some(PropValue::Constant(Value::Record(record))) => Some(record),
            _ => None,
        })
        .unwrap();
    let text = |record: &Record, key| record.get(key).unwrap().as_str().unwrap().to_owned();
    let body = node.get("body").unwrap().as_record().unwrap();
    assert_eq!([text(body, "type"), text(body, "shape")], ["kinematic", "capsule"]);
    let joints: Vec<_> =
        node.get("joints").unwrap().as_list().unwrap().iter().map(|joint| joint.as_record().unwrap()).collect();
    assert_eq!(joints.len(), 2);
    assert_eq!([text(joints[0], "kind"), text(joints[0], "to")], ["hinge", "a"]);
    assert_eq!(text(joints[1], "kind"), "spring");
    for (modifier, message) in [
        (".body3d(.floating)", "body3d type is one of"),
        (".body3d(.dynamic, shape: .cone)", "body3d shape is one of"),
        (".body3d(.dynamic, wobble: 2)", "wobble"),
        (".joint3d(to: \"a\", kind: .unknown)", "joint3d kind is one of"),
    ] {
        refuses(&format!("Scene3D(camera: .ortho(size: 4)) {{ Mesh(.box){modifier} }}"), message);
    }
}

#[test]
fn a_navigation_grid_checks_its_arguments() {
    let farm = r#"import g3d
state layout = [[0, 0, 12, 1], [6, 6, 1.5]]
state route = []
state ok = false
state spot = []
on go(x, z) {
    route = g3d.path("farm", [-8, -8], [x, z], 0.3) ?? []
    ok = g3d.reachable("farm", [-8, -8], [x, z], 0.3) ?? false
    spot = g3d.nearestFree("farm", [x, z], 0.3) ?? []
}
Scene3D(camera: .perspective(position: [0, 14, 14])) {
    NavGrid("farm", origin: [-10, -10], size: [20, 20], cell: 0.5, blocked: layout, open: [[0, 0, 1.6, 3]])
    Mesh(.plane).size([20, 1, 20])
}.frame(height: 200)"#;
    for source in [farm, "Scene3D(camera: .ortho) { NavGrid(size: [10, 10]).id(\"a\") }"] {
        compiled(source, Trust::Untrusted).unwrap();
    }
    for (grid, message) in [
        ("NavGrid(\"a\", cell: 0.5)", "needs size"),
        ("NavGrid(\"a\", size: [10, 10], cell: 0)", "cell:"),
        ("NavGrid(\"a\", size: [10, -1])", "size:"),
        ("NavGrid(\"a\", size: [10, 10], blocked: [[1, 2]])", "blocked:"),
        ("NavGrid(\"a\", size: [10, 10], open: [[\"x\": 1, \"y\": 2]])", "open:"),
        ("NavGrid(\"a\", size: [10, 10], speed: 2)", "NavGrid takes"),
        ("NavGrid(\"a\", size: [10, 10]).position([1, 0, 0])", ".id"),
        ("NavGrid(\"a\", size: [10, 10]) { Mesh(.box) }", "children"),
    ] {
        refuses(&format!("Scene3D(camera: .ortho) {{ {grid} }}"), message);
    }
}

#[test]
fn glyph_materials_and_grass_are_checked() {
    for node in [
        r##"Mesh(.box).material(.glyphs("#a08060", alphabet: "stone", scale: 2, fill: 0.1, grain: 0.4))"##,
        r##"Mesh(.box).material(.glyphs("#a08060", alphabet: .foliage))"##,
        r##"Mesh(.box).material(.glyphs("#a08060", alphabet: "#o+ "))"##,
        r##"GlyphGrass(area: [10, 10], density: 12, glyphs: "/|", holes: [[0, 0, 2]], paths: [[-5, 0, 5, 0, 1]]).position([0, 0.1, 0])"##,
        r##"Mesh(.box).material(.glyphs("#a08060", weight: "heavy"))"##,
        r##"Mesh(.box).material(.glyphs("#fff", live: true)) GlyphGrass(area: [4, 4], live: ["rate": 2, "wind": 1])"##,
        r##"Mesh(.plane).material(.water("#102030", live: ["rate": 1])) Mesh(.box).material(.glyphs("#fff", live: ["light": 2]))"##,
        r##"GlyphGrass(area: [4, 4], push: ["hero"], pushRadius: 1.4)"##,
    ] {
        accepts_node(node);
    }
    for node in [
        r##"Mesh(.box).material(.glyphs("#a08060", alphabet: "ж"))"##,
        r##"Mesh(.box).material(.glyphs("#a08060", scale: 0))"##,
        r##"Mesh(.box).material(.glyphs("#a08060", glow: 1))"##,
        r##"GlyphGrass(area: [10, 10], density: 1000)"##,
        r##"GlyphGrass(area: [10, 10], wind: 2)"##,
        r##"Mesh(.plane).material(.water("#0c2030", fill: 0.1))"##,
        r##"Mesh(.box).material(.glyphs("#a08060", weight: "thin"))"##,
        r##"Model("named.glb").material(.glyphs("#fff", alphabets: ["skin": ["glow": 1]]))"##,
        r##"Model("named.glb").material(.glyphs("#fff", alphabets: ["skin": "ж"]))"##,
        r##"Mesh(.box).material(.glyphs("#fff", live: ["speed": 1]))"##,
        r##"Mesh(.box).material(.glyphs("#fff", live: ["rate": 50]))"##,
        r##"Mesh(.box).material(.glyphs("#fff", cutout: 2))"##,
    ] {
        rejects_node(node);
    }
    accepts(
        r##"Scene3D(background: "#000", vignette: 0.45) { Mesh(.plane).material(.water("#0c2030", ripples: ["hero"])) }.frame(height: 100)"##,
        Trust::App,
    );
    let night = r##"Scene3D(camera: .perspective(fov: 30, position: [2.2, 2.4, 4.2], target: [0, 0.6, 0]), background: "#000000", shadows: false) {
    Light(.ambient, intensity: 0.03)
    Mesh(.box).size([1.6, 1.2, 1.6]).position([0, 0.6, 0]).material(.glyphs("#e0c090", alphabet: "stone", scale: 3, inkFloor: 1.5))
}.frame(width: 240, height: 180)"##;
    rejects(night, Trust::App);
    let too_many = (0..33).map(|k| format!(r##""m{k}": "#""##)).collect::<Vec<_>>().join(", ");
    let error = rejects_node(&format!(r##"Model("many.glb").material(.glyphs("#fff", alphabets: [{too_many}]))"##));
    assert!(error.contains("at most 32 materials, got 33"), "{error}");
}

#[test]
fn unicode_glyphs_stay_within_the_allowed_blocks() {
    for node in [
        r##"Particles3D(count: 20, glyphs: "₿$€")"##,
        r##"Particles3D(count: 20, glyphs: "*", collide: true, splash: "·°")"##,
        r##"Particles3D(count: 20, glyphs: "*", collide: true, splash: ["glyphs": "░▒", "count": 2])"##,
        r##"Mesh(.box).material(.glyphs("#fff", alphabet: "█▓▒░"))"##,
        r##"Mesh(.box).material(.glyphs("#fff", alphabets: ["hood": "♥★", "coat": ["alphabet": "─│┼"]]))"##,
        r##"GlyphGrass(area: [4, 4], glyphs: "↑↗⇡")"##,
        r##"Mesh(.plane).material(.water("#246", alphabet: "≈∼"))"##,
        r##"Particles3D(count: 20, glyphs: "⠁⠂⠄⡀")"##,
    ] {
        accepts_node(node);
    }
    for node in [
        r##"Particles3D(count: 20, glyphs: "😀")"##,
        r##"Particles3D(count: 20, glyphs: "❤️")"##,
        r##"Particles3D(count: 20, glyphs: "ж")"##,
        r##"Particles3D(count: 20, glyphs: "字")"##,
        r##"Particles3D(count: 20, glyphs: "₿₿₿₿₿₿₿₿₿₿₿₿₿₿₿₿₿")"##,
        r##"Particles3D(count: 20, glyphs: "   ")"##,
        r##"Particles3D(count: 20, glyphs: "*", collide: true, splash: "🌧")"##,
        r##"Mesh(.box).material(.glyphs("#fff", alphabets: ["hood": ["alphabet": "🐶"]]))"##,
        r##"GlyphGrass(area: [4, 4], glyphs: "🌱")"##,
    ] {
        rejects_node(node);
    }
    let error = rejects_node(r##"Particles3D(count: 20, glyphs: "*😀")"##);
    for part in ["U+1F600", "emoji", "currency"] {
        assert!(error.contains(part), "{error}");
    }
}

#[test]
fn particles_and_tilt_shift_arguments_are_checked() {
    accepts_node(
        r##"Particles3D(count: 500, velocity: [[0, -2, 0], [0, -1, 0]], glyphs: "*", collide: true, splash: ".,")"##,
    );
    for node in
        ["Particles3D(count: 50000)", "Particles3D(count: 5, mass: 2)", r#"Particles3D(count: 5, follow: "sky")"#]
    {
        rejects_node(node);
    }
    accepts(
        r##"Scene3D(background: "#000", tiltShift: [0.55, 0.12, 6]) { Mesh(.box) }.frame(height: 100)"##,
        Trust::App,
    );
    accepts(
        "state on = true\nstate k = 0.5\nScene3D(background: \"#000\", tiltShift: on ? [k, 0.1, k * 8] : nil) { Mesh(.box) }.frame(height: 100)",
        Trust::App,
    );
    for bad in ["[0.5, 0.1]", "[1.5, 0.1, 6]", "[0.5, 0.6, 6]", "[0.5, 0.1, 30]", "6", "\"on\""] {
        rejects(
            &format!(r##"Scene3D(background: "#000", tiltShift: {bad}) {{ Mesh(.box) }}.frame(height: 100)"##),
            Trust::App,
        );
    }
}

fn dog(modifiers: &str) -> String {
    format!(
        r##"Scene3D(camera: .perspective(fov: 40, position: [0, 2.5, 7], target: [0, 0.6, 0]), background: "#000000", shadows: false) {{
    Light(.ambient, intensity: 0.7)
    Light(.directional, intensity: 0.6, direction: [-0.3, -1, -0.5])
    Model("dog.glb"){modifiers}.id("dog")
}}.frame(width: 240, height: 180)"##
    )
}

#[test]
fn material_colors_are_checked() {
    accepts(
        &dog(r##".materialColors(["hood": "#111111", "coat": ["color": "#f4f1ea", "texture": false, "tint": true]])"##),
        Trust::App,
    );
    let too_many = (0..=32).map(|k| format!(r##""m{k}": "#111111""##)).collect::<Vec<_>>().join(", ");
    for modifiers in [
        r#".materialColors(["hood": "black-ish"])"#.to_string(),
        r##".materialColors(["hood": ["colour": "#111"]])"##.to_string(),
        r#".materialColors(["hood": ["texture": false]])"#.to_string(),
        r##".materialColors("#111111")"##.to_string(),
        format!(".materialColors([{too_many}])"),
    ] {
        rejects(&dog(&modifiers), Trust::App);
    }
}

#[test]
fn ascii_scene_options_are_checked() {
    for (source, message) in [
        ("Scene3D { Mesh(.box) }.ascii(cells: [6, 10])", "unknown .ascii argument cells"),
        ("Scene3D { Mesh(.box) }.ascii(cell: [6])", "[width, height]"),
        ("Scene3D { Mesh(.box) }.ascii(cell: [2, 10])", "4…32"),
        ("Scene3D { Mesh(.box) }.ascii(cell: [40, 10])", "4…32"),
        ("Scene3D { Mesh(.box) }.ascii(cell: [8, 4])", "6…48"),
        ("Scene3D { Mesh(.box) }.ascii(ramp: \"\")", "1…24 glyphs"),
        ("Scene3D { Mesh(.box) }.ascii(edgeGlyphs: \"|-\")", "4 glyphs"),
        ("Scene3D { Mesh(.box) }.ascii().ascii()", "one .ascii"),
        ("Scene3D { Mesh(.box).ascii(.lava) }", "one style"),
        ("Scene3D { Mesh(.box).ascii(style: .water) }", "one style"),
    ] {
        let error = rejects(source, Trust::App);
        assert!(error.contains(message), "{source}: {error}");
    }
}

const SHADERS: &str = r#"shader screenLens """
LOOM_MATERIAL(screenLens) {
    float2 bend = surface.normal.xy * float(loom_arg(u, 1, 0));
    half4 behind = inputs.sample0(surface.screen + bend);
    return u.args[0].w > 0 ? loom_color(u.args[0]) : behind;
}
"""
shader flatFill """
LOOM_FILL(flatFill) { return half4(1); }
"""
"#;

const SPRITES: &str = r#"shader paint """
LOOM_INSTANCE(paint) { return half4(half3(instance.args.rgb), 1.0h); }
"""
shader paintPlace """
LOOM_PLACE(paintPlace) {
    float4 at = u.args[0];
    return float4x4(float4(u.size.x * at.x, u.size.y * at.y, u.size.y * at.z, 0.0), u.args[1], float4(0.0), float4(1.0, 0.0, 0.0, 0.0));
}
"""
"#;

#[test]
fn material_shader_admission() {
    let scene = r#"Scene3D { Mesh(.box).material(.shader("screenLens", args: [0, 0.1], textures: [["asset": "pair"]])) }.frame(width: 40, height: 40)"#;
    accepts(&format!("{SHADERS}{scene}"), Trust::App);
    accepts(&format!("{SHADERS}{scene}"), Trust::User);
    let metal = r#"shader rawLens """
LOOM_MATERIAL(rawLens) { thread half4 *p = nullptr; return half4(1); }
"""
Scene3D { Mesh(.box).material(.shader("rawLens")) }
"#;
    accepts(metal, Trust::App);
    rejects(metal, Trust::User);
    for page in [
        r#"Scene3D { Mesh(.box).material(.shader("flatFill")) }"#,
        r#"Scene3D { Mesh(.box).material(.shader("screenLens", ink: 2)) }"#,
        r#"MetalView("screenLens")"#,
        r#"Rect().shader("screenLens")"#,
    ] {
        rejects(&format!("{SHADERS}{page}"), Trust::App);
    }
}

#[test]
fn sprite_shader_admission() {
    let scene = r#"Scene3D { Sprites3D("paint", [0.5, 0.5, 0.5, 0], [1, 0, 0, 1], instances: 1, place: "paintPlace", depth: .back) }.frame(width: 40, height: 40)"#;
    accepts(&format!("{SPRITES}{scene}"), Trust::User);
    for page in [
        r#"Scene3D { Sprites3D("paint", instances: 1) }"#,
        r#"Scene3D { Sprites3D("paint", place: "paintPlace") }"#,
        r#"Scene3D { Sprites3D("paintPlace", instances: 1, place: "paint") }"#,
        r#"Scene3D { Sprites3D("paint", instances: 1, place: "paintPlace", depth: .middle) }"#,
    ] {
        rejects(&format!("{SPRITES}{page}"), Trust::App);
    }
    rejects(&format!(r#"{SPRITES}Scene3D {{ Sprites3D("paint", instances: 600, place: "paintPlace") }}"#), Trust::User);
}

#[test]
fn emitters_and_gloss_are_checked() {
    let linear_scene = |node: &str| format!("Scene3D(camera: .perspective, linear: true) {{ {node} }}");
    accepts(
        &linear_scene(r#"Emitter3D(image: "spark", blend: .additive, from: .volume, direction: "random")"#),
        Trust::App,
    );
    for bad in [
        "Emitter3D(rate: 3)",
        r#"Emitter3D(image: "a", mass: 2)"#,
        r#"Emitter3D(image: "a", blend: "screen")"#,
        r#"Emitter3D(image: "a", spread: 270)"#,
        r#"Emitter3D(image: "a", direction: "up")"#,
        r#"Emitter3D(image: "a", fields: [["kind": "magnet"]])"#,
        r##"Mesh(.box).material(.gloss("#fff", shine: 1))"##,
        r##"Mesh(.box).material(.gloss("#fff", roughness: 3))"##,
        r##"Mesh(.box).material(.gloss("#fff", texture: ["asset": "a", "tile": 2]))"##,
        r##"Mesh(.box).material(.gloss("#fff", texture: ["asset": "a", "slide": ["speed": 2]]))"##,
    ] {
        rejects(&linear_scene(bad), Trust::App);
    }
    accepts(
        &linear_scene(
            r##"Mesh(.box).material(.gloss("#fff", texture: "a", emissive: ["asset": "b", "offset": [0, 1]], clearcoat: 0.5))"##,
        ),
        Trust::App,
    );
}

#[test]
fn mesh_geometry_takes_only_its_keys() {
    rejects(r#"Scene3D { Mesh(geometry: ["points": [1]]) }"#, Trust::App);
}

#[test]
fn mesh_shapes_are_checked_before_the_scene_is_built() {
    for name in ["box", "sphere", "plane", "cylinder"] {
        accepts_node(&format!("Mesh(.{name})"));
    }
    for shape in [".cone", r#""""#, r#""💥""#] {
        let error = rejects_node(&format!("Mesh({shape})"));
        assert!(error.contains("Mesh shape is one of"), "{shape}: {error}");
    }
}
