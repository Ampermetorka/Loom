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

const ONCE: &str = " handlers and only the last one runs; put their actions in one block";
const TAP: &str = "this view has two onTap handlers (the block of a Button is its onTap) and only the last one runs; put their actions in one block";

#[test]
fn a_handler_written_twice_on_one_view_is_reported() {
    for view in [
        r#"Text("x").onTap { n += 1 }.onTap { n += 2 }"#,
        r#"Button("x") { n += 1 }.onTap { n += 2 }"#,
    ] {
        let source = format!("state n = 0\n{view}");
        assert_eq!(lints(&source), [("bad-constant", TAP.to_owned())], "{view}");
    }
    for name in ["onDoubleTap", "onLongPress", "onAppear", "onDisappear", "onHover"] {
        let source = format!("state n = 0\nText(\"x\").{name} {{ n += 1 }}.{name} {{ n += 2 }}");
        let message = format!("this view has two {name}{ONCE}");
        assert_eq!(lints(&source), [("bad-constant", message)], "{name}");
    }
    for name in ["onChange", "onFocus"] {
        let source = format!("state s = \"\"\nstate n = 0\nTextField(text: $s).{name} {{ n += 1 }}.{name} {{ n += 2 }}");
        let message = format!("this view has two {name}{ONCE}");
        assert_eq!(lints(&source), [("bad-constant", message)], "{name}");
    }
    for view in [
        r#"Text("x").onTap { n += 1 }.onAppear { n += 2 }"#,
        r#"Text("x").onChange(of: n) { n += 1 }.onChange(of: n) { n += 2 }"#,
        r#"VStack { Text("x").onTap { n += 1 } }.onTap { n += 2 }"#,
        "component Row() { Text(\"x\").onTap { n += 1 } }\nRow().onTap { n += 2 }",
    ] {
        let source = format!("state n = 0\n{view}");
        assert!(lints(&source).is_empty(), "{view}: {:?}", lints(&source));
    }
}
