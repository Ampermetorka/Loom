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
fn a_value_from_another_language_names_the_page_word() {
    for (foreign, word) in
        [("undefined", "nil"), ("None", "nil"), ("NULL", "nil"), ("Nil", "nil"), ("True", "true"), ("False", "false")]
    {
        for body in [
            format!("VStack {{ if name == {foreign} {{ Text(\"x\") }} }}"),
            format!("Text(\"x\").onTap {{ name = {foreign} }}"),
        ] {
            let source = format!("state name = \"a\"\n{body}");
            assert_eq!(refusal(&source), format!("unknown name {foreign}: write {word}"), "{body}");
        }
    }
}

#[test]
fn a_page_value_with_such_a_name_is_accepted() {
    assert_eq!(refusal("state None = 1\nstate True = 2\nText(str(None + True))"), "");
}
