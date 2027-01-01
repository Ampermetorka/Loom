#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn lints(body: &str) -> Vec<String> {
    let libraries = Libraries::standard();
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    let source = format!("state items = [\"a\", \"b\"]\nstate name = \"Ann\"\nstate rec = [\"-1\": \"x\", \"1\": \"y\"]\n{body}\n");
    let compiled = check(&source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().filter(|w| w.lint() == Some("bad-constant")).map(|w| w.message).collect()
}

#[test]
fn a_local_closure_named_count_is_kept_quiet() {
    let body = "VStack { let count = xs => 0\n Text(items[count(items)]) }";
    assert!(lints(body).is_empty(), "{:?}", lints(body));
}

#[test]
fn an_index_that_is_always_outside_is_reported() {
    for body in ["Text(items[-1])", "Text(items[count(items)])", "Text(items[items.count])", "Text(items[items.count()])", "Text(str(name[-1]))"] {
        let found = lints(body);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert!(found[0].contains("is always nil"), "{body}: {found:?}");
    }
    for body in ["Text(items[0])", "Text(items[count(items) - 1])", "Text(items[items.count - 1])", "Text(last(items))", "Text(str(rec[-1]))", "Text(str(rec[count(rec)]))"] {
        assert!(lints(body).is_empty(), "{body}");
    }
}

#[test]
fn a_state_the_page_writes_is_kept_quiet() {
    for start in ["[]", "\"\""] {
        let body = format!("state m = {start}\nVStack {{ Text(str(m[-1]))\n Text(str(m[count(m)]))\n Button(\"b\") {{ m = [\"-1\": 4] }} }}");
        assert!(lints(&body).is_empty(), "{body}: {:?}", lints(&body));
    }
    let body = "state m = []\nText(str(m[-1]))";
    assert_eq!(lints(body).len(), 1, "{:?}", lints(body));
}
