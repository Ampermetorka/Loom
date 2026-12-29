#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Session},
};

fn made(source: &str) -> String {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = loom_compiler::compile(source, &options).unwrap().document;
    let slot = document
        .state
        .iter()
        .position(|s| &*s.name == "made")
        .unwrap();
    let bytes = document.encoded().unwrap();
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let mut session = Session::open(document, Trust::App).unwrap();
    session.step(&[Event::Handler("run", &[])]).unwrap();
    session.values().text(session.state()[slot]).unwrap()
}

#[test]
fn the_compiler_works_a_value_out_like_the_page() {
    for (call, argument, answer) in [
        ("trim(_)", "\" \u{301}a \"", "a"),
        ("splitWhitespace(_)", "\" \u{301}a b\"", "[a, b]"),
        ("parseInt(_)", "\" 7\u{200b}\"", "7"),
        ("parseDouble(_)", "\"\u{200b}7.5\"", "7.5"),
        (
            "groupBy(_, r => r.kind) ?? \"none\"",
            "[[\"kind\": \"a\"], [\"id\": 2]]",
            "none",
        ),
        (
            "count(groupBy(_, r => r.kind))",
            "[[\"kind\": \"a\"], [\"id\": 2]]",
            "0",
        ),
    ] {
        let fixed = call.replace('_', argument);
        let page = call.replace('_', "given");
        assert_eq!(
            made(&format!(
                "state made = {fixed}\non run() {{ }}\nText(\"\")\n"
            )),
            answer,
            "the compiler, {call}"
        );
        assert_eq!(
            made(&format!(
                "state given = {argument}\nstate made = nil\non run() {{ made = {page} }}\non change() {{ given = made }}\nText(\"\")\n"
            )),
            answer,
            "the page, {call}"
        );
    }
}
