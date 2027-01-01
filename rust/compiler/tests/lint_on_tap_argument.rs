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

#[test]
fn an_argument_that_on_tap_ignores_is_reported() {
    for source in [
        "Rect().onTap(3) { }",
        "Rect().onTap(3)",
        "Text(\"a\").onTap(3) { }",
        "Rect().onTap(true) { }",
    ] {
        assert_eq!(
            lints(source),
            [("ignored-argument", ".onTap takes an action block, so this argument is ignored; write .onTap { … }".to_string())],
            "{source}"
        );
    }
}

#[test]
fn a_valid_on_tap_argument_is_kept_quiet() {
    for source in [
        "Rect().onTap { }",
        "Rect().onTap() { }",
        "Rect().onTap(exclusive: true) { }",
        "Text(\"a\").onTap { }",
    ] {
        assert!(lints(source).is_empty(), "{source}: {:?}", lints(source));
    }
}
