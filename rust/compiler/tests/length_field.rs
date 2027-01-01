#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn warnings(source: &str) -> Vec<String> {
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
    let compiled = check(source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().map(|w| w.message).collect()
}

const SETUP: &str = "state name = \"ab\"\nstate rows = [1, 2]\nstate box = [length: 3]\n";

#[test]
fn length_of_text_or_a_list_is_reported() {
    for value in ["name.length", "rows.length"] {
        let source = format!("{SETUP}Text(\"\\({value})\")");
        assert_eq!(warnings(&source), [".length is nil on text and lists, so nothing shows; write .count"], "{value}");
    }
    for value in ["name.count", "rows.count", "box.length"] {
        let source = format!("{SETUP}Text(\"\\({value})\")");
        assert_eq!(warnings(&source), [""; 0], "{value}");
    }
}

#[test]
fn a_state_that_an_action_writes_is_not_judged_by_its_start_value() {
    for (start, value) in [("\"\"", "[length: 2]"), ("[]", "[length: 2]"), ("\"\"", "\"x\"")] {
        let source = format!("state cur = {start}\nButton(\"a\") {{ cur = {value} }}\nText(\"\\(cur.length)\")");
        assert_eq!(warnings(&source), [""; 0], "{source}");
    }
}
