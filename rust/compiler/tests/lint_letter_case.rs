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
fn a_text_in_the_other_letter_case_is_reported() {
    for body in [
        "if lower(name) == \"Ann\" { Text(\"x\") }",
        "if name.lower() != \"Ann\" { Text(\"x\") }",
        "if \"ann\" == upper(name) { Text(\"x\") }",
        "if contains(lower(name), \"An\") { Text(\"x\") }",
        "if name.upper().startsWith(\"a\") { Text(\"x\") }",
        "Text(str(indexOf(lower(name), \"N\")))",
    ] {
        let found = lints(body);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert!(found[0].contains("never matches"), "{body}: {found:?}");
    }
    for body in [
        "if lower(name) == \"ann\" { Text(\"x\") }",
        "if upper(name) == \"ANN 1\" { Text(\"x\") }",
        "if contains(name, \"An\") { Text(\"x\") }",
        "if lower(name) == lower(\"Ann\") { Text(\"x\") }",
        "if lower(name) == \"Ä\" { Text(\"x\") }",
        "VStack { let lower = s => s\n if lower(name) == \"Ann\" { Text(\"x\") } }",
        "VStack { let lower = s => s\n if name.lower() == \"Ann\" { Text(\"x\") } }",
    ] {
        assert!(lints(body).is_empty(), "{body}");
    }
}
