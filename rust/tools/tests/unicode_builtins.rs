#![forbid(unsafe_code)]

use loom_compiler::{Options, Value, compile, libraries::Libraries};
use loom_runtime::{
    model::Trust,
    session::{Event, Input, Session},
};
use loom_tools::runner::values::export;

fn compile_page(source: &str) -> Result<loom_compiler::Compiled, loom_compiler::CompileError> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options)
}

fn bytecode(source: &str) -> Vec<u8> {
    compile_page(source).unwrap().document.encoded().unwrap()
}

fn run(expression: &str, texts: &[&str]) -> Value {
    let source =
        format!("state inputs = []\nstate out = []\non run {{ out = map(inputs, v => {expression}) }}\nText(\"\")");
    let bytes = bytecode(&source);
    let inputs: Vec<_> = texts.iter().copied().map(Input::Text).collect();
    let state = [(loom_runtime::model::SlotId(0), Input::List(&inputs))];
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &state, &[]).unwrap();
    assert_eq!(page.trust(), Trust::Untrusted);
    page.step(&[Event::Handler("run", &[])]).unwrap();
    export(page.values(), page.state()[1]).unwrap()
}

fn strings(texts: &[&str]) -> Value {
    Value::list(texts.iter().map(|s| Value::string(s)).collect())
}

#[test]
fn codepoints_round_trip_and_reject_invalid_scalars() {
    let inputs = ["👍🏽", "", "a\0b", "🏳️‍🌈", "1️⃣"];
    let scalars = inputs
        .iter()
        .map(|s| Value::list(s.chars().map(|c| Value::Int(c as i64)).collect()));
    assert_eq!(run("codepoints(v)", &inputs), Value::list(scalars.collect()));
    assert_eq!(run("fromCodepoints(codepoints(v))", &inputs), strings(&inputs));
    for arg in ["[128077, 55296]", "[-1]", r#"["a"]"#, "[true]", "v"] {
        assert_eq!(
            run(&format!("fromCodepoints({arg})"), &[""]),
            Value::list(vec![Value::Null])
        );
    }
}

#[test]
fn skin_tones_preserve_joiners_and_presentation_selectors() {
    let cases = [
        ("👍🏽", "👍", "\u{1f44d}\u{1f3fd}", "\u{1f44d}\u{1f3fd}\u{1f3fd}"),
        (
            "👨‍👩‍👧",
            "👨‍👩‍👧",
            "👨‍👩‍👧",
            "\u{1f468}\u{1f3fd}\u{200d}\u{1f469}\u{1f3fd}\u{200d}\u{1f467}",
        ),
        (
            "🏳️‍🌈",
            "\u{1f3f3}\u{200d}\u{1f308}",
            "🏳️‍🌈",
            "\u{1f3f3}\u{fe0f}\u{1f3fd}\u{200d}\u{1f308}",
        ),
        ("❤", "❤", "❤️", "\u{2764}\u{1f3fd}"),
        ("☺︎", "☺︎", "☺︎", "\u{263a}\u{fe0e}\u{1f3fd}"),
        ("1️⃣", "\u{31}\u{20e3}", "1️⃣", "\u{31}\u{fe0f}\u{20e3}\u{1f3fd}"),
        ("👩🏽‍💻", "👩‍💻", "👩🏽‍💻", "\u{1f469}\u{1f3fd}\u{1f3fd}\u{200d}\u{1f4bb}"),
        ("🏻", "", "🏻", "\u{1f3fb}\u{1f3fd}"),
        ("", "", "", "🏽"),
        ("a", "a", "a", "a🏽"),
    ];
    let inputs = cases.map(|row| row.0);
    for (expression, expected) in [
        ("emojiStripSkinTone(v)", cases.map(|row| row.1)),
        ("emojiNormalize(v)", cases.map(|row| row.2)),
        ("emojiWithSkinTone(v, fromCodepoints([127997]))", cases.map(|row| row.3)),
    ] {
        assert_eq!(run(expression, &inputs), strings(&expected), "{expression}");
    }
}

#[test]
fn a_skin_tone_cannot_expand_past_the_string_limit() {
    let bytes = bytecode(
        r#"state out = 0
on run { out = emojiWithSkinTone(padStart("", 64, fromCodepoints([8205])), padStart("", 1000000, "a")) ?? "nil" }
Text("")"#,
    );
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    page.step(&[Event::Handler("run", &[])]).unwrap();
    assert_eq!(page.values().text(page.state()[0]).unwrap(), "nil");
    assert_eq!(
        run(r#"emojiWithSkinTone(v, "xy")"#, &["a\u{200D}b\u{200D}c"]),
        strings(&["axy\u{200D}bxy\u{200D}c"])
    );
}
