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
fn a_gradient_without_colors_label_is_reported() {
    for modifier in [r##".gradient([.red, .blue])"##, r##".gradient(["#ff0000", "#0000ff"])"##, r##".gradient("red")"##] {
        let message = says(&format!("VStack {{ Text(\"a\"){modifier} }}"));
        assert!(message.contains(r#"takes colors:"#), "{modifier}: {message}");
    }
    for modifier in [r##".gradient(colors: [.red, .blue])"##, r##".gradient(["colors": ["#ff0000", "#0000ff"], "angle": 0])"##] {
        let message = says(&format!("VStack {{ Text(\"a\"){modifier} }}"));
        assert_eq!(message, "", "{modifier}");
    }
}
