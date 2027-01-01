use super::{Output, motion_tests, open, step};

const STATES: [&str; 28] = [
    "width",
    "height",
    "contentHeight",
    "rows",
    "numbers",
    "fills",
    "boxes",
    "waves",
    "swatches",
    "notes",
    "pictures",
    "linked",
    "caret",
    "caretMoves",
    "selection",
    "editable",
    "completions",
    "completionFrame",
    "selected",
    "detail",
    "help",
    "helpFrame",
    "finding",
    "query",
    "found",
    "scrollY",
    "gutter",
    "listY",
];

fn text(value: &str) -> Vec<u8> {
    [&[5][..], &(value.len() as u32).to_le_bytes(), value.as_bytes()].concat()
}

fn flag(value: bool) -> Vec<u8> {
    vec![if value { 2 } else { 1 }]
}

fn int(value: i64) -> Vec<u8> {
    [&[3][..], &value.to_le_bytes()].concat()
}

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [&[6][..], &(items.len() as u32).to_le_bytes(), &items.concat()].concat()
}

struct Editor(u64);

impl Editor {
    fn open(meta: &str, access: u32) -> Self {
        let states: String = STATES.iter().map(|name| format!("state {name} = 0\n")).collect();
        let source = format!(
            "{meta}\nstate text = \"\"\n{states}
            on open(part, isLast, language) {{ emit(\"opened\", part, isLast, language) }}
            on insert(piece) {{ emit(\"edit\", [\"kind\": \"insert\", \"text\": piece]); emit(\"after\", text) }}
            on set(piece) {{ emit(\"edit\", [\"kind\": \"set\", \"text\": piece]) }}
            on press(code, keys, owner) {{ emit(\"pressed\", code, keys, owner) }}
            Rect().id(text)"
        );
        let document = motion_tests::test_document(&source);
        let answer = open(Some(&document), access, Some(&motion_tests::packet(None, None)));
        assert_eq!(answer.state, crate::DONE);
        Self(answer.id)
    }

    fn ask(&self, request: &[Vec<u8>]) -> Vec<u8> {
        let answer = step(self.0, Some(&[b"LPS1LPI1".to_vec(), list(request)].concat()), Output::Advance);
        assert_eq!(answer.state, crate::DONE);
        let bytes = crate::find::<Vec<u8>>(answer.id).unwrap().to_vec();
        assert!(crate::free(answer.id));
        bytes
    }

    fn answer(&self, handler: &str, args: &[Vec<u8>]) -> Vec<u8> {
        self.ask(&[text("send"), int(1), list(&[int(1), text(handler), list(args)])])
    }

    fn send(&self, handler: &str, args: &[Vec<u8>]) -> Vec<&'static str> {
        let answer = self.answer(handler, args);
        let mut told: Vec<_> = ["opened", "edit", "after", "changed", "complete"]
            .into_iter()
            .filter_map(|name| {
                let word = [&[3][..], &text(name)[1..]].concat();
                Some((answer.windows(word.len()).position(|part| part == word)?, name))
            })
            .collect();
        told.sort_unstable();
        told.into_iter().map(|(_, name)| name).collect()
    }

    fn text(&self) -> Vec<u8> {
        self.ask(&[text("read"), int(0)])
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        assert!(crate::free(self.0));
    }
}

#[test]
fn a_code_editor_takes_its_events_and_the_host_gets_the_rest_in_order() {
    let editor = Editor::open("meta codeEditor = true", 2);
    assert_eq!(editor.send("open", &[text("let a = 1"), flag(true), text("plain")]), [""; 0]);
    assert_eq!(editor.text(), text("let a = 1"));
    assert_eq!(editor.send("insert", &[text("x")]), ["after", "changed", "complete"]);
    assert_eq!(editor.text(), text("xlet a = 1"));
}

#[test]
fn a_text_longer_than_one_string_of_the_page_keeps_every_letter() {
    let editor = Editor::open("meta codeEditor = true", 2);
    let part = "漢 = 1\n".repeat(50_000);
    let parts = 13;
    for index in 1..=parts {
        assert_eq!(editor.send("open", &[text(&part), flag(index == parts), text("plain")]), [""; 0]);
    }
    let changed = |answer: Vec<u8>, values: &[Vec<u8>]| {
        let changed = [&text("changed")[1..], &(values.len() as u32).to_le_bytes(), &values.concat()].concat();
        let start = answer.windows(11).position(|bytes| bytes == &changed[..11]).unwrap();
        assert!(answer[start..].starts_with(&changed));
    };
    changed(editor.answer("insert", &[text("x")]), &[int(0), int(0), text("x"), flag(true)]);
    let pressed = |keys: &[&str]| {
        editor.answer("press", &[int(6), list(&keys.iter().map(|key| text(key)).collect::<Vec<_>>()), flag(false)])
    };
    changed(pressed(&["cmd"]), &[int(0), int(1), text(""), flag(true)]);
    changed(pressed(&["cmd", "shift"]), &[int(0), int(0), text("x"), flag(true)]);
    let length = (part.encode_utf16().count() * parts) as i64;
    let set = |value: &str| editor.answer("set", &[text(value)]);
    changed(set("y"), &[int(0), int(length + 1), text("y"), flag(true)]);
}

#[test]
fn only_a_page_of_the_app_that_says_so_is_a_code_editor() {
    for (meta, access) in [("", 2), ("meta codeEditor = false", 2), ("meta codeEditor = true", 0)] {
        let page = Editor::open(meta, access);
        assert_eq!(page.send("open", &[text("a"), flag(true), text("loom")]), ["opened"], "{meta} {access}");
        assert_eq!(page.send("insert", &[text("x")]), ["edit", "after"], "{meta} {access}");
        assert_eq!(page.text(), text(""));
    }
}
