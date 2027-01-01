#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, Trust, compile};

fn warnings(source: &str) -> Vec<(u32, u32, String)> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust: Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: true,
            pixels: false,
        },
    )
    .unwrap()
    .warnings
    .into_iter()
    .map(|w| (w.line, w.column, w.message))
    .collect()
}

#[test]
fn a_repeated_record_key_names_the_key_and_the_value_kept() {
    let found = warnings("state p = [\"a\": 1, \"a\": 2]\nText(\"ok\")");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, 1);
    assert!(found[0].2.contains("key a"), "{}", found[0].2);
    assert!(found[0].2.contains("2"), "{}", found[0].2);

    let found = warnings("state p = [a: 1, a: 2, a: 3]\nText(\"ok\")");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].2.contains("key a"), "{}", found[0].2);
    assert!(found[0].2.contains("3 times"), "{}", found[0].2);
    assert!(found[0].2.ends_with(": 3"), "{}", found[0].2);

    let found = warnings("state p = [\"outer\": [\"b\": 1, \"b\": 2]]\nText(\"ok\")");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].2.contains("key b"), "{}", found[0].2);
    assert!(found[0].2.ends_with(": 2"), "{}", found[0].2);

    let found = warnings("state p = [\"é\": 1, \"e\u{301}\": 2]\nText(\"ok\")");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].2.contains("2 times"), "{}", found[0].2);
}

#[test]
fn records_with_distinct_keys_stay_quiet() {
    for source in [
        "state p = [\"a\": 1, \"b\": 2]\nText(\"ok\")",
        "state p = [\"é\": 1, \"e\": 2]\nText(\"ok\")",
        "state p = [\"a\": 1, \"b\": 1]\nText(\"ok\")",
        "state p = [\"a\": 1]\nVStack { Text(str(p.a)); Text(str(mergeRecord(p, [\"b\": 2]).a)) }",
        "VStack { Text(str([...[\"a\": 1], \"b\": 2].a)) }",
        "type P { id: string, n: int }\nstate p: P = [\"id\": \"a\", \"n\": 1]\nText(p.id)",
        "state rows = [[\"id\": \"a\"], [\"id\": \"b\"]]\nText(\"ok\")",
        "component C(x) { Text(x.a) }\nC(x: [\"a\": 1, \"b\": 2])",
        "state p = [:]\nText(\"ok\")",
    ] {
        let found = warnings(source);
        assert!(found.is_empty(), "{source}: {found:?}");
    }
}
