#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn error(source: &str) -> String {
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
    match check(source, &options, &mut || {}) {
        Ok(_) => String::new(),
        Err(error) => error.message,
    }
}

#[test]
fn other_quotes_and_strict_comparisons_name_the_loom_form() {
    for (source, message) in [
        ("Text('a')", "unexpected character ''': write text in double quotes, as \"text\""),
        ("Text(`a`)", "unexpected character '`': write text in double quotes, as \"text\""),
        ("state n = 1\nif n === 1 { Text(\"a\") }", "write == to compare; === is not an operator here"),
        ("state n = 1\nif n !== 1 { Text(\"a\") }", "write != to compare; !== is not an operator here"),
    ] {
        assert_eq!(error(source), message, "{source}");
    }
    for source in ["state n = 1\nif n == 1 { Text(\"'`===\") }", "state n = 1\nif n != 1 { Text(\"a\") }"] {
        assert_eq!(error(source), "", "{source}");
    }
}
