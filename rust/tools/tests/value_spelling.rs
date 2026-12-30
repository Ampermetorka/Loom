#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, Trust, compile, libraries::Libraries};
use loom_render::{Frame, list::Layer, page_font::PageFont};
use loom_runtime::{
    binary::DecodeProfile,
    controls::hover::CursorName,
    model::Value,
    session::{EvaluatedProperty, Session},
    values::Values,
};

fn compiled(source: &str) -> loom_compiler::Compiled {
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile(source, &options).unwrap_or_else(|e| panic!("{source}: {}", e.message))
}

fn warnings(source: &str) -> Vec<String> {
    let warnings = compiled(source).warnings;
    assert!(warnings.iter().all(|w| !w.strict), "{source}");
    warnings.into_iter().map(|w| w.message).collect()
}

fn engine<T>(source: &str, key: PropKey, read: impl Fn(EvaluatedProperty, Values<'_>) -> T) -> T {
    let bytes = compiled(source).document.encoded().unwrap();
    let document = loom_runtime::document::decode(&bytes, DecodeProfile::Bundled).unwrap();
    let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
    let mut properties = session.properties().iter();
    let property = properties.find(|p| p.key == key as u16).unwrap();
    read(*property, session.values())
}

#[test]
fn a_misspelled_name_is_reported_with_the_nearest_one() {
    for (usage, message) in [
        (
            r#"Rect().cursor("pointingHnad")"#,
            r#".cursor doesn't know the cursor "pointingHnad" and shows the arrow (did you mean pointingHand?)"#,
        ),
        (
            r#"Rect().blend("multipy")"#,
            r#".blend doesn't know the blend mode "multipy" and draws without blending (did you mean multiply?)"#,
        ),
        (
            r#"Text("a").truncation(.midle)"#,
            r#".truncation doesn't know the truncation "midle" and cuts the end of the line (did you mean middle?)"#,
        ),
        (
            r#"Text("a").lineBreak("wrap")"#,
            r#".lineBreak doesn't know the truncation "wrap" and cuts the end of the line; it knows tail, middle, head, balance, clip"#,
        ),
        (
            r#"Text("a").fontDesign(.round)"#,
            r#".fontDesign doesn't know the font design "round" and keeps the inherited one (did you mean rounded?)"#,
        ),
        (
            r#"Text("a").font(size: 14, design: "Serif")"#,
            r#".font doesn't know the font design "Serif" and keeps the inherited one (did you mean serif?)"#,
        ),
    ] {
        assert_eq!(warnings(usage), [message], "{usage}");
    }
    let usage = "state on = true\nRect().cursor(on ? \"openhnad\" : \"\")";
    assert_eq!(warnings(usage).len(), 1);
}

#[test]
fn a_cursor_is_reported_only_if_the_engine_has_none() {
    let known = CursorName::ALL.map(CursorName::as_str);
    let aliases = [
        "pointer",
        "hand",
        "text",
        "ibeam",
        "ew",
        "resizeHorizontal",
        "resizeVertical",
    ];
    for name in known.iter().chain(&aliases) {
        assert!(CursorName::parse(name).is_some(), "{name}");
        assert_eq!(
            warnings(&format!(r#"Rect().cursor("{name}")"#)),
            [""; 0],
            "{name}"
        );
    }
    for name in ["Pointer", "grab", "zoomIn", "resize"] {
        assert!(CursorName::parse(name).is_none(), "{name}");
        assert_eq!(
            warnings(&format!(r#"Rect().cursor("{name}")"#)).len(),
            1,
            "{name}"
        );
    }
}

#[test]
fn a_blend_mode_is_reported_only_if_nothing_draws_it() {
    let draws = |name: &str| {
        let source = format!(r#"Rect().blend("{name}")"#);
        engine(&source, PropKey::Blend, |property, values| {
            let Value::String(id) = property.value else {
                panic!("{name}")
            };
            Layer::blend(values.string(id).unwrap(), Frame::default()).is_some()
        })
    };
    let modes = [
        "multiply",
        "screen",
        "overlay",
        "darken",
        "lighten",
        "colorDodge",
        "colorBurn",
        "softLight",
        "hardLight",
        "difference",
        "exclusion",
        "hue",
        "saturation",
        "color",
        "luminosity",
        "linearBurn",
        "linearDodge",
        "subtract",
        "divide",
    ];
    let filters = modes.map(|mode| format!("{mode}BlendMode"));
    let others = ["plusL", "plusD", "sourceOut", "destinationOut", "copy"];
    let names = modes.iter().chain(&others).copied();
    for name in names.chain(filters.iter().map(String::as_str)) {
        assert!(draws(name), "{name}");
        assert_eq!(
            warnings(&format!(r#"Rect().blend("{name}")"#)),
            [""; 0],
            "{name}"
        );
    }
    for name in ["sourceAtop", "sourceIn", "sourceOver", "normal"] {
        assert_eq!(
            warnings(&format!(r#"Rect().blend("{name}")"#)),
            [""; 0],
            "{name}"
        );
    }
    for name in [
        "Multiply",
        "plusX",
        "add",
        "multiplyblendmode",
        "plusLBlendMode",
        "plusDBlendMode",
        "sourceOutBlendMode",
        "destinationOutBlendMode",
        "copyBlendMode",
        "normalBlendMode",
        "noneBlendMode",
    ] {
        assert!(!draws(name), "{name}");
        assert_eq!(
            warnings(&format!(r#"Rect().blend("{name}")"#)).len(),
            1,
            "{name}"
        );
    }
}

#[test]
fn a_font_design_is_reported_only_if_the_engine_drops_it() {
    for (name, known) in [
        ("default", true),
        ("rounded", true),
        ("serif", true),
        ("monospaced", true),
        ("mono", true),
        ("app", true),
        ("Rounded", false),
        ("condensed", false),
    ] {
        for usage in [
            format!(r#"Text("a").fontDesign("{name}")"#),
            format!("Text(\"a\").font(size: 14, design: .{name})"),
        ] {
            let read = engine(&usage, PropKey::FontDesign, |property, values| {
                PageFont::local(&[property], values)
                    .unwrap()
                    .design
                    .is_some()
            });
            assert_eq!(read, known, "{usage}");
            assert_eq!(warnings(&usage).is_empty(), known, "{usage}");
        }
    }
}

#[test]
fn values_without_a_constant_name_stay_silent() {
    for name in ["tail", "middle", "head", "start", "end", "balance", "clip"] {
        for modifier in ["truncation", "lineBreak"] {
            let usage = format!("Text(\"a\").{modifier}(.{name})");
            assert_eq!(warnings(&usage), [""; 0], "{usage}");
        }
    }
    for modifier in ["cursor", "blend", "truncation", "lineBreak", "fontDesign"] {
        for value in [
            r#""""#,
            "nil",
            "0",
            "name",
            r#"name == "multipy" ? "" : name"#,
            r#""\(name)""#,
        ] {
            let usage = format!("state name = \"multipy\"\nText(\"a\").{modifier}({value})");
            assert_eq!(warnings(&usage), [""; 0], "{usage}");
        }
    }
    for usage in [
        r#"Rect().cursor("default")"#,
        r#"Rect().cursor("none")"#,
        r#"Rect().blend("none")"#,
        r#"Text("a").fontDesign("none")"#,
    ] {
        assert_eq!(warnings(usage), [""; 0], "{usage}");
    }
    let usage = "component Mark(shape) { Rect().cursor(shape) }\nMark(shape: \"pointr\")";
    assert_eq!(warnings(usage), [""; 0]);
}
