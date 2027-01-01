#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(source: &str) -> Vec<(&'static str, String)> {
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
    compiled
        .warnings
        .into_iter()
        .filter_map(|w| w.lint().map(|lint| (lint, w.message)))
        .collect()
}

const SETUP: &str = "enum Tab { all, unread }\nstate tab: Tab = .all\nstate n = 0\nstate flag = false";
const MESSAGE: &str = "an if above already has this condition, so this branch never runs; change the condition or remove the branch";

#[test]
fn a_condition_repeated_in_an_else_if_chain_is_reported() {
    for condition in ["n == 1", "n > 1", "flag", "!flag", "tab == .unread"] {
        for source in [
            format!("{SETUP}\nif {condition} {{ Text(\"a\") }} else if {condition} {{ Text(\"b\") }}"),
            format!("{SETUP}\nif {condition} {{ Text(\"a\") }} else if n == 7 {{ Text(\"c\") }} else if {condition} {{ Text(\"b\") }}"),
            format!("{SETUP}\nButton(\"x\") {{ if {condition} {{ n = 2 }} else if {condition} {{ n = 3 }} }}"),
        ] {
            assert_eq!(lints(&source), [("bad-constant", MESSAGE.to_owned())], "{source}");
        }
    }
    for line in [
        r#"if n == 1 { Text("a") } else if n == 2 { Text("b") }"#,
        r#"if n > 1 { Text("a") } else if n < 1 { Text("b") }"#,
        r#"if flag { Text("a") } else if !flag { Text("b") }"#,
        r#"if flag { Text("a") } else { Text("c"); if flag { Text("b") } }"#,
        r#"VStack { if flag { Text("a") }; if flag { Text("b") } }"#,
        r#"Button("x") { if flag { n = 2 } else { flag = true; if flag { n = 3 } } }"#,
    ] {
        let source = format!("{SETUP}\n{line}");
        assert!(lints(&source).is_empty(), "{line}: {:?}", lints(&source));
    }
}
