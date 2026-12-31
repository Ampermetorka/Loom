#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, Trust, compile};

fn warnings(handlers: &str) -> Vec<String> {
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
    let source = format!("state last = \"\"\n{handlers}\nText(last)");
    let compiled = compile(&source, &options).unwrap_or_else(|e| panic!("{source}: {e}"));
    compiled.warnings.iter().map(ToString::to_string).collect()
}

#[test]
fn a_key_name_that_never_arrives_names_the_one_that_does() {
    for (handlers, column, message) in [
        ("on key(name) { if name == \"enter\" { last = name } }", 19, "on key never receives \"enter\"; that key arrives as \"return\""),
        ("on key(code, mods) { if \"esc\" == code { last = code } }", 34, "on key never receives \"esc\"; that key arrives as \"escape\""),
        ("on keyUp(name) { if name != \"Backspace\" { last = name } }", 21, "on keyUp never receives \"Backspace\"; that key arrives as \"delete\""),
        ("on fieldKey(name, id) { last = name == \"ArrowUp\" ? id : \"\" }", 32, "on fieldKey never receives \"ArrowUp\"; that key arrives as \"up\""),
    ] {
        assert_eq!(warnings(handlers), [format!("2:{column}: {message}")], "{handlers}");
    }
}

#[test]
fn names_that_arrive_and_names_the_page_may_send_do_not_warn() {
    for handlers in [
        "on key(name) { if name == \"return\" || name == \"escape\" || name == \"tab\" || name == \"a\" { last = name } }",
        "on key(name) { if name == \"enter\" || name == \"return\" { last = name } }",
        "on key(name) { if name == \"enter\" { last = name } }\non press() { emit(\"key\", \"enter\") }",
        "on key(name) { let name = \"enter\"; if name == \"enter\" { last = name } }",
        "on key(name, mods) { if mods == \"enter\" { last = name } }",
        "on pick(name) { if name == \"enter\" { last = name } }",
    ] {
        assert_eq!(warnings(handlers), Vec::<String>::new(), "{handlers}");
    }
}
