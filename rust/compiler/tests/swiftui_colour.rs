#![forbid(unsafe_code)]

use loom_compiler::{ModuleSource, Options, Trust, check, libraries::Libraries};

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
fn a_swiftui_colour_name_says_to_write_the_token() {
    for (source, message) in [
        ("Text(\"a\").color(Color.red)", "write .red for a colour; Color.red is not a value here"),
        ("Text(\"a\").color(.red)", ""),
        ("state Color = [red: .blue]\nText(\"a\").color(Color.red)", ""),
    ] {
        assert_eq!(error(source), message, "{source}");
    }
}

#[test]
fn a_library_constant_named_color_is_a_value() {
    let libraries = Libraries::standard();
    let kit = "let Color = [red: \"#f00\"]\nfunc tone() = Color.red\ncomponent Card() { Text(\"a\").color(Color.red) }\ncomponent Tone() { Text(\"a\").color(tone()) }";
    let resolver = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "kit.loom".into(), text: kit.into() });
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolver),
        source_id: None,
        lints: true,
        pixels: false,
    };
    for page in ["Text(\"a\").color(Color.red)", "Card()", "Tone()"] {
        let source = format!("import \"./kit.loom\"\n{page}");
        let found = check(&source, &options, &mut || {}).map(|_| ()).map_err(|error| error.message);
        assert_eq!(found, Ok(()), "{page}");
    }
}

#[test]
fn only_a_colour_that_exists_is_advised() {
    for source in ["Text(\"a\").color(Color.foo)", "Text(\"a\").color(Color.allCases)"] {
        assert_eq!(error(source), "unknown name Color", "{source}");
    }
}
