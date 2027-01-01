#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Compiled, Options, compile};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
}

#[test]
fn a_curve_in_with_animation_says_what_it_takes() {
    for argument in [".spring", "duration: 0.3", "0.2 + 0.1", ".easeOut(duration: 0.2)"] {
        let source =
            format!("state on = false\nButton(\"a\") {{ withAnimation({argument}) {{ on = true }} }}");
        let error = compiled(&source).err().unwrap();
        assert!(error.message.starts_with("withAnimation takes a duration in seconds"), "{}", error.message);
        assert_eq!(error.line, 2);
    }
    for argument in ["", "(0.3)", "()"] {
        let source = format!("state on = false\nButton(\"a\") {{ withAnimation{argument} {{ on = true }} }}");
        assert!(compiled(&source).is_ok(), "{argument}");
    }
}

#[test]
fn a_missing_parenthesis_keeps_its_own_message() {
    for argument in ["(0.3 { on = true }", "(0.3"] {
        let source = format!("state on = false\nButton(\"a\") {{ withAnimation{argument}\n}}");
        let error = compiled(&source).err().unwrap();
        assert_eq!(error.message, "expected ')'", "{argument}");
    }
}
