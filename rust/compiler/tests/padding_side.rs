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
fn a_side_written_as_a_value_names_the_label_form() {
    for (source, message) in [
        ("Text(\"a\").padding(.horizontal, 8)", ".padding takes a side as a label: write .padding(horizontal: 8)"),
        ("Text(\"a\").padding(.top, 8)", ".padding takes a side as a label: write .padding(top: 8)"),
        ("Text(\"a\").margin(.vertical, 8)", ".margin takes a side as a label: write .margin(vertical: 8)"),
        ("Text(\"a\").padding(horizontal: 8, top: 2)", ""),
    ] {
        assert_eq!(error(source), message, "{source}");
    }
}
