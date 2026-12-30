#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{IDENTITY, Instance, Mesh, Renderer, Scene, Surface, Vertex};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Value},
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};
use loom_shader_program::{Input as ShaderInput, Machine};
use std::collections::HashSet;

const SOURCE: &str = r##"
shader sides """
LOOM_MATERIAL(sides) {
    float3 tint = surface.local.x < 0 ? float3(1, 0, 0) : loom_color(u.args[0]).rgb;
    float facing = dot(surface.localNormal, float3(0, 0, 1));
    float3 axis = surface.model * float3(1, 0, 0);
    return half4(half3(tint * facing * axis.x), 1);
}
"""
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000") {
    Mesh(geometry: ["positions": [-1, -1, 0, -0.2, -1, 0, -0.2, 1, 0, -1, 1, 0, 0.2, -1, 0, 1, -1, 0, 1, 1, 0, 0.2, 1, 0], "indices": [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]])
        .material(.shader("sides", args: ["#00FF00"]))
}.frame(width: 100, height: 100)
"##;

const SQUARE: &str = r#"["positions": [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], "indices": [0, 1, 2, 0, 2, 3]]"#;

fn compiler_trust(trust: Trust) -> loom_compiler::Trust {
    match trust {
        Trust::App => loom_compiler::Trust::App,
        Trust::User => loom_compiler::Trust::User,
        Trust::Untrusted => loom_compiler::Trust::Untrusted,
    }
}

fn runtime_trust(trust: Trust) -> loom_runtime::model::Trust {
    match trust {
        Trust::App => loom_runtime::model::Trust::App,
        Trust::User => loom_runtime::model::Trust::User,
        Trust::Untrusted => loom_runtime::model::Trust::Untrusted,
    }
}

fn compile_with(source: &str, trust: Trust) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: compiler_trust(trust),
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap_or_else(|e| panic!("{e}\n{source}"))
        .document
        .encoded()
        .unwrap()
}

fn open_session(bytes: &[u8], trust: Trust) -> Session<'_> {
    match trust {
        Trust::App => Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), runtime_trust(trust)).unwrap(),
        _ => Session::open_restricted(bytes, runtime_trust(trust), &[], &[]).unwrap(),
    }
}

fn draw_with(trust: Trust, source: &str) -> (Vec<u8>, Renderer) {
    let bytes = compile_with(source, trust);
    let session = open_session(&bytes, trust);
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(trust);
    let frame = scene
        .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let mut renderer = Renderer::default();
    let pixels = renderer.draw(frame.picture, 100, 100).unwrap().pixels.to_vec();
    (pixels, renderer)
}

fn draw(trust: Trust, source: &str) -> Vec<u8> {
    draw_with(trust, source).0
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * 100 + x) * 4;
    pixels[at..at + 4].try_into().unwrap()
}

fn material(body: &str, nodes: &str, camera: &str) -> String {
    format!(
        "shader made \"\"\"\nLOOM_MATERIAL(made) {{\n{body}\n}}\n\"\"\"\nScene3D(camera: {camera}, background: \"#000000\") {{\n    {nodes}\n}}.frame(width: 100, height: 100)\n"
    )
}

const ORTHO: &str = ".ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])";

fn near(a: f64, b: f64, accuracy: f64, label: &str) {
    assert!((a - b).abs() <= accuracy, "{label}: {a} is not {b} +- {accuracy}");
}

#[test]
fn loom_shader_materials_shade_custom_geometry_on_the_cpu_at_every_trust() {
    for trust in [Trust::Untrusted, Trust::User, Trust::App] {
        let pixels = draw(trust, SOURCE);
        assert_eq!(pixel(&pixels, 35, 50), [255, 0, 0, 255], "{trust:?}");
        assert_eq!(pixel(&pixels, 65, 50), [0, 255, 0, 255], "{trust:?}");
        assert_eq!(pixel(&pixels, 5, 5), [0, 0, 0, 255], "{trust:?}");
    }
}

