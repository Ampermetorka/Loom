#![forbid(unsafe_code)]

use loom_runtime::controls::{
    keyboard::COMMAND,
    menu::{
        MenuAction::*, MenuEntry, MenuKey, MenuKeyboard, UnicodeMenuText, equivalent, step,
    },
    submenu::{self, Activation, Entry, Focus},
};

fn row(title: &str) -> MenuEntry<'_> {
    MenuEntry {
        searchable: title,
        equivalent: "",
        enabled: true,
        separator: false,
        inert: false,
        submenu: false,
    }
}

#[test]
fn keyboard_walks_the_document_menu_and_its_submenu() {
    let rows = [
        row("Reply"),
        MenuEntry {
            separator: true,
            ..row("")
        },
        MenuEntry {
            inert: true,
            enabled: false,
            ..row("Info")
        },
        MenuEntry {
            enabled: false,
            ..row("Pin")
        },
        MenuEntry {
            submenu: true,
            ..row("Mute")
        },
        row("Delete"),
    ];
    let child = [row("Hour"), row("Day")];
    let child_ids = [60, 1440];
    let mute = Entry {
        selectable: true,
        enabled: true,
        submenu: true,
        picks_with_submenu: true,
        ..Entry::default()
    };
    let mut keys = MenuKeyboard::new(true);

    for (name, selected, parent, wanted) in [
        ("down", None, None, Select(Some(0))),
        ("down", Some(0), None, Select(Some(4))),
        ("right", Some(4), None, Activate(4)),
        ("left", Some(0), Some(4), Back(4)),
        ("up", Some(4), None, Select(Some(0))),
        ("up", Some(0), None, Select(Some(5))),
        ("down", Some(5), None, Select(Some(0))),
        ("down", Some(0), None, Select(Some(4))),
        ("return", Some(4), None, Activate(4)),
        ("down", Some(0), Some(4), Select(Some(1))),
        ("return", Some(1), Some(4), Activate(1)),
        ("up", None, None, Select(Some(5))),
        ("up", Some(5), None, Select(Some(4))),
        ("right", Some(4), None, Activate(4)),
        ("escape", Some(0), Some(4), Back(4)),
        ("escape", Some(4), None, Close),
    ] {
        let entries = if parent.is_some() {
            &child[..]
        } else {
            &rows[..]
        };
        let request = MenuKey {
            name,
            return_flags: (name == "return").then_some(0),
            ..MenuKey::default()
        };
        let action = keys
            .press(
                &UnicodeMenuText,
                request,
                entries,
                selected,
                None,
                parent,
                false,
            )
            .unwrap();
        assert_eq!(
            action, wanted,
            "{name} from {selected:?}, parent {parent:?}"
        );
        if action == Activate(4) {
            assert_eq!(
                submenu::activate(mute, false),
                Activation::Submenu(Focus::Keyboard)
            );
            assert_eq!(step(&child, None, true, true), Some(0));
        }
        if name == "return"
            && let (Some(parent), Activate(row)) = (parent, action)
        {
            let mut path = Vec::new();
            submenu::menu_path(&[None, Some(parent)], row, &mut path);
            assert_eq!(path, [4, 1]);
            assert_eq!(child_ids[path[1]], 1440);
        }
    }
}

#[test]
fn letters_and_shortcuts_resolve_to_enabled_document_menu_rows() {
    let rows = [
        row("Copy"),
        row("Copy Link"),
        MenuEntry {
            equivalent: "⌘S",
            ..row("Send")
        },
        MenuEntry {
            equivalent: "⌘R",
            enabled: false,
            ..row("Reply")
        },
    ];
    let ids = ["0", "1", "send", "reply"];
    let mut keyboard = MenuKeyboard::new(true);
    let mut selected = None;
    for (index, letter) in ["c", "o", "p", "y", " ", "l"].into_iter().enumerate() {
        let action = keyboard
            .type_text(&UnicodeMenuText, letter, index as f64 * 0.01, &rows, selected)
            .unwrap();
        if let Search(Some(row)) = action {
            selected = Some(row);
        }
        if let Some(want) = match letter {
            "y" => Some(0),
            "l" => Some(1),
            _ => None,
        } {
            assert_eq!(selected, Some(want), "after {letter:?}");
        }
    }
    for (key, shortcut, want) in [("r", "⌘R", None), ("s", "⌘S", Some("send"))] {
        let press = MenuKey {
            name: key,
            flags: COMMAND,
            shortcut: Some(shortcut),
            ..MenuKey::default()
        };
        let action = keyboard
            .press(&UnicodeMenuText, press, &rows, selected, None, None, false)
            .unwrap();
        assert_eq!(action, Shortcut(shortcut));
        assert_eq!(equivalent(&rows, shortcut).map(|row| ids[row]), want);
    }
}

