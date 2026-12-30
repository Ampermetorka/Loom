use crate::desktop_input::{Screen, square};
use loom_runtime::controls::{
    input_keys::code,
    keyboard::{COMMAND, SHIFT},
    typing::Typed,
};

fn key(screen: &mut Screen, name: &str, flags: u32) {
    let letter = (name.len() == 1).then_some(name);
    screen.typed(Typed::Key {
        code: code(name).unwrap_or(0),
        letter,
        flags,
    });
}

fn write(screen: &mut Screen, text: &str) {
    for letter in text.chars() {
        screen.enter(letter.encode_utf8(&mut [0; 4]));
    }
}

fn text(screen: &Screen) -> String {
    screen.page.field_edit().unwrap().text().to_owned()
}

fn undo(screen: &mut Screen) -> String {
    key(screen, "z", COMMAND);
    text(screen)
}

#[test]
fn undo_takes_back_typing_and_deleting_in_one_step() {
    let mut screen = Screen::open(
        "state note = \"\"\nTextField(\"Note\", text: $note).lineLimit(4).frame(width: 200)",
        square(300.),
    );
    screen.typed(Typed::Focus(Some(0), None));
    write(&mut screen, "hello");
    key(&mut screen, "enter", SHIFT);
    write(&mut screen, "you");
    assert_eq!(undo(&mut screen), "");
    key(&mut screen, "z", COMMAND | SHIFT);
    assert_eq!(text(&screen), "hello\nyou");
    write(&mut screen, "ng");
    key(&mut screen, "left", 0);
    key(&mut screen, "right", 0);
    write(&mut screen, "er");
    screen.typed(Typed::Paste("!!"));
    write(&mut screen, "ok");
    for _ in 0..3 {
        key(&mut screen, "backspace", 0);
    }
    assert_eq!(text(&screen), "hello\nyounger!");
    for expected in [
        "hello\nyounger!!ok",
        "hello\nyounger!!",
        "hello\nyounger",
        "hello\nyoung",
        "hello\nyou",
        "",
    ] {
        assert_eq!(undo(&mut screen), expected);
    }
    write(&mut screen, &"a".repeat(300));
    assert_eq!(undo(&mut screen), "");
    write(&mut screen, "a");
    key(&mut screen, "enter", SHIFT);
    write(&mut screen, "b");
    assert_eq!(text(&screen), "a\nb");
    assert_eq!(undo(&mut screen), "");
    write(&mut screen, "abcd");
    key(&mut screen, "home", 0);
    key(&mut screen, "delete", 0);
    key(&mut screen, "delete", 0);
    assert_eq!(text(&screen), "cd");
    assert_eq!(undo(&mut screen), "abcd");
    key(&mut screen, "a", COMMAND);
    write(&mut screen, "xy");
    assert_eq!(undo(&mut screen), "abcd");
    assert_eq!(screen.page.field_edit().unwrap().selected(), "abcd");
}
