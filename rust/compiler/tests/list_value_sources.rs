#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, Trust, compile};

fn compile_page(source: &str) -> Result<(), String> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust: Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

const SETUP: &str = "type P { id: string, n: int, note: string? }\nstate rows: [P] = []\nstate more: [P] = []\nstate source: [P]? = nil\nstate out: [P] = []\nstate names: [string] = []\nstate numbers: [int] = []";

#[test]
fn a_typed_list_from_coalesce_is_checked() {
    for (change, message) in [
        (r#"rows = source ?? [["id": "a"]]"#, "missing field n on P"),
        (r#"rows = source ?? [["id": "a", "n": 1, "m": 2]]"#, "unknown field m on P"),
        (r#"rows = [["id": "a"]] ?? rows"#, "missing field n on P"),
        (r#"rows = source ?? [["id": 1, "n": 1]]"#, "expected string, got int"),
        (r#"rows = filter(rows, r => r.n > 0) + [["id": "a"]]"#, "missing field n on P"),
    ] {
        let error = compile_page(&format!("{SETUP}\nButton(\"go\") {{ {change} }}")).unwrap_err();
        assert!(error.ends_with(message), "{change}: {error}");
    }
}

#[test]
fn a_known_optional_list_must_match_the_coalesced_target() {
    let source = "state names: [string]? = [\"x\"]\nstate numbers: [int] = []\n";
    for change in ["numbers = names ?? [1]", "numbers = names ?? []", "numbers = nil ?? names ?? [1]"] {
        let error = compile_page(&format!("{source}Button(\"go\") {{ {change} }}")).unwrap_err();
        assert!(error.ends_with("expected [int]?, got [string]?"), "{change}: {error}");
    }
}

#[test]
fn a_typed_list_from_map_is_checked() {
    for (change, message) in [
        (r#"out = map(rows, r => ["id": "a"])"#, "missing field n on P"),
        (r#"out = map(rows, r => ["id": "a", "n": 1, "z": 2])"#, "unknown field z on P"),
        (r#"out = rows.map(r => ["id": 1, "n": 1])"#, "expected string, got int"),
        (r#"out = map(rows, r => r.note)"#, "expected P, got string?"),
        (r#"names = map(rows, r => r)"#, "expected string, got P"),
        (r#"names = map(rows, r => r.n + 1)"#, "expected string, got int"),
        (r#"numbers = map(rows, r => r.id)"#, "expected int, got string"),
    ] {
        let error = compile_page(&format!("{SETUP}\nButton(\"go\") {{ {change} }}")).unwrap_err();
        assert!(error.ends_with(message), "{change}: {error}");
    }
}

#[test]
fn certain_and_uncertain_list_sources_stay_quiet() {
    for change in [
        r#"rows = source ?? [["id": "a", "n": 1]]"#,
        r#"rows = rows ?? [["id": "a", "n": 1, "note": "x"]]"#,
        r#"rows = nil ?? [["id": "a", "n": 1]]"#,
        r#"rows = filter(rows, r => r.n > 0) + more"#,
        r#"out = map(rows, r => r)"#,
        r#"out = map(rows, r => ["id": r.id, "n": r.n])"#,
        r#"out = rows.map(r => r)"#,
        r#"names = map(rows, r => r.id)"#,
        r#"names = rows.map(r => r.id.upper())"#,
        r#"names = map(rows, "id")"#,
        r#"numbers = map(rows, (r, i) => i)"#,
    ] {
        assert_eq!(compile_page(&format!("{SETUP}\nButton(\"go\") {{ {change} }}")), Ok(()), "{change}");
    }
    let optional = "state a: [int]? = nil\nstate b: [int]? = nil\nstate c: [int]? = nil\nstate out: [int] = []\n";
    for change in ["out = a ?? b ?? []", "out = a ?? b ?? c ?? []", "out = (a ?? b) ?? [1]", "out = a ?? (b ?? [])"] {
        assert_eq!(compile_page(&format!("{optional}Button(\"go\") {{ {change} }}")), Ok(()), "{change}");
    }
    let error = compile_page(&format!("{optional}Button(\"go\") {{ out = a ?? [\"x\"] ?? [] }}")).unwrap_err();
    assert!(error.ends_with("expected int, got string"), "{error}");
    let loose = "type P { id: string, n: int }\nstate loose = []\nstate out: [P] = []\nButton(\"go\") { out = map(loose, r => [[\"id\": \"a\"]]) }";
    assert_eq!(compile_page(loose), Ok(()));
    let dict = "type P { id: string, n: int }\nstate counts: [string: P] = [:]\nstate out: [P] = []\nButton(\"go\") { out = map(counts, e => [[\"id\": \"a\"]]) }";
    assert_eq!(compile_page(dict), Ok(()));
}
