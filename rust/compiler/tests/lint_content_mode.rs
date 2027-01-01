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
fn an_unknown_content_mode_is_reported() {
    for (mode, meant) in [("\"cover\"", "fill"), ("\"contain\"", "fit"), (".strech", "stretch"), ("\"Fill\"", "fill")] {
        let message = says(&format!("Image(\"a.png\").frame(width: 10, height: 10).contentMode({mode})"));
        assert!(
            message.contains("doesn't know the mode") && message.contains(&format!("did you mean {meant}?")),
            "{mode}: {message}"
        );
    }
}

#[test]
fn a_known_content_mode_is_quiet() {
    for mode in ["fit", "aspect", "fill", "aspectFill", "stretch", "resize", "center", "original", "", "nine 3 5 3 10", "slice 3 5 3 15", "viewport 0 0 5 5"] {
        let message = says(&format!("Image(\"a.png\").frame(width: 10, height: 10).contentMode(\"{mode}\")"));
        assert!(!message.contains("content") && !message.contains("the mode"), "{mode}: {message}");
    }
}