#[test]
fn a_pattern_stays_sharp_inside_a_large_face() {
    let source = material(
        "return half4(half3(step(0.5, fract(surface.local.x * 2.5)), 0, 1), 1);",
        &format!("Mesh(geometry: {SQUARE}).material(.shader(\"made\"))"),
        ORTHO,
    );
    let pixels = draw(Trust::User, &source);
    for x in 26..74 {
        let place = ((x as f64 + 0.5) / 25. - 2.) * 2.5;
        let part = place - place.floor();
        let expected = [if part < 0.5 { 0 } else { 255 }, 0, 255, 255];
        for y in [30, 49, 70] {
            assert_eq!(pixel(&pixels, x, y), expected, "{x} {y}");
        }
    }
}

#[test]
fn every_pixel_of_a_slanted_face_gets_its_own_place_on_the_ray_of_the_camera() {
    let slanted = r#"Mesh(geometry: ["positions": [-1, -1, -1, 1, -1, 1, 1, 1, 1, -1, 1, -1], "indices": [0, 1, 2, 0, 2, 3]]).material(.shader("made"))"#;
    let camera = ".perspective(fov: 40, position: [0, 0, 6], target: [0, 0, 0])";
    let shot = |value: &str| {
        draw(
            Trust::User,
            &material(&format!("float3 v = {value}; return half4(half3(v * v), 1);"), slanted, camera),
        )
    };
    let world = shot("surface.world * 0.5 + 0.5");
    let local = shot("surface.local * 0.5 + 0.5");
    let view = shot("surface.view * 0.5 + 0.5");
    let local_view = shot("surface.localView * 0.5 + 0.5");
    let screen = shot("float3(surface.screen, 0)");
    let slope = (20. * std::f64::consts::PI / 180.).tan();
    let mut seen = 0;
    for y in 0..100 {
        for x in 0..100 {
            let u = (x as f64 + 0.5) / 100.;
            let v = (y as f64 + 0.5) / 100.;
            let a = (2. * u - 1.) * slope;
            let b = (1. - 2. * v) * slope;
            let away = 6. / (1. + a);
            let place = [a * away, b * away, a * away];
            if place[0].abs() >= 0.95 || place[1].abs() >= 0.95 {
                continue;
            }
            seen += 1;
            let back = [-place[0], -place[1], 6. - place[2]];
            let length = (back[0] * back[0] + back[1] * back[1] + back[2] * back[2]).sqrt();
            let middle = place.map(|c| c * 0.5 + 0.5);
            let towards = back.map(|c| c / length * 0.5 + 0.5);
            let expected = [
                (&world, middle),
                (&local, middle),
                (&view, towards),
                (&local_view, towards),
                (&screen, [u, v, 0.]),
            ];
            for (pixels, value) in expected {
                let shown = pixel(pixels, x, y);
                for i in 0..3 {
                    let level = value[i] * value[i] * 255.;
                    near(f64::from(shown[i]), level, 0.6, &format!("{x} {y} {i}"));
                }
            }
        }
    }
    assert!(seen > 1000, "{seen}");
}

#[test]
fn a_value_that_is_the_same_at_all_corners_is_the_same_inside_the_face() {
    let face = r#"Mesh(geometry: ["positions": [-1.1, -0.9, 0.3, 1.2, -1, 0.3, 0.9, 1.1, 0.3, -1, 1, 0.3], "indices": [0, 1, 2, 0, 2, 3]]).material(.shader("made"))"#;
    let camera = ".perspective(fov: 40, position: [1.3, 0.7, 4], target: [0, 0, 0])";
    for turns in [1, 64] {
        let body = format!(
            "float sum = 0; for (int i = 0; i < {turns}; i++) {{ for (int k = 0; k < {turns}; k++) {{ sum = sum * 0.5 + 0.25; }} }} float z = surface.local.z; return half4(half3(z == 0.3 ? 1 : 0, z == 0.3 ? 0 : 1, sum), 1);"
        );
        let pixels = draw(Trust::User, &material(&body, face, camera));
        let shown: Vec<[u8; 4]> = pixels.chunks_exact(4).map(|c| c.try_into().unwrap()).collect();
        assert_eq!(shown.iter().filter(|p| p[1] > 0).count(), 0);
        assert!(shown.iter().filter(|p| p[0] == 255).count() > 1500);
    }
}

