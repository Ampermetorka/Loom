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

const MESSAGE: &str = "a for loop reads a text as a number, so \"3\" gives 3 rows and a text that is not a number gives none; for the characters of a text, loop over range(count(text)) and use substring(text, i, i + 1)";

#[test]
fn a_loop_over_text_is_reported() {
    for source in [
        r#"for c in "abc" { Text(c) }"#,
        "state s: string = \"abc\"\nList { for c in s { Text(c) } }",
        "state s: string? = nil\nList { for c in s { Text(c) } }",
        "func label() -> string { \"a\" }\nList { for c in label() { Text(c) } }",
        "state rows = [\"a\", \"b\"]\nList { for c in join(rows, \"\") { Text(c) } }",
    ] {
        assert_eq!(lints(source), [("string-loop", MESSAGE.to_owned())], "{source}");
    }
}

#[test]
fn loops_over_lists_or_ranges_are_kept_quiet() {
    for source in [
        r#"List { for c in ["a", "b"] { Text(c) } }"#,
        "List { for i in range(3) { Text(str(i)) } }",
        "state rows = [\"a\", \"b\"]\nList { for c in rows { Text(c) } }",
        "state rows = []\nList { for c in rows { Text(c.name) } }",
        r#"List { for i in 5 { Text(str(i)) } }"#,
        r#"List { for c in split("a b", " ") { Text(c) } }"#,
    ] {
        assert!(lints(source).is_empty(), "{source}: {:?}", lints(source));
    }
}

#[test]
fn a_local_or_a_parameter_with_the_name_of_a_text_function_is_called_instead() {
    for source in [
        "state s = \"ab\"\nVStack { let join = x => [1, 2]\n for c in join(s) { Text(\"a\") } }",
        "state s = \"ab\"\nVStack { let join = x => [1, 2]\n let rows = join(s)\n for c in rows { Text(\"a\") } }",
        "component Card(join) { VStack { for c in join(\"ab\") { Text(\"a\") } } }\nCard(join: x => [1, 2])",
    ] {
        assert!(lints(source).iter().all(|(lint, _)| *lint != "string-loop"), "{source}");
    }
}
