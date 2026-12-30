#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile, document::decode, layout::style::key, model::Value, session::Session,
    values::Values,
};
use loom_scene_3d::{AsciiStyle, Bounds, DocumentScene, NoPhysics, Rest, Trust};

fn field(values: Values<'_>, value: Value, name: &str) -> Value {
    let Value::Record(id) = value else {
        panic!("missing record for {name}")
    };
    let (keys, fields) = values.record(id).unwrap();
    fields[keys
        .iter()
        .position(|k| values.string(*k) == Ok(name))
        .unwrap()]
}

fn ascii(source: &str, check: impl FnOnce(Values<'_>, Value, &AsciiStyle)) {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let props = session.instances()[root]
        .properties
        .slice(session.properties())
        .unwrap();
    let scene = props.iter().find(|p| p.key == key::SCENE3D).unwrap().value;
    let record = field(session.values(), scene, "ascii");
    let mut document = DocumentScene::new(Trust::App);
    document.driver.raster_size = Some([400, 240]);
    let frame = document
        .frame_session(
            &session,
            1,
            root,
            0.,
            [200., 120.],
            &mut NoPhysics,
            &mut Rest,
        )
        .unwrap();
    check(session.values(), record, frame.ascii.unwrap().style);
}

#[test]
fn the_ascii_modifier_reaches_the_scene_record_and_the_renderer() {
    ascii(
        r##"
Scene3D {
    Mesh(.box).ascii(.water)
}.ascii(cell: [8, 12], ramp: " .:#", edges: false, palette: ["#ff0000", "#00ff00"], hueShift: 0.3, fog: [4, 20], stars: 0.05).frame(width: 200, height: 120)"##,
        |values, record, style| {
            assert_eq!(values.text(field(values, record, "ramp")).unwrap(), " .:#");
            assert_eq!(field(values, record, "edges"), Value::Bool(false));
            assert_eq!(style.glyphs[0], " .:#");
            assert_eq!(style.palette, [0xff0000ff, 0xff00ff00]);
            let config = &style.config;
            assert_eq!(config.cell, [8., 12.]);
            assert_eq!(config.fog, Some([4., 20.]));
            assert!(!config.edges);
            assert!((config.hue_shift - 0.3).abs() <= 1e-6);
            assert_eq!(config.stars, 0.05);
        },
    );
}

#[test]
fn terrain_color_and_shadow_bounds_have_different_margins() {
    let planes = [
        [1., 0., 0., 1.],
        [-1., 0., 0., 1.],
        [0., 1., 0., 1.],
        [0., -1., 0., 1.],
        [0., 0., 1., 0.],
        [0., 0., -1., 1.],
    ];
    for (x, margin, color, shadow) in [
        (0., 2., true, true),
        (1., 2., true, true),
        (1.1, 0., false, false),
        (2.5, 2., false, true),
        (3.1, 2., false, false),
    ] {
        let bounds = Bounds {
            lo: [x, 0., 0.],
            hi: [x + 0.5, 0.5, 0.5],
        };
        assert_eq!(
            (bounds.visible(&planes, 0.), bounds.visible(&planes, margin)),
            (color, shadow),
            "x={x}, margin={margin}"
        );
    }
}

#[test]
fn fractional_readability_options_reach_the_compiled_scene() {
    ascii(
        r##"
Scene3D {
    Mesh(.box).ascii(.hero)
}.ascii(quiet: 0.7, outline: ["#fff4dc", 0.8], focus: 0.9, groundDim: 0.5, aerial: 0.6, aerialRange: [20, 80]).frame(width: 200, height: 120)"##,
        |_, _, style| {
            let c = &style.config;
            for (value, expected) in [
                (c.quiet, 0.7),
                (c.outline, 0.8),
                (c.focus, 0.9),
                (c.ground_dim, 0.5),
                (c.aerial, 0.6),
            ] {
                assert!((value - expected).abs() <= 1e-6, "{value} vs {expected}");
            }
            assert_eq!(c.outline_color, Some(0xffdcf4ff));
            assert_eq!(c.aerial_range, Some([20., 80.]));
        },
    );
}
