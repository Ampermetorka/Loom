#![forbid(unsafe_code)]
use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(source: &str) -> Vec<(&'static str, String)> {
    let libraries = Libraries::standard();
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    let compiled = check(source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().filter_map(|w| w.lint().map(|lint| (lint, w.message))).collect()
}

fn fixed(shown: &str) -> (&'static str, String) {
    ("bad-constant", format!("onChange watches {shown}, which never changes, so its block never runs; name a state or a value without quotes"))
}

fn page(watched: &str) -> String {
    format!("state n = 0\nstate changes = 0\nButton(\"Go\") {{ n += 1 }}\n    .onChange(of: {watched}) {{ changes += 1 }}")
}

#[test]
fn a_fixed_watched_value_is_reported() {
    assert_eq!(lints(&page("\"n\"")), [fixed("the fixed text \"n\"")]);
    assert_eq!(lints(&page("1")), [fixed("1")]);
    assert_eq!(lints(&page("true")), [fixed("true")]);
}

#[test]
fn a_watched_value_that_can_change_is_not_reported() {
    for watched in ["n", "n + 1", "n > 0", "[n, 1]", "\"n \\(n)\""] {
        let found = lints(&page(watched));
        assert!(found.is_empty(), "{watched}: {found:?}");
    }
    let component = "component Watch(value = 1) {\n    Text(\"w\").onChange(of: value) { emit(\"changed\") }\n}\nWatch()\nWatch(value: 2)";
    assert!(lints(component).is_empty());
}
