#![forbid(unsafe_code)]

use loom_compiler::{
    Options, Trust as CompileTrust, compile,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    host::{Binding, Effect, Kind},
    model::{Trust, Value},
    session::{Event, Input, Session},
};

fn compile_group(group: &str) -> Vec<u8> {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"api","summary":"","functions":[{"name":"fetch","parameters":["id"],"kind":"async","access":"public"}]}"#,
        )
        .unwrap(),
    );
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let source = format!(
        "import api\nstate result = nil\non load {{ result = await {group}(api.fetch(1), api.fetch(2)) }}\nText(\"\")"
    );
    compile(&source, &options).unwrap().document.encoded().unwrap()
}

#[test]
fn cancelling_pending_group_awaits_clears_state_and_subsequent_load_resolves() {
    let binding = Binding {
        name: "api.fetch",
        kind: Kind::Async,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    for group in ["all", "race"] {
        let bytes = compile_group(group);
        let mut session = Session::open_with_host(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            Trust::App,
            &[],
            &[binding],
        )
        .unwrap();

        session.step(&[Event::Handler("load", &[])]).unwrap();
        assert_eq!(session.effects().len(), 2, "{group}");
        assert!(matches!(
            session.effects(),
            [
                Effect::Await { request: 1, branch: 0, .. },
                Effect::Await { request: 1, branch: 1, .. }
            ]
        ));

        session.cancel_awaits();
        session
            .step(&[
                Event::Reply { request: 1, branch: 0, answer: Ok(Input::Int(1)) },
                Event::Reply { request: 1, branch: 1, answer: Ok(Input::Int(2)) },
            ])
            .unwrap();
        assert_eq!(session.state()[0], Value::Null, "{group}");

        session.step(&[Event::Handler("load", &[])]).unwrap();
        assert_eq!(session.effects().len(), 2, "{group}");
        let request = match &session.effects()[0] {
            Effect::Await { request, .. } => *request,
            other => panic!("expected await effect, got {other:?}"),
        };
        session
            .step(&[
                Event::Reply { request, branch: 0, answer: Ok(Input::Int(1)) },
                Event::Reply { request, branch: 1, answer: Ok(Input::Int(2)) },
            ])
            .unwrap();
        if group == "all" {
            let Value::List(range) = session.state()[0] else {
                panic!("expected list result for all");
            };
            assert_eq!(session.values().list(range).unwrap(), &[Value::Int(1), Value::Int(2)]);
        } else {
            assert_eq!(session.state()[0], Value::Int(1));
        }
    }
}
