#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn diagnostic(source: &str) -> Option<loom_compiler::CompileError> {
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
    check(source, &options, &mut || {}).err()
}

fn refusal(source: &str) -> String {
    diagnostic(source).map(|refused| refused.message).unwrap_or_default()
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
fn the_fix_points_at_the_word_to_replace() {
    for (condition, word) in [("not a && b", "not"), ("a and b", "and"), ("a or b", "or")] {
        let body = format!("if {condition} {{ Text(\"Add\") }}");
        let error = diagnostic(&page(&body)).unwrap();
        assert_eq!((error.line, error.column), (4, body.find(word).unwrap() as u32 + 1), "{condition}");
    }
}

#[test]
fn values_with_these_names_are_still_accepted() {
    let source = "state or = true\nstate not = false\nstate and = true\nVStack {\n    if or && !not && and { Text(\"x\") }\n}";
    assert_eq!(refusal(source), "");
}
