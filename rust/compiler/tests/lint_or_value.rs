#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(source: &str, trust: Trust) -> Vec<(&'static str, String)> {
    let libraries = Libraries::standard();
    let options = Options {
        trust,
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

const SETUP: &str = "state s = \"a\"\nstate n = 0\nstate flag = false";

#[test]
fn a_value_alone_after_or_is_reported() {
    let alone = " after || stands alone: when the comparison is false the result is this value, which counts as true";
    let repair = "; write x == a || x == b";
    for (condition, value, advice) in [
        (r#"s == "a" || "b""#, "b", repair),
        (r#"s != "a" || "b""#, "b", ""),
        ("n > 1 || 2", "2", ""),
        ("n >= 1 || 2", "2", ""),
        ("n < 1 || 2", "2", ""),
        ("n <= 1 || 2", "2", ""),
    ] {
        let source = format!("{SETUP}\nif {condition} {{ Text(\"y\") }}");
        let message = format!("\"{value}\"{alone}{advice}");
        assert_eq!(lints(&source, Trust::App), [("bad-constant", message)], "{condition}");
    }
    for line in [
        r#"if s == "a" || s == "b" { Text("y") }"#,
        r#"if s == "a" || flag { Text("y") }"#,
        r#"Text(s || "none")"#,
        r#"if n > 1 || 0 { Text("y") }"#,
    ] {
        let source = format!("{SETUP}\n{line}");
        assert!(lints(&source, Trust::App).is_empty(), "{line}");
    }
}
