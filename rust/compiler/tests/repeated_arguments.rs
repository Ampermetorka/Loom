#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};

fn warnings(source: &str) -> Vec<String> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let compiled = compile(source, &options).unwrap();
    compiled.warnings.into_iter().map(|warning| warning.message).filter(|message| message.contains("twice")).collect()
}

fn twice(call: &str, label: &str) -> Vec<String> {
    vec![format!("{call} sets {label} twice, so only one of the two arguments takes effect")]
}

#[test]
fn an_argument_given_twice_is_reported() {
    for (source, expected) in [
        ("VStack(spacing: 1, spacing: 2) { Text(\"a\") }", twice("VStack", "spacing")),
        ("VStack(8, spacing: 4) { Text(\"a\") }", twice("VStack", "spacing")),
        ("Text(\"a\", text: \"b\")", twice("Text", "text")),
        ("Rect().frame(width: 1, width: 2)", twice(".frame", "width")),
        ("Rect().frame(20, width: 30)", twice(".frame", "width")),
        ("Rect().padding(h: 1, horizontal: 2)", twice(".padding", "horizontal")),
        ("Rect().border(\"#fff\", color: \"#000\")", twice(".border", "color")),
        ("Rect().frame(width: 1, height: 2).frame(width: 3)", vec![]),
        ("Rect().padding(4, h: 2)", vec![]),
        ("Rect().border(\"#fff\", 2)", vec![]),
        ("VStack(spacing: 4) { Text(\"a\") }", vec![]),
    ] {
        assert_eq!(warnings(source), expected, "{source}");
    }
}
