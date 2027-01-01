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
fn an_opacity_above_one_is_reported() {
    for modifier in [
        ".opacity(50)",
        ".pressOpacity(50)",
        ".color(.red, opacity: 50)",
        ".background(color(\"#000\", 50))",
        ".background(\"#ff0000@50\")",
        ".color(\"#ff0000@=50\")",
        ".shadow(opacity: 50)",
        ".border(.red, opacity: 50)",
    ] {
        let message = says(&format!("Text(\"a\"){modifier}"));
        assert!(message.contains("from 0 to 1") && message.contains("write 0.5"), "{modifier}: {message}");
    }
}

#[test]
fn a_number_that_is_not_a_percentage_gets_no_advice() {
    for number in ["1.01", "1.5", "2", "5", "9", "50.5", "101", "255"] {
        for modifier in [
            format!(".opacity({number})"),
            format!(".color(.red, opacity: {number})"),
            format!(".color(\"#ff0000@{number}\")"),
            format!(".shadow(opacity: {number})"),
        ] {
            let message = says(&format!("Text(\"a\"){modifier}"));
            assert!(message.contains("counts as 1") && !message.contains("write"), "{modifier}: {message}");
        }
    }
    for (number, advice) in [("10", "write 0.1"), ("100", "write 1")] {
        let message = says(&format!("Text(\"a\").opacity({number})"));
        assert!(message.ends_with(advice), "{number}: {message}");
    }
}

#[test]
fn an_opacity_up_to_one_is_quiet() {
    for modifier in [
        ".opacity(0.5)",
        ".opacity(1.0)",
        ".opacity(-1)",
        ".opacity(1)",
        ".color(.red, opacity: 1)",
        ".background(color(\"#000\", 0.5))",
        ".background(\"#ff0000@0.5\")",
        ".background(\"accent@0.25|label\")",
        ".accessibilityLabel(\"me@50\")",
    ] {
        let message = says(&format!("Text(\"a\"){modifier}"));
        assert!(!message.contains("from 0 to 1"), "{modifier}: {message}");
    }
}
