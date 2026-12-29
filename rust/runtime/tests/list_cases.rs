#![forbid(unsafe_code)]
use loom_runtime::{binary::DecodeProfile, document::decode, model::Trust, session::Session};

const PAGE: &str = include_str!("fixtures/list-cases.txt");

#[test]
fn a_list_of_texts_is_filtered_and_summed_by_their_case() {
    let hex = PAGE.trim();
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let session = Session::open(document, Trust::App).unwrap();
    let texts: Vec<_> = session
        .properties()
        .iter()
        .filter(|p| p.key == 0)
        .map(|p| session.values().text(p.value).unwrap())
        .collect();
    assert_eq!(texts, ["2", "Élan", "1", "0ADAADAÉLAN", "10"]);
}
