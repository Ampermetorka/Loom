#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn error(source: &str) -> Option<(u32, u32, String)> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    check(source, &options, &mut || {}).err().map(|e| (e.line, e.column, e.message))
}

#[test]
fn a_value_after_a_colon_names_the_parentheses() {
    let colon = |name: &str| format!("a modifier takes its value in ( ), not after ':'; write .{name}(…)");
    assert_eq!(error("Text(\"a\").padding: 8"), Some((1, 18, colon("padding"))));
    assert_eq!(error("VStack {\n  Text(\"a\")\n  .font: .headline\n}"), Some((3, 8, colon("font"))));
    assert_eq!(error("Text(\"a\")\n.width: 100%"), Some((2, 7, colon("width"))));
    let dash = "a modifier name has no '-' and takes its value in ( ), as in .cornerRadius(8)";
    assert_eq!(error("Text(\"a\")\n.border-radius: 8"), Some((2, 8, dash.to_owned())));
}

#[test]
fn pages_that_compile_today_still_compile() {
    for source in [
        "Text(\"a\").padding(8)",
        "state on = false\nText(on ? \"a\" : \"b\").opacity(on ? 1 : 0.5)",
        "VStack {\n  Text(\"a\").bold\n  if true { Text(\"b\") }\n}",
    ] {
        assert_eq!(error(source), None, "{source}");
    }
}
