#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(body: &str) -> Vec<String> {
    let libraries = Libraries::standard();
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    let source = format!("state items = [\"a\", \"b\"]\nstate name = \"Ann\"\n{body}\n");
    let compiled = check(&source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().filter(|w| w.lint() == Some("bad-constant")).map(|w| w.message).collect()
}

#[test]
fn a_position_compared_with_nil_is_reported() {
    for body in [
        "if indexOf(items, \"a\") == nil { Text(\"x\") }",
        "if items.indexOf(\"a\") != nil { Text(\"x\") }",
        "if findIndex(items, x => x == \"a\") == nil { Text(\"x\") }",
        "if nil != items.findIndex(x => x == \"a\") { Text(\"x\") }",
    ] {
        let found = lints(body);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert!(found[0].contains("gives -1"), "{body}: {found:?}");
    }
    for body in ["if indexOf(items, \"a\") == -1 { Text(\"x\") }", "if find(items, x => x == \"a\") == nil { Text(\"x\") }", "VStack { let indexOf = (a, b) => nil\n if indexOf(items, \"a\") == nil { Text(\"x\") } }", "VStack { let findIndex = (a, b) => nil\n if findIndex(items, \"a\") == nil { Text(\"x\") } }"] {
        assert!(lints(body).is_empty(), "{body}");
    }
}