#[test]
fn a_pattern_that_ends_exactly_at_the_sides_of_a_box_has_no_stray_pixels() {
    let camera = ".perspective(fov: 40, position: [0.4, 0.3, 5], target: [0, 0, 0])";
    for turns in [1, 64] {
        let body = format!(
            "float sum = 0; for (int i = 0; i < {turns}; i++) {{ for (int k = 0; k < {turns}; k++) {{ sum = sum * 0.5 + 0.25; }} }} float3 side = step(0.9, abs(surface.localNormal)); float place = dot(abs(surface.local), side); return half4(half3(fract(place * 6) > 0 ? 1 : 0, sum * 2, dot(side, float3(0.25, 0.5, 1))), 1);"
        );
        let pixels = draw(
            Trust::User,
            &material(&body, r#"Mesh(.box).size(2).rotation([25, 35, 10]).material(.shader("made"))"#, camera),
        );
        let shown: Vec<[u8; 4]> = pixels.chunks_exact(4).map(|c| c.try_into().unwrap()).collect();
        assert_eq!(shown.iter().filter(|p| p[0] > 0).count(), 0, "{turns} turns");
        for level in [64i32, 128, 255] {
            let count = shown.iter().filter(|p| (i32::from(p[2]) - level).abs() <= 1).count();
            assert!(count > 200, "{turns} turns, side {level}: {count}");
        }
    }
}

#[test]
fn normals_have_length_one_between_the_vertices() {
    let bent = r#"["positions": [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], "normals": [-1, 0, 1, 1, 0, 1, 1, 0, 1, -1, 0, 1], "indices": [0, 1, 2, 0, 2, 3]]"#;
    for name in ["normal", "localNormal"] {
        let pixels = draw(
            Trust::User,
            &material(
                &format!("return half4(half3(surface.{name}.z, length(surface.{name}) * 0.5, 0), 1);"),
                &format!("Mesh(geometry: {bent}).material(.shader(\"made\"))"),
                ORTHO,
            ),
        );
        for x in 26..74 {
            let side = (x as f64 + 0.5) / 25. - 2.;
            let level = 255. / (1. + side * side).sqrt();
            let shown = pixel(&pixels, x, 40);
            near(f64::from(shown[0]), level, 2., &format!("{name} {x}"));
            near(f64::from(shown[1]), 127.5, 1., &format!("{name} {x}"));
        }
    }
}

#[test]
fn a_face_that_goes_behind_the_camera_keeps_its_pattern() {
    let floor = r#"Mesh(geometry: ["positions": [-9, -1, 9, 9, -1, 9, 9, -1, -9, -9, -1, -9], "indices": [0, 1, 2, 0, 2, 3]]).material(.shader("made"))"#;
    let pixels = draw(
        Trust::User,
        &material(
            "return half4(half3(fract(surface.local.x), fract(surface.local.z), surface.world.y * -0.5), 1);",
            floor,
            ".perspective(fov: 90, position: [0, 0, 2], target: [0, 0, 0])",
        ),
    );
    let mut seen = 0;
    for y in 60..100 {
        for x in 0..100 {
            let down = (y as f64 + 0.5) / 50. - 1.;
            let across = (x as f64 + 0.5) / 50. - 1.;
            let away = 1. / down;
            let place = [across * away, 2. - away];
            let part = [place[0] - place[0].floor(), place[1] - place[1].floor()];
            if part[0].min(part[1]) <= 0.03 || part[0].max(part[1]) >= 0.97 || place[0].abs() >= 8.9 {
                continue;
            }
            seen += 1;
            let p = pixel(&pixels, x, y);
            near(f64::from(p[0]), part[0] * 255., 1.5, &format!("{x} {y}"));
            near(f64::from(p[1]), part[1] * 255., 1.5, &format!("{x} {y}"));
            near(f64::from(p[2]), 127.5, 1., &format!("{x} {y}"));
        }
    }
    assert!(seen > 1000, "{seen}");
}

#[test]
fn a_shader_sees_whether_the_scene_casts_shadows() {
    for (shadows, expected) in [("true", 191.0), ("false", 64.0)] {
        let source = material(
            "return half4(half3(0.25 + 0.5 * u.light.w), 1);",
            &format!("Mesh(geometry: {SQUARE}).material(.shader(\"made\"))"),
            ORTHO,
        )
        .replace(r##"background: "#000000""##, &format!(r##"background: "#000000", shadows: {shadows}"##));
        let pixels = draw(Trust::User, &source);
        near(f64::from(pixel(&pixels, 50, 50)[0]), expected, 1., shadows);
    }
}

#[test]
fn nodes_with_one_shader_keep_their_arguments_and_colors() {
    let nodes: Vec<String> = (0..10)
        .map(|i| {
            let y = i as f64 * 0.4 - 2.;
            let color = if i % 2 == 0 { "#FF0000" } else { "#00FF00" };
            let arg = i as f64 / 10.;
            format!(
                r#"Mesh(geometry: ["positions": [-2, 0, 0, 2, 0, 0, 2, 0.2, 0, -2, 0.2, 0], "indices": [0, 1, 2, 0, 2, 3]]).position([0, {y}, 0]).color("{color}").material(.shader("made", args: [{arg}]))"#
            )
        })
        .collect();
    let pixels = draw(
        Trust::User,
        &material("return half4(half3(surface.color.xy, u.args[0].x), 1);", &nodes.join("\n"), ORTHO),
    );
    for i in 0..10 {
        for x in [0, 37, 99] {
            let shown = pixel(&pixels, x, 97 - i * 10);
            assert_eq!([shown[0], shown[1]], if i % 2 == 0 { [255, 0] } else { [0, 255] }, "{i}");
            near(f64::from(shown[2]), i as f64 * 25.5, 0.6, &format!("{i}"));
        }
    }
}

#[test]
fn a_flat_face_is_shaded_once_when_its_shader_reads_no_place() {
    let box_node = r##"Mesh(.box).size(2).rotation([20, 30, 0]).color("#80C0FF").material(.shader("made", args: [0.5]))"##;
    let flat = "half3(abs(surface.normal) * 0.5 + abs(surface.localNormal) * 0.25 + surface.color.xyz * u.args[0].x * 0.5)";
    let base = material(&format!("return half4({flat}, 1);"), box_node, ORTHO);
    let misty = base.replace("Scene3D(", "Scene3D(mist: 1, fog: [1, 3], ");
    for source in [base, misty] {
        let once = draw(Trust::User, &source);
        let every = draw(Trust::User, &source.replace(", 1);", " + half3(surface.screen.x * 0), 1);"));
        let unique: HashSet<[u8; 4]> = (0..100).map(|x| pixel(&once, x, 50)).collect();
        assert!(unique.len() > 2);
        assert!(once.iter().zip(&every).all(|(&a, &b)| a.abs_diff(b) <= 1));
    }
    let place_inputs = [
        ShaderInput::SurfaceWorld,
        ShaderInput::SurfaceLocal,
        ShaderInput::SurfaceScreen,
        ShaderInput::SurfaceView,
        ShaderInput::SurfaceLocalView,
    ];
    for (value, reads) in [
        ("surface.normal.z", false),
        ("surface.color.x", false),
        ("surface.world.x", true),
        ("surface.local.x", true),
        ("surface.screen.x", true),
        ("surface.view.x", true),
        ("surface.localView.x", true),
    ] {
        let shader = format!("LOOM_MATERIAL(made) {{ return half4(half3({value}), 1); }}");
        let program = loom_compiler::shader::compile(&shader, "made").unwrap();
        let machine = Machine::<1>::new(&program).unwrap();
        assert_eq!(place_inputs.iter().any(|&input| machine.uses(input)), reads, "{value}");
    }
    let ball = material("return half4(half3(surface.normal.z), 1);", r#"Mesh(.sphere).size(3).material(.shader("made"))"#, ORTHO);
    let round = draw(Trust::User, &ball);
    let shades: HashSet<u8> = (20..80).map(|x| pixel(&round, x, 50)[0]).collect();
    assert!(shades.len() > 20, "{}", shades.len());
}

#[test]
fn a_buffer_count_includes_the_shaders_and_ends_with_the_scene() {
    let square = format!("Mesh(geometry: {SQUARE})");
    let (_, mut shaded) = draw_with(
        Trust::User,
        &material("return half4(half3(surface.local), 1);", &format!("{square}.material(.shader(\"made\"))"), ORTHO),
    );
    let (_, plain) = draw_with(Trust::User, &material("return half4(1);", &square, ORTHO));
    assert!(shaded.bytes() > 0);
    assert!(shaded.bytes() > plain.bytes());
    shaded.release();
    assert_eq!(shaded.bytes(), 0);
}

#[test]
fn a_costly_material_is_shaded_in_blocks() {
    let body = |turns: usize| {
        format!(
            "float sum = 0; for (int i = 0; i < {turns}; i++) {{ for (int k = 0; k < {turns}; k++) {{ sum = sum * 0.5 + 0.25; }} }} return half4(half3((surface.local.xy * 0.5 + 0.5) * sum * 2, 0), 1);"
        )
    };
    let level = |at: usize| ((at as f64 + 0.5) / 25. - 2.) * 127.5 + 127.5;
    let square = format!("Mesh(geometry: {SQUARE}).material(.shader(\"made\"))");
    let fine = draw(Trust::User, &material(&body(8), &square, ORTHO));
    let coarse = draw(Trust::User, &material(&body(150), &square, ORTHO));
    for y in 28..72 {
        let row = y / 4 * 4;
        for x in 28..72 {
            let column = x / 4 * 4;
            near(f64::from(pixel(&fine, x, y)[0]), level(x), 1., &format!("fine {x} {y}"));
            near(f64::from(pixel(&coarse, x, y)[0]), level(column + 2), 1., &format!("coarse x {x} {y}"));
            near(f64::from(pixel(&coarse, x, y)[1]), 255. - level(row + 2), 1., &format!("coarse y {x} {y}"));
        }
    }
    let row: Vec<String> = (0..16)
        .map(|i| {
            let x = (i % 4) as f64 - 1.5;
            let y = (i / 4) as f64 - 1.5;
            format!(r##"Mesh(geometry: {SQUARE}).scale(0.25).position([{x}, {y}, 0]).color("#FF0000").material(.shader("made"))"##)
        })
        .collect();
    let many = draw(Trust::User, &material(&body(44), &row.join("\n"), ORTHO));
    for i in 0..16 {
        let shown = pixel(&many, 12 + i % 4 * 25, 87 - i / 4 * 25);
        near(f64::from(shown[0]), 127.5, 35., &format!("many x {i}"));
        near(f64::from(shown[1]), 127.5, 35., &format!("many y {i}"));
    }
    let spheres: Vec<String> = (0..25)
        .map(|i| {
            let size = 4. / 5.;
            let x = ((i % 5) as f64 + 0.5) * size - 2.;
            let y = ((i / 5) as f64 + 0.5) * size - 2.;
            format!(r#"Mesh(.sphere).size({size}).position([{x}, {y}, 0]).material(.shader("made"))"#)
        })
        .collect();
    let green = body(24).replace("half3((surface.local.xy * 0.5 + 0.5) * sum * 2, 0)", "half3(0, sum * 2, surface.local.x * 0)");
    assert!(green.contains("half3(0, sum"));
    let balls = draw(Trust::User, &material(&green, &spheres.join("\n"), ORTHO));
    let whites = (0..25)
        .filter(|&i| pixel(&balls, i % 5 * 20 + 10, i / 5 * 20 + 10)[0] > 0)
        .count();
    assert_eq!(whites, 0);
    let squares: Vec<String> = (0..64)
        .map(|i| {
            let x = (i % 8) as f64 * 0.5 - 1.75;
            let y = (i / 8) as f64 * 0.5 - 1.75;
            format!(r#"Mesh(geometry: {SQUARE}).scale(0.24).position([{x}, {y}, 0]).material(.shader("made"))"#)
        })
        .collect();
    let slow = body(190).replace("half3((surface.local.xy * 0.5 + 0.5) * sum * 2, 0)", "half3(0, sum * 2, surface.local.x * 0)");
    let held = draw(Trust::User, &material(&slow, &squares.join("\n"), ORTHO));
    for i in 0..64 {
        let shown = pixel(&held, i % 8 * 25 / 2 + 6, i / 8 * 25 / 2 + 6);
        assert_eq!([shown[0], shown[1], shown[2]], [0, 255, 0], "{i}");
    }
}

#[test]
fn custom_material_returns_its_own_color_in_mist() {
    for shader in [
        SOURCE.to_owned(),
        SOURCE.replace("tint * facing", "tint * abs(surface.local.x) * facing"),
    ] {
        let wet = shader.replace("Scene3D(", "Scene3D(mist: 1, fog: [1, 3], ");
        let clear = draw(Trust::App, &shader);
        let mist = draw(Trust::App, &wet);
        assert!(pixel(&clear, 35, 60)[0] > 50);
        assert_eq!(clear, mist);
    }
}

#[test]
fn sprites_draw_behind_and_in_front_of_meshes_on_the_cpu() {
    let source = r##"
    shader paint """
    LOOM_INSTANCE(paint) { return half4(half3(instance.args.rgb), 1.0h); }
    """
    shader paintPlace """
    LOOM_PLACE(paintPlace) {
        float4 at = u.args[0];
        return float4x4(float4(u.size.x * at.x, u.size.y * at.y, u.size.y * at.z, 0.0), u.args[1], float4(0.0), float4(1.0, 0.0, 0.0, 0.0));
    }
    """
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "clear", shadows: false) {
        Sprites3D("paint", [0.5, 0.5, 0.8, 0], [1, 0, 0, 1], instances: 1, place: "paintPlace", depth: .back)
        Mesh(.box).size([1, 1, 1]).material(.unlit).color("#00FF00")
        Sprites3D("paint", [0.5, 0.5, 0.1, 0], [0, 0, 1, 1], instances: 1, place: "paintPlace", depth: .front)
    }.frame(width: 100, height: 100)
    "##;
    for trust in [Trust::User, Trust::App] {
        let pixels = draw(trust, source);
        assert_eq!(pixel(&pixels, 15, 50), [255, 0, 0, 255], "{trust:?}");
        assert_eq!(pixel(&pixels, 42, 50), [0, 255, 0, 255], "{trust:?}");
        assert_eq!(pixel(&pixels, 50, 50), [0, 0, 255, 255], "{trust:?}");
        assert_eq!(pixel(&pixels, 2, 2), [0, 0, 0, 0], "{trust:?}");
    }
}

#[test]
fn camera_shift_moves_the_picture_without_changing_its_perspective() {
    let scene = |shift: &str| {
        format!(
            r##"Scene3D(camera: .perspective(fov: 40, position: [0, 0, 6], target: [0, 0, 0]{shift}), background: "#000000") {{
                Light(.ambient, intensity: 1)
                Mesh(geometry: ["positions": [-0.4, -0.4, 0, 0.4, -0.4, 0, 0.4, 0.4, 0, -0.4, 0.4, 0], "indices": [0, 1, 2, 0, 2, 3]]).material(.unlit("#FFFFFF"))
            }}.frame(width: 100, height: 100)"##
        )
    };
    let rows = |pixels: &[u8], x: usize| -> Vec<usize> {
        (0..100).filter(|&y| pixel(pixels, x, y)[0] > 128).collect()
    };
    let columns = |pixels: &[u8], y: usize| -> Vec<usize> {
        (0..100).filter(|&x| pixel(pixels, x, y)[0] > 128).collect()
    };
    let centred = draw(Trust::User, &scene(""));
    let raised = draw(Trust::User, &scene(", shift: [0.2, 0.5]"));
    let lit = rows(&centred, 50);
    let up = rows(&raised, 60);
    assert!(!lit.is_empty());
    assert_eq!(up.len(), lit.len());
    assert_eq!(lit[0] - up[0], 25);
    let wide = columns(&centred, 50);
    let moved = columns(&raised, 25);
    assert_eq!(moved.len(), wide.len());
    assert_eq!(moved[0] - wide[0], 10);
}

#[test]
fn custom_geometry_is_validated_and_cached() {
    let bytes = compile_with(
        r#"
        state g = nil
        Scene3D(shadows: false) {
            Mesh(geometry: g)
        }.frame(width: 64, height: 64)
        "#,
        Trust::App,
    );
    let mut session = open_session(&bytes, Trust::App);
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let invalid = [
        Input::Record(&[("positions", Input::List(&[Input::Int(0), Input::Int(0)]))]),
        Input::Record(&[
            ("positions", Input::List(&[Input::Int(0), Input::Int(1), Input::Int(2), Input::Int(3), Input::Int(4), Input::Int(5), Input::Int(6), Input::Int(7), Input::Int(8)])),
            ("indices", Input::List(&[Input::Int(0), Input::Int(1), Input::Int(9)])),
        ]),
        Input::Record(&[
            ("positions", Input::List(&[Input::Int(0), Input::Int(1), Input::Int(2), Input::Int(3), Input::Int(4), Input::Int(5), Input::Int(6), Input::Int(7), Input::Int(8)])),
            ("normals", Input::List(&[Input::Int(0)])),
        ]),
        Input::Record(&[
            ("positions", Input::List(&[Input::Double(f64::INFINITY), Input::Int(0), Input::Int(1), Input::Int(2), Input::Int(3), Input::Int(4), Input::Int(5), Input::Int(6), Input::Int(7)])),
        ]),
    ];
    for value in invalid {
        session.step(&[Event::Set(SlotId(0), value)]).unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert!(frame.picture.instances.is_empty());
    }
    let triangle = Input::Record(&[
        ("positions", Input::List(&[0, 0, 0, 1, 0, 0, 0, 1, 0].map(Input::Int))),
        ("colors", Input::List(&[1, 0, 0, 1, 0, 1, 0, 1, 0, 0, 1, 1].map(Input::Int))),
    ]);
    session.step(&[Event::Set(SlotId(0), triangle)]).unwrap();
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.picture.instances.len(), 1);
    let mesh = &frame.picture.instances[0].mesh;
    assert_eq!(mesh.indices().len(), 3);
    assert_eq!(mesh.vertices()[0].color, 0xff00_00ff);
    assert!((mesh.vertices()[0].normal[2] - 1.).abs() <= 0.01);
    let first_ptr = mesh.vertices().as_ptr();
    let frame_again = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame_again.picture.instances[0].mesh.vertices().as_ptr(), first_ptr);
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = u32::from(chunk[0]);
        let b = chunk.get(1).copied().map_or(0, u32::from);
        let c = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (a << 16) | (b << 8) | c;
        out.push(TABLE[((triple >> 18) & 63) as usize] as char);
        out.push(TABLE[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 63) as usize] as char } else { '=' });
    }
    out
}

