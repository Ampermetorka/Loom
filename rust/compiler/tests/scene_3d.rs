#![forbid(unsafe_code)]

use loom_compiler::{CompileError, Compiled, Options, Trust, compile, libraries::Libraries};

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
