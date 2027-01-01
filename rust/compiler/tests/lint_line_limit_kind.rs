#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn says(source: &str) -> String {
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
        Ok(compiled) => compiled.warnings.into_iter().map(|w| w.message).collect(),
        Err(refused) => refused.message,
    }
}

#[test]
fn a_line_limit_that_is_not_a_number_is_reported() {
    for modifier in [r##".lineLimit(.two)"##, r##".lineLimit("two")"##] {
        let message = says(&format!("VStack {{ Text(\"a\"){modifier} }}"));
        assert!(message.contains(r#".lineLimit needs a number"#), "{modifier}: {message}");
    }
    for modifier in [r##".lineLimit(0)"##, r##".lineLimit(2)"##, r##".lineLimit("2")"##] {
        let message = says(&format!("VStack {{ Text(\"a\"){modifier} }}"));
        assert_eq!(message, "", "{modifier}");
    }
}
