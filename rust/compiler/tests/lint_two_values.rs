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

const SETUP: &str = "enum Tab { all, unread }\nstate tab: Tab = .all\nstate s = \"a\"\nstate n = 0\nstate row = [\"kind\": \"a\"]";

#[test]
fn a_value_compared_with_two_constants_is_reported() {
    for (condition, name, first, second) in [
        (r#"s == "a" && s == "b""#, "s", "\"a\"", "\"b\""),
        ("n == 1 && n == 2", "n", "1", "2"),
        ("tab == .all && tab == .unread", "tab", ".all", ".unread"),
        (r#"row.kind == "a" && row.kind == "b""#, "row.kind", "\"a\"", "\"b\""),
    ] {
        let source = format!("{SETUP}\nif {condition} {{ Text(\"y\") }}");
        let message = format!("{name} cannot be both {first} and {second}, so this is always false; write || for either of them");
        assert_eq!(lints(&source), [("bad-constant", message)], "{condition}");
    }
    for (condition, name, first, second) in [
        (r#"s != "a" || s != "b""#, "s", "\"a\"", "\"b\""),
        ("n != 1 || n != 2", "n", "1", "2"),
        ("tab != .all || tab != .unread", "tab", ".all", ".unread"),
    ] {
        let source = format!("{SETUP}\nif {condition} {{ Text(\"y\") }}");
        let message = format!("{name} always differs from {first} or from {second}, so this is always true; write && to exclude both");
        assert_eq!(lints(&source), [("bad-constant", message)], "{condition}");
    }
    for condition in [
        r#"s == "a" || s == "b""#,
        r#"s != "a" && s != "b""#,
        r#"s == "a" && s == "a""#,
        r#"s == "a" && row.kind == "b""#,
        r#"s != "a" && s == "b""#,
        "n > 1 && n < 2",
        "n == 1 && n == s",
    ] {
        let source = format!("{SETUP}\nif {condition} {{ Text(\"y\") }}");
        assert!(lints(&source).is_empty(), "{condition}: {:?}", lints(&source));
    }
}
