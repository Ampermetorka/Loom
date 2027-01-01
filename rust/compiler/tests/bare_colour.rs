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
fn a_hex_colour_without_quotes_names_the_quoted_form() {
    for colour in ["fff", "ff0000", "00000080"] {
        let message = format!("unexpected character '#': write a colour in quotes, as \"#{colour}\"");
        assert_eq!(error(&format!("Text(\"a\").background(#{colour})")), Some((1, 22, message)));
        assert_eq!(error(&format!("Text(\"a\").background(\"#{colour}\")")), None);
    }
    for source in ["Text(\"a\")#", "Text(\"a\") #ff", "Text(\"a\") #section"] {
        assert_eq!(error(source).expect(source).2, "unexpected character '#'", "{source}");
    }
}
