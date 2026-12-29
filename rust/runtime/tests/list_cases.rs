#![forbid(unsafe_code)]
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Input, Session},
    values::Error,
};

const PAGE: &str = include_str!("fixtures/list-cases.txt");

fn page() -> Vec<u8> {
    let hex = PAGE.trim();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn a_list_of_texts_is_filtered_and_summed_by_their_case() {
    let bytes = page();
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let session = Session::open(document, Trust::App).unwrap();
    let texts: Vec<_> = session
        .properties()
        .iter()
        .filter(|p| p.key == 0)
        .map(|p| session.values().text(p.value).unwrap())
        .collect();
    assert_eq!(
        texts,
        ["2", "élan", "0", "0", "1", "0ADAADAÉLAN", "0é", "0", "10"]
    );
}

#[test]
fn a_plugin_pays_for_the_case_of_every_text() {
    let bytes = page();
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let mut call = |name, size| session.step(&[Event::Handler(name, &[Input::Int(size)])]);
    for name in ["find", "add", "order"] {
        call(name, 1 << 10).unwrap();
        assert_eq!(
            call(name, 1 << 16),
            Err(Error::Limit("instruction limit")),
            "{name}"
        );
    }
}
