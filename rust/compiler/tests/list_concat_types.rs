#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};

fn compile_page(source: &str) -> Result<(), String> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).map(drop).map_err(|e| e.to_string())
}

const SETUP: &str = "enum Tab { all, unread }\ntype P { id: string, n: int, note: string? }\nstate rows: [P] = []\nstate numbers: [int] = []\nstate tabs: [Tab] = []";

#[test]
fn a_list_joined_to_a_typed_list_is_checked() {
    for (change, message) in [
        (r#"rows = rows + [["id": "a"]]"#, "missing field n on P"),
        (r#"rows += [["id": "a", "n": 1, "m": 2]]"#, "unknown field m on P"),
        (r#"rows = [["id": 1, "n": 1]] + rows"#, "expected string, got int"),
        (r#"rows = rows + rows + [["id": "a"]]"#, "missing field n on P"),
        (r#"numbers += ["x"]"#, "expected int, got string"),
        (r#"tabs = tabs + ["unred"]"#, "expected Tab, got string"),
    ] {
        let error = compile_page(&format!("{SETUP}\nButton(\"go\") {{ {change} }}")).unwrap_err();
        assert!(error.ends_with(message), "{change}: {error}");
    }
}

#[test]
fn a_correct_join_still_compiles() {
    for change in [
        r#"rows = rows + [["id": "a", "n": 1]]"#,
        r#"rows += [["id": "a", "n": 1, "note": "x"]] + rows"#,
        "rows += []",
        "numbers = numbers + numbers + [1]",
        "tabs += [.all]",
    ] {
        compile_page(&format!("{SETUP}\nButton(\"go\") {{ {change} }}")).unwrap();
    }
}

#[test]
fn a_long_join_compiles() {
    let joins = " + [[id: 1]]".repeat(128);
    let page = format!(
        "type P {{ id: int }}\nstate rows: [P] = []\nButton(\"a\") {{ rows = rows{joins} }}\n"
    );
    let compiled = std::thread::Builder::new().stack_size(16 << 20).spawn(move || compile_page(&page)).unwrap().join().unwrap();
    assert_eq!(compiled, Ok(()));
}
