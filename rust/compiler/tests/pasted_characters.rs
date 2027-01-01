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

#[test]
fn a_typographic_quote_asks_for_a_straight_one() {
    for mark in ['\u{201c}', '\u{201d}', '\u{201e}', '\u{2018}', '\u{2019}', '\u{ab}', '\u{bb}'] {
        let source = format!("Text({mark}x{mark})");
        let expected = format!("unexpected character '{mark}': write text between straight quotes, as \"text\"");
        assert_eq!(refusal(&source), expected);
    }
}

#[test]
fn an_invisible_character_is_named_by_its_code() {
    for (mark, code) in [('\u{200b}', "U+200B"), ('\u{feff}', "U+FEFF"), ('\u{2060}', "U+2060"), ('\u{ad}', "U+00AD")] {
        let source = format!("VStack {{\n Text(\"x\"){mark}\n}}");
        let expected = format!("an invisible character ({code}) is here, often from pasted text: delete it");
        assert_eq!(refusal(&source), expected);
    }
}

#[test]
fn the_same_characters_in_text_are_accepted() {
    assert_eq!(refusal("Text(\"\u{201c}x\u{201d}\u{200b}\")"), "");
}
