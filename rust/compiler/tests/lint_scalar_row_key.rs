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
    format!("{item} is a plain value, so a field of it is empty for every row; key by {item} itself or by the row's index")
}

#[test]
fn a_field_key_on_plain_rows_is_reported() {
    for (source, item) in [
        ("List { for row in [1, 2] key row.id { Text(str(row)) } }", "row"),
        (r#"List { for row in ["a", "b"] key row.id { Text(row) } }"#, "row"),
        (r#"List { for row in ["a", "b"] key row.name { Text(row) } }"#, "row"),
        ("state rows = [1, 2]\nList { for row in rows key row.id { Text(str(row)) } }", "row"),
        ("state rows = [\"a\", \"b\"]\nList { for row in rows key row.id { Text(row) } }", "row"),
        ("List { for i in range(3) key i.id { Text(str(i)) } }", "i"),
    ] {
        assert_eq!(lints(source), [("scalar-key", message(item))], "{source}");
    }
}

#[test]
fn a_key_that_uses_plain_rows_directly_is_kept_quiet() {
    for source in [
        "List { for row in [1, 2] key row { Text(str(row)) } }",
        r#"List { for row in ["a", "b"] key row { Text(row) } }"#,
        "state rows = [1, 2]\nList { for row, i in rows key i { Text(str(row)) } }",
        "state rows = [1, 2]\nList { for row in rows key row.id ?? row { Text(str(row)) } }",
        "state rows = [[id: 1], [id: 2]]\nList { for row in rows key row.id { Text(str(row.id)) } }",
        "List { for row in [1] key row.id { Text(str(row)) } }",
        "state items = []\nList { for item in items key item.id { Text(str(item)) } }",
        r#"List { for row in ["a", "bb"] key row.count { Text(row) } }"#,
        r#"List { for row in ["a", ""] key row.isEmpty { Text(row) } }"#,
        r#"List { for row in ["a", "b"] key row.upper { Text(row) } }"#,
        "state rows = [1, 2]\nstate other = [[id: 3], [id: 4]]\nVStack { Button(\"x\").onTap { rows = other }\nList { for row in rows key row.id { Text(str(row)) } } }",
        "state show = true\nList { for x in show ? [1] : [] key x.id { Text(str(x)) } }",
        "state show = true\nList { for x in range(show ? 1 : 0) key x.id { Text(str(x)) } }",
        "state rows = [1, 2]\nstate i = 0\nList { for x in slice(rows, i, i + 1) key x.id { Text(str(x)) } }",
        "state rows = [1, 2]\nstate selected = 1\nList { for x in filter(rows, r => r == selected) key x.id { Text(str(x)) } }",
    ] {
        assert!(lints(source).is_empty(), "{source}: {:?}", lints(source));
    }
}
