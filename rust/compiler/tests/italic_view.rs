#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(source: &str) -> Vec<(&'static str, String)> {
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
    let compiled = check(source, &options, &mut || {}).unwrap();
    compiled
        .warnings
        .into_iter()
        .filter_map(|w| w.lint().map(|lint| (lint, w.message)))
        .collect()
}

const ITALIC: &str = ".italic() does nothing on a view, because only a span can be italic; write Text { Span(text).italic() }";

#[test]
fn italic_on_a_view_is_reported() {
    for source in [
        r#"Text("x").italic()"#,
        r#"VStack { Text("x") }.italic()"#,
        r#"Button("x").italic()"#,
        "component Row() { Text(\"x\") }\nRow().italic()",
    ] {
        assert_eq!(lints(source), [("bad-constant", ITALIC.to_owned())], "{source}");
    }
}

#[test]
fn italic_on_a_span_is_not_reported() {
    for source in [
        r#"Text { Span("x").italic() }"#,
        r#"Text { Span("x").bold().italic(); Span("y") }.font(size: 13)"#,
        r#"Text(spans: [["text": "x", "italic": true]])"#,
    ] {
        assert!(lints(source).is_empty(), "{source}: {:?}", lints(source));
    }
}
