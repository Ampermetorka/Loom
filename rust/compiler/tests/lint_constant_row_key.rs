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

fn message(item: &str) -> String {
    format!("the key of this loop is the same for every row, so rows are told apart by their order only: when a row is inserted or removed before another, the scroll position inside a row stays at its place, not with its value; key by a value that differs from row to row, as in key {item}.id")
}

const ROWS: &str = "state rows = [[id: \"a\"], [id: \"b\"]]\nstate show = true\nstate selected = \"a\"\nstate i = 0\n";

fn page(items: &str, key: &str) -> String {
    format!("{ROWS}VStack {{ for r in {items} key {key} {{ ScrollView(axis: \"horizontal\") {{ Text(\"x\") }} }}\n Button(\"d\") {{ rows.remove(at: 0) }} }}")
}

#[test]
fn a_literal_key_over_scrolling_rows_is_reported_once() {
    for key in ["\"x\"", "1", "true"] {
        let source = page("rows", key);
        let found: Vec<_> = lints(&source).into_iter().filter(|l| l.0 == "constant-key").collect();
        assert_eq!(found, [("constant-key", message("r"))], "{source}");
    }
}

#[test]
fn other_keys_and_lists_are_kept_quiet() {
    for source in [
        page("rows", "r.id"),
        page("rows", "selected"),
        page("show ? rows : []", "\"x\""),
        page("show ? [rows[0]] : []", "\"x\""),
        page("range(show ? 1 : 0)", "\"x\""),
        page("slice(rows, i, i + 1)", "\"x\""),
        page("filter(rows, r => r.id == selected)", "\"x\""),
        page("[[id: 1], [id: 2]]", "\"x\""),
        format!("{ROWS}VStack {{ for r in rows key \"x\" {{ Text(\"a\") }} }}"),
    ] {
        assert!(lints(&source).iter().all(|l| l.0 != "constant-key"), "{source}: {:?}", lints(&source));
    }
}
