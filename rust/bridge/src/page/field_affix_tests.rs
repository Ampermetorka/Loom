use super::*;
use loom_runtime::controls::{field_label::FieldLabel, keyboard::COMMAND};

fn label(id: u64) -> FieldLabel {
    crate::with_painted_page(id, |s| {
        s.display
            .layers
            .iter()
            .find_map(|layer| FieldLabel::read(s.layout, s.session, layer).unwrap())
            .unwrap()
    })
    .unwrap()
}

fn page(modifiers: &str, name: &str) -> u64 {
    install_field_host();
    open(&format!(
        "state name = \"{name}\"\nTextField(\"Name of the bot\", text: $name){modifiers}.frame(width: 200)"
    ))
}

fn edit(id: u64) -> (String, std::ops::Range<usize>, String) {
    crate::with_page_snapshot(id, |s| {
        let name = s
            .session
            .values()
            .text(s.session.state()[0])
            .unwrap()
            .to_string();
        let edit = &s.layout.focused_field().unwrap().1.edit;
        (name, edit.selection(), edit.selected().to_owned())
    })
    .unwrap()
}

fn key(id: u64, code: u16, letter: Option<&str>, flags: u32) {
    type_field(
        id,
        Typed::Key {
            code,
            letter,
            flags,
        },
    );
}

const BOT: &str = ".prefix(\"@\").suffix(name == \"\" ? \"\" : \"bot\")";

#[test]
fn the_prefix_and_the_suffix_stand_around_the_text_of_the_field() {
    let id = page(BOT, "news");
    let shown = label(id);
    assert_eq!(
        (shown.text.as_str(), shown.suffix.map(|suffix| suffix.0)),
        ("@newsbot", Some("@news".len()))
    );
    assert!(crate::free(id));
}

#[test]
fn the_prefix_is_painted_like_the_text_and_the_suffix_like_a_hint() {
    let shown = |modifiers: &str, name: &str| {
        let id = page(modifiers, name);
        let shown = label(id);
        assert!(crate::free(id));
        (shown.text, shown.color, shown.suffix)
    };
    assert_eq!(shown(".prefix(\"@\")", "news"), shown("", "@news"));
    let (text, color, suffix) = shown(".suffix(\"bot\")", "news");
    assert_eq!(text, "newsbot");
    assert_eq!(suffix.map(|suffix| suffix.0), Some(4));
    assert_ne!(suffix.unwrap().1, color);
    assert_ne!(suffix, shown(".suffix(\"bot\").tint(.red)", "news").2);
    assert_eq!(shown("", "news"), shown(".tint(.red)", "news"));
}

#[test]
fn a_prefix_takes_the_place_of_the_placeholder_and_a_suffix_does_not() {
    for (modifiers, expected) in [
        (".prefix(\"t.me/\")", "t.me/"),
        (".suffix(\"bot\")", "Name of the bot"),
    ] {
        let id = page(modifiers, "");
        assert_eq!(label(id).text, expected);
        assert!(crate::free(id));
    }
}

#[test]
fn keys_stay_in_the_text_between_the_affixes() {
    let id = page(BOT, "news");
    type_field(id, Typed::Focus(Some(0), None));
    type_field(id, Typed::Select([0, 0]));
    key(id, 123, None, 0);
    key(id, 115, None, 0);
    assert_eq!(edit(id).1, 0..0);
    key(id, 51, None, 0);
    assert_eq!(edit(id).0, "news");
    type_field(id, Typed::Select([4, 4]));
    key(id, 124, None, 0);
    key(id, 117, None, 0);
    assert_eq!(edit(id).0, "news");
    type_field(
        id,
        Typed::hit(
            Caret {
                index: 2,
                upstream: false,
            },
            2,
            false,
        ),
    );
    assert_eq!(edit(id).2, "news");
    key(id, 124, None, 0);
    assert_eq!(edit(id).1, 4..4);
    key(id, 0, Some("a"), COMMAND);
    assert_eq!(edit(id).2, "news");
    type_field(id, Typed::Text("cat"));
    assert_eq!(edit(id).0, "cat");
    assert_eq!(label(id).text, "@catbot");
    assert!(crate::free(id));
}

#[test]
fn the_limit_of_a_field_counts_only_its_text() {
    let id = page(".prefix(\"t.me/\").suffix(\"bot\").limit(4)", "");
    type_field(id, Typed::Focus(Some(0), None));
    for letter in ["n", "e", "w", "s", "x"] {
        type_field(id, Typed::Text(letter));
    }
    assert_eq!(edit(id).0, "news");
    assert!(crate::free(id));
}

#[test]
fn a_password_has_no_affixes_and_a_line_break_in_one_stays_on_the_line() {
    for (modifiers, expected) in [
        (".prefix(\"@\").suffix(\"bot\").secure()", "••••"),
        (".prefix(\"a\\nb\").suffix(\"c\\nd\")", "a bnewsc d"),
    ] {
        let id = page(modifiers, "news");
        assert_eq!(label(id).text, expected);
        assert!(crate::free(id));
    }
}

#[test]
fn the_affixes_of_a_right_to_left_text_start_at_the_right() {
    let id = page(
        ".prefix(\"@\").suffix(\"!\").layoutDirection(.rightToLeft)",
        "שלום",
    );
    crate::page::motion_tests::use_app_fields(id, true, false);
    let shown = label(id);
    assert_eq!(shown.text, "@שלום!");
    assert_eq!(shown.align, loom_runtime::layout::style::Align::End);
    assert!(crate::free(id));
}

#[test]
fn a_field_of_the_app_places_its_lines_and_hint_like_the_apps_field() {
    for (height, value, options, centre, right) in [
        (20, "Anna", "", 16., 0.), (28, "Anna", "", 16., 0.), (33, "Anna", "", 16., 0.), (28, "", "", 16., 0.),
        (34, "Anna", "", 17., 0.), (16, "Anna", "", 8., 0.),
        (28, "", ".textAlign(\"end\")", 16., 8.), (28, "Anna", ".textAlign(\"end\")", 16., 8.),
    ] {
        install_field_host();
        let id = open(&format!("state name = \"{value}\"\nVStack {{ TextField(\"Name\", text: $name){options}.frame(width: 200, height: {height}) }}"));
        crate::page::motion_tests::use_app_fields(id, true, false);
        let found = crate::with_painted_page(id, |s| {
            s.display.layers.iter().find_map(|layer| Some((layer.frame, FieldLabel::read(s.layout, s.session, layer).unwrap()?))).unwrap()
        });
        let (element, label) = found.unwrap();
        assert_eq!(element.height, f64::from(height), "{height} {value:?} {options}");
        let shown = label.clip();
        assert_eq!(shown.y + shown.height / 2. - element.y, centre, "{height} {value:?} {options}");
        if right > 0. {
            assert_eq!(element.x + element.width - shown.x - shown.width, right, "{height} {value:?} {options}");
        }
        assert!(crate::free(id));
    }
}
