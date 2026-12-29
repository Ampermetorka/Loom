#![forbid(unsafe_code)]
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    host::{Binding, Effect, Kind},
    model::Trust,
    session::{Event, Input, Session},
};

const REFUSED: &str = include_str!("fixtures/refused-waits.txt");

#[test]
fn a_loop_goes_on_after_every_wait_that_fails_at_once() {
    let hex = REFUSED.trim();
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let binding = Binding {
        name: "time.sleep",
        kind: Kind::Async,
        access: Trust::App,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let mut s = Session::open_with_host(document, Trust::App, &[], &[binding]).unwrap();
    let counts = |s: &Session<'_>| [0, 1, 2].map(|slot| s.values().text(s.state()[slot]).unwrap());
    s.step(&[Event::Activate {
        instance: 0,
        property: 35,
    }])
    .unwrap();
    assert!(matches!(s.effects(), [Effect::Await { request: 1, .. }]));
    assert_eq!(counts(&s), ["120", "0", "waiting"]);
    s.step(&[Event::Reply {
        request: 1,
        branch: 0,
        answer: Ok(Input::Null),
    }])
    .unwrap();
    assert!(s.effects().is_empty());
    assert_eq!(counts(&s), ["199", "1", "done"]);
}
