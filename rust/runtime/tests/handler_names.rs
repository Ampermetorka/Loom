#![forbid(unsafe_code)]
use loom_runtime::{
    binary::{DecodeProfile, valid_name},
    document::decode,
    host::Effect,
    model::Trust,
    session::{Event, Input, Session},
};

const PAGE: &str = include_str!("fixtures/handler-names.txt");

#[test]
fn a_handler_is_found_by_every_spelling_of_its_name() {
    let hex = PAGE.trim();
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    for profile in [DecodeProfile::Standard, DecodeProfile::Bundled] {
        let document = decode(&bytes, profile).unwrap();
        let mut session = Session::open(document, Trust::App).unwrap();
        for (button, total) in [(0, "1"), (1, "11"), (2, "11")] {
            let mut buttons = (0..).zip(session.instances()).filter(|(_, i)| {
                let properties = i.properties.slice(session.properties()).unwrap();
                properties.iter().any(|p| p.key == 35 && p.action.is_some())
            });
            let instance = buttons.nth(button).unwrap().0;
            session
                .step(&[Event::Activate {
                    instance,
                    property: 35,
                }])
                .unwrap();
            let is_sent = matches!(session.effects(), [Effect::Emit { .. }]);
            assert_eq!(is_sent, button == 2);
            assert_eq!(session.values().text(session.state()[0]).unwrap(), total);
        }
        session
            .step(&[Event::Handler("caf\u{e9}", &[Input::Int(5)])])
            .unwrap();
        session
            .step(&[Event::Handler("cafe\u{301}", &[Input::Int(4)])])
            .unwrap();
        session
            .step(&[Event::Handler("cafe", &[Input::Int(9)])])
            .unwrap();
        assert_eq!(session.values().text(session.state()[0]).unwrap(), "20");
    }
}

#[test]
fn a_name_has_letters_and_numbers_of_every_language_and_up_to_64_characters() {
    for name in [
        "save",
        "save_2",
        "зберегти",
        "кнопка_1",
        "e\u{301}te\u{301}",
        "保存",
        "٣",
        "Ⅳ",
    ] {
        assert!(valid_name(name, 64, false), "{name}");
    }
    for name in [
        "",
        "a b",
        "a-b",
        "а.б",
        "_\u{301}",
        "\u{301}a",
        "сохранить!",
        "👍",
        "a\u{2014}b",
    ] {
        assert!(!valid_name(name, 64, false), "{name:?}");
    }
    assert!(valid_name("меню.открыть", 128, true));
    assert!(!valid_name("меню", 128, true));
    for letter in ["a", "я", "e\u{301}"] {
        assert!(valid_name(&letter.repeat(64), 64, false));
        assert!(!valid_name(&letter.repeat(65), 64, false));
    }
}
