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
fn a_wrong_default_names_the_component_and_the_parameter() {
    let source = "VStack { Card() }\ncomponent Card(title: string = 5) {\n    Text(title)\n}";
    let error = compiled(source).err().unwrap();
    assert_eq!(error.message, "the default of title in component Card: expected string, got int");
    assert_eq!(error.line, 1);
    let passed = "VStack { Card(title: \"a\") }\ncomponent Card(title: string = 5) {\n    Text(title)\n}";
    assert!(compiled(passed).is_ok());
}