#[test]
fn constant_geometry_is_packed_once_and_decodes_to_the_same_mesh() {
    let packed_doc = compile_with(
        r#"Scene3D(shadows: false) {
            Mesh(geometry: ["positions": [0, 0, 0, 1, 0, 0, 0, 1, 0], "normals": [0, 0, 1, 0, 0, 1, 0, 0, 1], "colors": [1, 0, 0, 1, 0, 1, 0, 1, 0, 0, 1, 1], "indices": [0, 1, 2]])
        }.frame(width: 64, height: 64)"#,
        Trust::User,
    );
    let decoded_doc = decode(&packed_doc, DecodeProfile::Bundled).unwrap();
    let strings: Vec<&str> = (0u32..)
        .map_while(|i| decoded_doc.constants.string(loom_runtime::model::StringId(i)))
        .collect();
    let packed_str = strings
        .iter()
        .copied()
        .find(|s| s.starts_with("loom.mesh1:"))
        .unwrap()
        .to_owned();
    assert!(!strings.contains(&"positions"));
    let dynamic_doc = compile_with(
        r#"
        state g = nil
        Scene3D(shadows: false) { Mesh(geometry: g) }.frame(width: 64, height: 64)
        "#,
        Trust::App,
    );
    let mut session = open_session(&dynamic_doc, Trust::App);
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let record = Input::Record(&[
        ("positions", Input::List(&[0, 0, 0, 1, 0, 0, 0, 1, 0].map(Input::Int))),
        ("normals", Input::List(&[0, 0, 1, 0, 0, 1, 0, 0, 1].map(Input::Int))),
        ("colors", Input::List(&[1, 0, 0, 1, 0, 1, 0, 1, 0, 0, 1, 1].map(Input::Int))),
        ("indices", Input::List(&[0, 1, 2].map(Input::Int))),
    ]);
    session.step(&[Event::Set(SlotId(0), record)]).unwrap();
    let expected_vertices: Vec<_> = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap()
        .picture
        .instances[0]
        .mesh
        .vertices()
        .iter()
        .map(|v| (v.position, v.normal, v.color, v.uv))
        .collect();
    session.step(&[Event::Set(SlotId(0), Input::Text(&packed_str))]).unwrap();
    let packed_vertices: Vec<_> = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap()
        .picture
        .instances[0]
        .mesh
        .vertices()
        .iter()
        .map(|v| (v.position, v.normal, v.color, v.uv))
        .collect();
    assert_eq!(packed_vertices, expected_vertices);
    let truncated = &packed_str[..packed_str.len() - 8];
    let prefixed = format!("other:{packed_str}");
    for bad in ["loom.mesh1:AAAA", truncated, &prefixed] {
        session.step(&[Event::Set(SlotId(0), Input::Text(bad))]).unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert!(frame.picture.instances.is_empty(), "{bad}");
    }
    let mut rng = 0x5eed_cafe_1234_5678u64;
    for length in (16..=160).step_by(4) {
        let bytes: Vec<u8> = (0..length)
            .map(|_| {
                rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (rng >> 56) as u8
            })
            .collect();
        let text = format!("loom.mesh1:{}", encode_base64(&bytes));
        session.step(&[Event::Set(SlotId(0), Input::Text(&text))]).unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        for instance in &frame.picture.instances {
            for v in instance.mesh.vertices() {
                assert!(v.position.into_iter().all(f32::is_finite));
                assert!(v.normal.into_iter().all(f32::is_finite));
            }
        }
    }
}

