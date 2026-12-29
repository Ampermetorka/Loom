#![forbid(unsafe_code)]

use loom_compiler::{Options, compile, libraries::Libraries};
use loom_runtime::{
    model::{Trust, Value},
    session::{Event, Input, Session},
};

fn bytecode(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

#[test]
fn decoding_checks_every_row_after_a_binary_round_trip() {
    let bytes = bytecode(
        r#"type Item { id: int, title: string, note: string? }
type Page { rows: [Item] }
state rows = []
on receive(payload) {
    let page = jsonDecode(payload, Page)
    rows = page?.rows ?? []
}
Text(count(rows))"#,
    );
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(page.trust(), Trust::Untrusted);
    assert!(page.has_handler("receive"));
    let first = r#"{"title":"A","note":null,"id":1}"#;
    for (last, count) in [
        (r#"{"id":2,"title":"B","note":"ok"}"#, 2),
        (r#"{"id":2,"title":false,"note":"ok"}"#, 0),
        (r#"{"title":"B","id":2}"#, 2),
        (r#"{"id":2,"title":"B","other":"ok"}"#, 0),
    ] {
        let payload = format!(r#"{{"rows":[{first},{last}]}}"#);
        page.step(&[Event::Handler("receive", &[Input::Text(&payload)])])
            .unwrap();
        let Value::List(rows) = page.state()[0] else {
            panic!("{last}")
        };
        assert_eq!(page.values().list(rows).unwrap().len(), count, "{last}");
    }
}
