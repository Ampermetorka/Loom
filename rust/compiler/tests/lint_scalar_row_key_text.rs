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
fn a_field_inside_a_key_text_on_plain_rows_is_reported() {
    for (source, item) in [
        (r#"List { for row in [1, 2] key "r\(row.id)" { Text(str(row)) } }"#, "row"),
        (r#"List { for row in ["a", "b"] key "r\(row.id)" { Text(row) } }"#, "row"),
        (r#"List { for row in ["a", "b"] key "\(row.name)-\(row.id)" { Text(row) } }"#, "row"),
        (r#"state rows = [1, 2]
List { for row in rows key "r\(row.id)" { Text(str(row)) } }"#, "row"),
        (r#"List { for i in range(3) key "r\(i.id)" { Text(str(i)) } }"#, "i"),
    ] {
        assert_eq!(lints(source), [("scalar-key", message(item))], "{source}");
    }
}

#[test]
fn a_key_text_that_uses_plain_rows_directly_is_kept_quiet() {
    for source in [
        r#"List { for row in [1, 2] key "r\(row)" { Text(str(row)) } }"#,
        r#"List { for row in ["a", "b"] key row { Text(row) } }"#,
        r#"state rows = [1, 2]
List { for row in rows key "r\(row.id ?? row)" { Text(str(row)) } }"#,
        r#"state rows = [[id: 1], [id: 2]]
List { for row in rows key "r\(row.id)" { Text(str(row.id)) } }"#,
        r#"List { for row in [1] key "r\(row.id)" { Text(str(row)) } }"#,
        r#"state items = []
List { for item in items key "r\(item.id)" { Text(str(item)) } }"#,
        r#"List { for row in [1, 2] key "\(row)-\(row.id)" { Text(str(row)) } }"#,
        r#"List { for row, i in ["a", "b"] key "\(i)-\(row.id)" { Text(row) } }"#,
        r#"List { for row in ["a", "bb"] key "r\(row.count)" { Text(row) } }"#,
        r#"List { for row in ["a", "b"] key "\(str(row))\(row.id)" { Text(row) } }"#,
    ] {
        assert!(lints(source).is_empty(), "{source}: {:?}", lints(source));
    }
}
