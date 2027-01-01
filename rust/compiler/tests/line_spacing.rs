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
fn line_spacing_names_line_height() {
    for value in ["4", "1.5"] {
        let message = refusal(&format!("Text(\"a\").lineSpacing({value})"));
        assert!(message.contains("write .lineHeight(1.4)"), "{message}");
        assert!(!message.contains("did you mean .spacing"), "{message}");
    }
    for form in ["1.4", "points: 20"] {
        assert_eq!(refusal(&format!("Text(\"a\").lineHeight({form})")), "", "{form}");
    }
}
