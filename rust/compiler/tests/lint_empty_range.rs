#![forbid(unsafe_code)]
use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(source: &str) -> Vec<(&'static str, String)> {
    let libraries = Libraries::standard();
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    let compiled = check(source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().filter_map(|w| w.lint().map(|lint| (lint, w.message))).collect()
}

fn empty(written: &str) -> (&'static str, String) {
    ("bad-constant", format!("{written} is always empty, because a range counts up and stops before its end"))
}

#[test]
fn a_range_that_starts_above_its_end_is_reported() {
    assert_eq!(lints("VStack {\n    for i in range(5, 1) { Text(\"\\(i)\") }\n}"), [empty("range(5, 1)")]);
    assert_eq!(lints("state n = 0\nButton(\"Go\") { for i in range(0, -5) { n += i } }"), [empty("range(0, -5)")]);
    assert_eq!(lints("VStack {\n    for i in range(-3) { Text(\"\\(i)\") }\n}"), [empty("range(-3)")]);
}

#[test]
fn a_range_that_can_have_items_is_not_reported() {
    for range in ["range(0)", "range(3)", "range(2, 2)", "range(-3, 3)", "range(-5, -1)", "range(n, 1)", "range(5, n)", "range(-n)"] {
        let source = format!("state n = 3\nVStack {{\n    for i in {range} {{ Text(\"\\(i)\") }}\n}}");
        let found = lints(&source);
        assert!(found.iter().all(|(_, message)| !message.contains("always empty")), "{range}: {found:?}");
    }
}
