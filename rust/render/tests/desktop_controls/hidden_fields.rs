use crate::{desktop_input::Screen, pointer::surface};
use loom_runtime::{
    controls::{
        keyboard::{COMMAND, SHIFT},
        typing::{Found, InputTarget, Typed},
    },
    session::Input,
};

const SECURE: [(&str, &str); 2] = [(".secure(hidden)", ", text: $word"), (".secure(hidden)", "")];
const ROLE: [(&str, &str); 2] = [
    (r#".secretField(hidden ? "key" : "")"#, ""),
    (r#".secretField(hidden ? "key" : "").secure(hidden)"#, ""),
];
const WAYS: [bool; 2] = [true, false];

fn typed_in((modifiers, binding): (&str, &str), clicks: bool) -> Screen {
    let source = format!(
        r#"state hidden = false
        state word = ""
        VStack {{ TextField("Input"{binding}){modifiers}.id("field").fillWidth(); TextField("Other").id("other").fillWidth() }}"#
    );
    let mut screen = Screen::open(&source, surface(300., 100.));
    if clicks {
        let field = screen.place("field");
        screen.tap(30., field.y + field.height / 2.);
    } else {
        screen.typed(Typed::Find(InputTarget::Name("field"), Found::Caret));
    }
    screen.write("open");
    screen
}

impl Screen {
    fn conceal(&mut self, hidden: bool) {
        self.set("hidden", Input::Bool(hidden));
        self.frame();
    }

    fn told_length(&mut self) -> usize {
        self.spoken_rows()[0].value.chars().count()
    }
}

#[test]
fn a_text_stays_when_its_field_is_hidden_and_shown_again() {
    for kind in SECURE {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            assert_eq!(screen.told_length(), 4, "{kind:?} {way}");
            screen.conceal(true);
            assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            screen.write("xy");
            for hidden in [true, false, true, false] {
                screen.conceal(hidden);
                assert_eq!(screen.told_length(), if hidden { 0 } else { 6 }, "{kind:?} {way}");
            }
        }
    }
}

#[test]
fn undo_after_hiding_tells_nothing() {
    for kind in SECURE.into_iter().chain(ROLE) {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            screen.conceal(true);
            for flags in [COMMAND, COMMAND, COMMAND | SHIFT] {
                screen.typed(Typed::Key { code: loom_runtime::controls::input_keys::code("z").unwrap_or(0), letter: Some("z"), flags });
                screen.frame();
                assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            }
        }
    }
}

#[test]
fn a_hidden_field_keeps_its_text_without_the_focus() {
    for kind in SECURE {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            screen.conceal(true);
            screen.typed(Typed::Find(InputTarget::Name("other"), Found::Caret));
            screen.frame();
            assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            screen.conceal(false);
            assert_eq!(screen.told_length(), 4, "{kind:?} {way}");
        }
    }
}