#[test]
fn named_red_color_and_short_hex() {
    let bytes = compile_with(
        r##"
        state a = "red"
        state b = "blue"
        state c = "#f0a"
        state d = "xyz"
        Scene3D { Mesh(.box) }
        "##,
        Trust::App,
    );
    let session = open_session(&bytes, Trust::App);
    let values = session.values();
    let state = session.state();
    assert_eq!(DocumentScene::packed_color(values, state[0], 0), 0xff4d_48e5);
    assert_eq!(DocumentScene::packed_color(values, state[1], 0), 0xffff_9100);
    assert_eq!(DocumentScene::packed_color(values, state[2], 0), 0xffaa_00ff);
    assert_eq!(DocumentScene::packed_color(values, state[3], 123), 123);
    assert_eq!(DocumentScene::packed_color(values, Value::Null, 123), 123);
}

#[test]
fn colours_multiply_per_channel() {
    let mut renderer = Renderer::default();
    let make_scene = |vertex_color: u32, instance_color: u32| {
        let vertices = [[-1., -1., 0.5], [1., -1., 0.5], [1., 1., 0.5], [-1., 1., 0.5]].map(|position| Vertex {
            position,
            normal: [0., 0., 1.],
            color: vertex_color,
            uv: [0.; 2],
        });
        Scene {
            instances: vec![Instance {
                mesh: Mesh::new(vertices.to_vec(), vec![0, 1, 2, 0, 2, 3]).unwrap(),
                transform: IDENTITY,
                color: instance_color,
                surface: Surface::default(),
            }],
            ..Scene::default()
        }
    };
    let a = renderer.draw(&make_scene(0xffff_ffff, 0xff40_2010), 2, 2).unwrap();
    assert_eq!(u32::from_le_bytes(a.pixels[..4].try_into().unwrap()), 0xff40_2010);
    let b = renderer.draw(&make_scene(0xff80_40ff, 0xffff_8080), 2, 2).unwrap();
    assert_eq!(u32::from_le_bytes(b.pixels[..4].try_into().unwrap()), 0xff80_2080);
}
