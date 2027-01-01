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

const ROWS: &str = "state rows = [[\"a\": 1, \"id\": \"x\"]]";

#[test]
fn a_loop_item_assignment_names_the_loop_item_and_the_state_row() {
    for change in ["r.a = 2", "r[0] = 2"] {
        let source = format!("{ROWS}\nVStack {{ for r in rows key r.a {{ Button(\"b\") {{ {change} }} }} }}");
        let error = compile_page(&source).unwrap_err();
        assert!(error.contains("r is a loop item"), "{change}: {error}");
        assert!(error.contains("change the row in the state list"), "{change}: {error}");
        assert!(error.contains("rows[i].field = value"), "{change}: {error}");
    }
}

#[test]
fn valid_loop_and_parameter_pages_still_compile() {
    for source in [
        format!("{ROWS}\nVStack {{ for r, i in rows key r.a {{ Button(\"b\") {{ rows[i].a = 2 }} }} }}"),
        format!("{ROWS}\nVStack {{ for r in rows key r.a {{ Button(\"b\") {{ rows[0].a = 2 }} }} }}"),
        format!("{ROWS}\nVStack {{ for r in rows key r.a {{ Button(\"b\") {{ rows[r.id].a = 2 }} }} }}"),
        format!("{ROWS}\nVStack {{ for r in rows key r.a {{ Text(\"\\(r.a)\") }} }}"),
        "state xs = [1, 2]\nVStack { for x in xs { Text(\"\\(x)\") } }".into(),
        "type P { a: int }\nstate rows: [P] = [[\"a\": 1]]\nVStack { for r in rows { Text(\"\\(r.a)\") } }".into(),
        "state r = [[\"a\": 1]]\nVStack { for r in r key r.a { Text(\"\\(r.a)\") } }".into(),
        "state rows = [[\"a\": 1]]\nButton(\"b\") { rows[0].a = 2 }".into(),
        format!("state i = 0\n{ROWS}\nVStack {{ for r, i in rows key r.a {{ Button(\"b\") {{ i = i }} }} }}"),
        format!("state r = 0\n{ROWS}\nVStack {{ for r in rows key r.a {{ Button(\"b\") {{ r = 5 }} }} }}"),
    ] {
        assert_eq!(compile_page(&source), Ok(()), "{source}");
    }
    let unbound = compile_page("component C(row) { Button(\"b\") { row.a = 2 } }\nC(row: [\"a\": 1])");
    assert!(unbound.unwrap_err().contains("pass $slot"));
}
