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
fn a_misspelled_weight_modifier_names_weight() {
    for name in ["weigt", "wight", "eight", "Weight"] {
        let message = says(&format!("VStack {{ Text(\"a\").{name}(.bold) }}"));
        assert!(
            message.contains("did you mean") && message.contains(".weight"),
            "{name}: {message}"
        );
    }
}
