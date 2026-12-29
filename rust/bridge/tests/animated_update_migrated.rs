#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_motion::Curve;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

fn open(handlers: &str) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let source = format!("state open = false\nstate rows = 1\n{handlers}\nText(\"\\(open) \\(rows)\")");
    compile(&source, &options).unwrap().document.encoded().unwrap()
}

fn handle(session: &mut Session<'_>, name: &str, args: &[Input<'_>]) -> Vec<usize> {
    let doc = session.document();
    let handler = doc
        .handlers
        .iter()
        .find(|h| doc.constants.string(h.name) == Some(name))
        .unwrap();
    session
        .step_at(0.0, vec![Event::ActionFor(handler.action, args, "")], false, false, false)
        .unwrap()
}

#[test]
fn a_block_that_changes_nothing_does_not_animate_the_next_update() {
    let bytes = open("on close() { withAnimation(0.3) { open = false } }");
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let changed = handle(&mut session, "close", &[]);
    assert!(changed.is_empty());
    assert_eq!(session.animation_ms(), 0);
    session.step(&[Event::Set(SlotId(1), Input::Int(2))]).unwrap();
    assert_eq!(session.animation_ms(), 0);
}

#[test]
fn other_changes_of_an_action_do_not_take_the_animation_of_an_idle_block() {
    let bytes = open("on scroll(y) { rows = y; withAnimation(0.3) { open = y > 40 } }");
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    handle(&mut session, "scroll", &[Input::Int(10)]);
    assert_eq!(session.animation_ms(), 0);
    handle(&mut session, "scroll", &[Input::Int(50)]);
    assert_eq!(session.animation_ms(), 300);
    handle(&mut session, "scroll", &[Input::Int(60)]);
    assert_eq!(session.animation_ms(), 0);
}

#[test]
fn an_idle_block_keeps_the_animation_of_an_earlier_one() {
    let bytes = open("on both() { withAnimation(0.2) { rows += 1 }; withAnimation(0.5) { open = false } }");
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    handle(&mut session, "both", &[]);
    assert_eq!(session.animation_ms(), 200);
}

#[test]
fn an_unchanged_value_from_the_host_does_not_animate_the_next_update() {
    let bytes = open("");
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session
        .step(&[
            Event::Animate(Curve::named("easeOut", 0.3, 0.0)),
            Event::Set(SlotId(0), Input::Bool(false)),
        ])
        .unwrap();
    assert_eq!(session.animation_ms(), 0);
    session.step(&[Event::Set(SlotId(1), Input::Int(2))]).unwrap();
    assert_eq!(session.animation_ms(), 0);
    session
        .step(&[
            Event::Animate(Curve::named("easeOut", 0.3, 0.0)),
            Event::Set(SlotId(0), Input::Bool(true)),
        ])
        .unwrap();
    assert_eq!(session.animation_ms(), 300);
}

#[test]
fn an_event_inside_a_block_animates_the_answer_of_the_host() {
    let bytes = open("on ask() { withAnimation(0.3) { emit(\"load\") } }");
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    handle(&mut session, "ask", &[]);
    assert_eq!(session.animation_ms(), 300);
    session.step(&[Event::Set(SlotId(1), Input::Int(2))]).unwrap();
    assert_eq!(session.animation_ms(), 0);
}
