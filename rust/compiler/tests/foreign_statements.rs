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
    format!("state n = 1\nstate on = true\nstate rows = [1]\nVStack {{\n{body}\n}}")
}

#[test]
fn a_statement_from_another_language_names_the_page_form() {
    let shown = "write if condition { ... }";
    let either = "write if condition { ... } else { ... }";
    let tags = "there are no tags";
    let switch = "there is no switch: write if and else if";
    for (body, expected) in [
        ("Text(\"a\").onTap { n++ }", "there is no ++: write += 1"),
        ("Text(\"a\").onTap {\n ++n\n }", "there is no ++: write += 1"),
        ("Text(\"a\").onTap { n-- }", "there is no --: write -= 1"),
        ("const y = 1\nText(\"a\")", "write let instead of const"),
        ("Text(\"a\").onTap {\n const y = 1\n n = y\n }", "write let instead of const"),
        ("ForEach(rows) { item in Text(\"a\") }", "there is no ForEach"),
        ("for (item in rows) { Text(\"a\") }", "without parentheses"),
        ("<Text>hi</Text>", tags),
        ("<div>hi</div>", tags),
        ("<br/>", tags),
        ("Text(\"a\")<br>", tags),
        ("switch n {\n case 1: Text(\"a\")\n default: Text(\"b\")\n }", switch),
        ("Text(\"a\").onTap {\n switch n {\n case 1: n = 2\n }\n }", switch),
        ("on && Text(\"a\")", shown),
        ("n > 0 && Text(\"a\")", shown),
        ("on || Text(\"a\")", shown),
        ("on ? Text(\"a\") : Text(\"b\")", either),
        ("n > 0 ? Text(\"a\") : nil", either),
        ("# note\nText(\"a\")", "a comment starts with //"),
        ("Text(\"a\") # note", "a comment starts with //"),
    ] {
        let message = refusal(&page(body));
        assert!(message.contains(expected), "{body}: {message}");
    }
}

#[test]
fn a_missing_comma_before_a_condition_keeps_its_message() {
    assert_eq!(refusal(&page("Row(width: 10 face: busy ? Face.busy : Face.reply)")), "expected ',' or ')'");
}

#[test]
fn pages_with_these_signs_and_names_are_accepted() {
    for body in [
        "Text(\"x\").onTap {\n n += -1\n on = on && n < 2\n }",
        "Text(str(n - -1))",
        "Text(str(on && n < 2 ? 1 : 0))",
        "let switch = 1\nText(str(switch))",
        "let ForEach = 1\nText(str(ForEach + (n < 2 ? 1 : 0)))",
        "// ++ <div> const switch #\nText(\"# <div> n++\")",
    ] {
        assert_eq!(refusal(&page(body)), "", "{body}");
    }
}

#[test]
fn a_type_or_a_comparison_is_not_a_tag() {
    for (source, message) in [
        ("state n: Array<String> = []\nText(\"a\")", "write [string] instead of Array<String>"),
        ("state n: list<int> = []\nText(\"a\")", "write [int] instead of list<int>"),
        ("func f(x: Array<String>) { }\nText(\"a\")", "write [string] instead of Array<String>"),
        ("func f() -> Array<String> { }\nText(\"a\")", "write [string] instead of Array<String>"),
    ] {
        assert_eq!(refusal(source), message, "{source}");
    }
    let message = refusal("state b = 1\nText(\"a\") < b");
    assert!(message.starts_with("expected "), "{message}");
}
