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
fn a_markup_comment_names_the_page_comment() {
    for source in ["<!-- title -->\nText(\"x\")", "VStack {\n <!-- title -->\n Text(\"x\")\n}"] {
        assert_eq!(refusal(source), "a comment starts with //, not <!--", "{source}");
    }
}

#[test]
fn the_same_signs_in_text_and_comments_are_accepted() {
    assert_eq!(refusal("// <!-- note -->\nText(\"<!-- x -->\")"), "");
}
