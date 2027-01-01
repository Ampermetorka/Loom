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
fn an_unknown_layout_direction_is_reported() {
    for modifier in [r##".layoutDirection(.rtll)"##, r##".layoutDirection("righttoleft")"##, r##".layoutDirection(.leftToRigth)"##] {
        let message = says(&format!("VStack {{ Text(\"a\"){modifier} }}"));
        assert!(message.contains(r#"direction"#), "{modifier}: {message}");
    }
    for modifier in [r##".layoutDirection(.leftToRight)"##, r##".layoutDirection(.rightToLeft)"##, r##".layoutDirection("rtl")"##, r##".layoutDirection("ltr")"##, r##".layoutDirection(.automatic)"##] {
        let message = says(&format!("VStack {{ Text(\"a\"){modifier} }}"));
        assert_eq!(message, "", "{modifier}");
    }
}
