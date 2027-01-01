#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn refusal(source: &str) -> (String, u32) {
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
        Ok(_) => (String::new(), 0),
        Err(refused) => (refused.message, refused.line),
    }
}

#[test]
fn a_modifier_with_no_view_before_it_is_named() {
    for source in [
        "VStack {\n    .padding(8)\n    Text(\"a\")\n}",
        "state on = true\nVStack {\n    .padding(8)\n    if on { Text(\"a\") }\n}",
        "state on = true\nVStack {\n    if on { Text(\"a\") }\n    .padding(8)\n}",
        "VStack {\n    Text(\"a\")\n    if true {\n        .padding(8)\n    }\n}",
    ] {
        let (message, _) = refusal(source);
        assert!(message.starts_with(".padding has no view before it"), "{source}: {message}");
    }
}

#[test]
fn a_surplus_brace_is_still_the_cause() {
    let source = "VStack {\n    HStack {\n        Text(\"a\")\n    }\n    }\n    .padding(8)\n}";
    let (message, _) = refusal(source);
    assert!(!message.contains("no view before it"), "{message}");
}
