#![forbid(unsafe_code)]

use loom_compiler::{Options, Value, compile, libraries::Libraries};
use loom_runtime::{
    model::Trust,
    session::{Event, Session},
};
use loom_tools::runner::values::export;

fn page(source: &str) -> Result<Vec<u8>, loom_compiler::CompileError> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    Ok(compile(source, &options)?.document.encoded().unwrap())
}

#[test]
fn empty_patterns_and_unknown_calendars_return_nil() {
    for expression in [
        r#"formatDatePattern(1797435130, "")"#,
        r#"formatDatePattern(1797435130, "dd MMMM", "en", "UTC", "lunar")"#,
    ] {
        let source = format!("state output = nil\non run() {{ output = {expression} }}\nVStack {{}}");
        let bytes = page(&source).unwrap();
        let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
        assert_eq!(session.trust(), Trust::Untrusted);
        assert!(session.has_handler("run"));
        session.step(&[Event::Handler("run", &[])]).unwrap();
        assert_eq!(
            export(session.values(), session.state()[0]).unwrap(),
            Value::Null,
            "{expression}"
        );
    }
}

#[test]
fn date_pattern_requires_a_pattern_argument() {
    assert!(page("state o = formatDatePattern(1)\nVStack {}").is_err());
}
