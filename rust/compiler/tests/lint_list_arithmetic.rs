#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(source: &str, trust: Trust) -> Vec<(&'static str, String)> {
    let libraries = Libraries::standard();
    let options = Options {
        trust,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let compiled = check(source, &options, &mut || {}).unwrap();
    compiled
        .warnings
        .into_iter()
        .filter_map(|w| w.lint().map(|lint| (lint, w.message)))
        .collect()
}

const SETUP: &str = "state xs: [int] = [1, 2]\nstate n = 0\nstate loose = [1]\nstate anything: any = [1]\nstate later = [1]";

#[test]
fn arithmetic_on_a_list_is_reported() {
    for (change, advice) in [
        ("xs += 1", "; write xs.append(value)"),
        ("xs -= 1", "; write xs.remove(at: index)"),
        ("xs *= 2", ""),
    ] {
        let source = format!("{SETUP}\nButton(\"go\") {{ {change} }}");
        let message = format!("xs is a list and this loses it{advice}");
        assert_eq!(lints(&source, Trust::App), [("bad-constant", message)], "{change}");
    }
    for change in [
        "xs += [3]",
        "xs += xs",
        "n += 1",
        "xs.append(1)",
        "xs.remove(at: 0)",
        "loose += 1",
        "anything += 1",
        "later = 5; later += 1",
    ] {
        let source = format!("{SETUP}\nButton(\"go\") {{ {change} }}");
        assert!(lints(&source, Trust::App).is_empty(), "{change}");
    }
}

#[test]
fn an_object_added_to_a_list_is_reported() {
    let source = format!("{SETUP}\ntype P {{ id: int }}\nstate rows: [P] = []\nButton(\"go\") {{ rows += [id: 2] }}");
    let message = "rows is a list and this loses it; write rows.append(value)".to_owned();
    assert_eq!(lints(&source, Trust::App), [("bad-constant", message)]);
}
