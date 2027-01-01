#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn refusal(source: &str) -> String {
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
    check(source, &options, &mut || {}).err().map(|refused| refused.message).unwrap_or_default()
}

fn page(body: &str) -> String {
    format!("state a = true\nstate b = false\nVStack {{\n{body}\n}}")
}

#[test]
fn a_word_operator_names_its_sign() {
    for (body, expected) in [
        ("if a and b { Text(\"x\") }", "write && instead of and"),
        ("if a or b { Text(\"x\") }", "write || instead of or"),
        ("if (a or b) && a { Text(\"x\") }", "write || instead of or"),
        ("if not a { Text(\"x\") }", "write ! instead of not"),
        ("Text(\"x\").opacity(a and b ? 1 : 0)", "write && instead of and"),
        ("Text(\"x\").onTap { a = a or b }", "write || instead of or"),
    ] {
        assert_eq!(refusal(&page(body)), expected, "{body}");
    }
}

#[test]
fn values_with_these_names_are_still_accepted() {
    let source = "state or = true\nstate not = false\nstate and = true\nVStack {\n    if or && !not && and { Text(\"x\") }\n}";
    assert_eq!(refusal(source), "");
}
