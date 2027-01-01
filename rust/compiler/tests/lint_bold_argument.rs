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
fn an_argument_that_bold_ignores_is_reported() {
    let extra = ".bold takes one condition, so this argument is ignored; write .bold(condition)";
    let label = ".bold takes one condition, so the label zzz: is ignored; write .bold(condition)";
    for (source, expected) in [
        (r#"Text("a").bold(3, 4)"#, vec![extra]),
        (r#"Text("a").bold(true, false)"#, vec![extra]),
        (r#"Text("a").bold(zzz: 3)"#, vec![label]),
        (r#"Text("a").bold(zzz: 1, yyy: 2)"#, vec![label, extra]),
        (r#"Text { Span("a").bold(3, 4) }"#, vec![extra]),
        (r#"Text { Span("a").bold(zzz: true) }"#, vec![label]),
    ] {
        let expected: Vec<_> = expected.into_iter().map(|m| ("ignored-argument", m.to_owned())).collect();
        assert_eq!(lints(source), expected, "{source}");
    }
}

#[test]
fn a_bold_with_no_or_one_condition_is_kept_quiet() {
    for source in [
        r#"Text("a").bold()"#,
        r#"Text("a").bold"#,
        r#"Text("a").bold(true)"#,
        "state tab = 0\nText(\"a\").bold(tab == 1)",
        r#"Text("a").bold(max(1, 2) > 1)"#,
        r#"Text { Span("a").bold() Span("b").bold(false) }"#,
        "component C(on) { Text(\"a\").bold(on) }\nC(on: true)",
        "List { for i in range(3) { Text(\"a\").bold(i == 1) } }",
    ] {
        assert!(lints(source).is_empty(), "{source}: {:?}", lints(source));
    }
}