#[test]
fn unicode_type_ahead_resolves_document_menu_rows() {
    let cyrillic = [row("Ответить"), row("Копировать"), row("Удалить")];
    let mut keyboard = MenuKeyboard::new(true);
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "к", 1.0, &cyrillic, None).unwrap(),
        Search(Some(1))
    );
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "у", 1.5, &cyrillic, Some(1)).unwrap(),
        Search(Some(2))
    );
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "д", 1.55, &cyrillic, Some(2)).unwrap(),
        Search(Some(2))
    );

    let accents = [row("E\u{301}cole"), row("Echo")];
    let mut keyboard = MenuKeyboard::new(true);
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "é", 1.0, &accents, None).unwrap(),
        Search(Some(0))
    );
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "e", 1.5, &accents, Some(0)).unwrap(),
        Search(Some(1))
    );

    let thai = [row("\u{e19}\u{e01}"), row("\u{e19}\u{e49}\u{e33}")];
    let mut keyboard = MenuKeyboard::new(true);
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "\u{e19}", 1.0, &thai, None).unwrap(),
        Search(Some(0))
    );
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "\u{e49}", 1.05, &thai, Some(0)).unwrap(),
        Search(None)
    );
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, "\u{e33}", 1.1, &thai, Some(0)).unwrap(),
        Search(Some(1))
    );

    let greek = [row("Αποδοχή"), row("Αποστολή")];
    let mut keyboard = MenuKeyboard::new(true);
    let mut selected = None;
    for (i, letter) in ["Α", "Π", "Ο", "Σ"].into_iter().enumerate() {
        if let Search(Some(row)) = keyboard
            .type_text(&UnicodeMenuText, letter, 1.0 + i as f64 * 0.05, &greek, selected)
            .unwrap()
        {
            selected = Some(row);
        }
    }
    assert_eq!(selected, Some(1));

    let emoji_rows = [
        MenuEntry {
            enabled: false,
            ..row("📁 Folder")
        },
        row("📂 Folder settings"),
    ];
    let mut keyboard = MenuKeyboard::new(true);
    assert_eq!(
        keyboard.type_text(&UnicodeMenuText, " (FoL) ", 1.0, &emoji_rows, None).unwrap(),
        Search(Some(1))
    );
}

#[test]
fn document_menu_updates_follow_the_selected_id_and_open_child() {
    let entry = |id, title, source| Entry {
        id: Some(id),
        title,
        source,
        selectable: true,
        enabled: true,
        submenu: source.is_some(),
        ..Entry::default()
    };
    let a = 1;
    let b = 2;
    let old = [entry(a, 1, Some(1)), entry(b, 2, None)];
    let new = [entry(3, 3, None), entry(b, 4, None), entry(a, 5, Some(1))];
    for (child, row, expected_child, expected_row) in
        [(Some(0), 0, Some(2), Some(2)), (None, 1, None, Some(1))]
    {
        let change = submenu::update(&new, &old, 0, child, Some(row), None);
        assert_eq!(change.dismiss_from, None);
        assert_eq!(change.child, expected_child);
        assert_eq!(change.selected, expected_row);
        assert!(!change.clear_selection);
    }
    for (before, after) in [
        (&["Hour", "Day"][..], &["Hour", "Week"][..]),
        (&["Hour", "Week"][..], &["Never"][..]),
    ] {
        let encode = |titles: &[&str]| {
            titles
                .iter()
                .enumerate()
                .map(|(i, title)| {
                    let tag = match *title {
                        "Hour" => 1,
                        "Day" => 2,
                        "Week" => 3,
                        "Never" => 4,
                        _ => unreachable!(),
                    };
                    entry(i as u64, tag, None)
                })
                .collect::<Vec<_>>()
        };
        let change = submenu::update(&encode(after), &encode(before), 1, None, Some(0), None);
        assert_eq!(change.dismiss_from, None);
        assert_eq!(change.selected, Some(0));
        assert!(!change.clear_selection);
    }
}
