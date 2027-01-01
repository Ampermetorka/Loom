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
fn a_default_on_a_func_parameter_says_that_it_has_none() {
    for parameter in ["a = 1", "a: int = 1"] {
        let source = format!("func twice({parameter}) = 2\nText(str(twice(1)))");
        let error = compiled(&source).err().unwrap();
        assert_eq!(error.message, "a func parameter takes no default value; only a component's parameter does");
        assert_eq!(error.line, 1);
    }
}
