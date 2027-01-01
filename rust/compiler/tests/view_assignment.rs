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
fn an_assignment_in_a_view_block_says_where_it_belongs() {
    for change in ["count = 1", "count += 1", "count -= 1", "count *= 2"] {
        let message = refusal(&format!("state count = 0\nVStack {{\n    {change}\n    Text(\"a\")\n}}"));
        assert!(message.starts_with("a view block lists views: change count in an action"), "{change}: {message}");
    }
}

#[test]
fn a_local_value_is_still_accepted() {
    assert_eq!(refusal("VStack {\n    let total = 1\n    Text(\"{total}\")\n}"), "");
}
