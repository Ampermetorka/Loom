use super::*;
use crate::controls::{
    caret_places::{CaretPlaces, Letter},
    characters::Characters,
    field::Grapheme,
};
use std::borrow::Cow;

const END: u16 = 119;
const LEFT: u16 = 123;
const RIGHT: u16 = 124;
const UP: u16 = 126;
const BACKSPACE: u16 = 51;
const DELETE: u16 = 117;

struct Dictionary(&'static [&'static str]);

impl Characters for Dictionary {
    fn non_ascii(&self, text: &str) -> Option<Cow<'_, [Grapheme]>> {
        let graphemes = loom_strings::characters(text).map(|cluster| {
            let first = cluster.chars().next().unwrap_or(' ');
            Grapheme {
                bytes: cluster.len(),
                letter: first.is_alphabetic(),
                number: first.is_numeric(),
                decimal: None,
                newline: matches!(first, '\r' | '\n'),
                whitespace: first.is_whitespace(),
            }
        });
        Some(graphemes.collect())
    }

    fn dictionary_breaks(&self, run: &str) -> Cow<'_, [usize]> {
        let text = self.0.concat();
        let Some(start) = text.find(run) else {
            return Cow::Borrowed(&[]);
        };
        let mut at = 0;
        let cuts = self.0.iter().filter_map(|word| {
            at += word.len();
            (at > start && at < start + run.len()).then(|| run[..at - start].encode_utf16().count())
        });
        Cow::Owned(cuts.collect())
    }
}

fn press(
    field: &mut Typing,
    rules: &impl Characters,
    rows: &Rows,
    system: System,
    code: u16,
    flags: u32,
) {
    field
        .apply(
            rules,
            rows,
            system,
            Typed::Key {
                code,
                letter: None,
                flags,
            },
        )
        .unwrap();
}

fn one_line(length: usize) -> Rows {
    let letters: Vec<_> = (0..length)
        .map(|start| Letter {
            start,
            end: start + 1,
            leading: start as f64 * 10.,
            trailing: (start + 1) as f64 * 10.,
            rtl: false,
        })
        .collect();
    let row = Row {
        units: 0..length,
        y: 0.,
        height: 16.,
        band: None,
        right_to_left: false,
        places: CaretPlaces::new(&letters, false, false),
    };
    Rows {
        rows: vec![row],
        area: Frame {
            x: 0.,
            y: 0.,
            width: 300.,
            height: 16.,
        },
    }
}

fn click(field: &mut Typing, rules: &impl Characters, offset: usize, clicks: i64) {
    field
        .apply(
            rules,
            &Rows::default(),
            System::Linux,
            Typed::Caret { offset, clicks },
        )
        .unwrap();
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

#[test]
fn a_drag_after_a_double_click_takes_whole_words_and_the_caret_follows_the_pointer() {
    let rules = Dictionary(&[]);
    let mut field = Typing::new(InstanceId(1), "one two three four", false, 0, System::Linux);
    field.drag.press(None, true, 1.);
    click(&mut field, &rules, 5, 2);
    for (offset, selected, caret) in [
        (5, "two", 7),
        (9, "two three", 13),
        (6, "two", 7),
        (1, "one two", 0),
        (17, "two three four", 18),
    ] {
        field
            .apply(
                &rules,
                &Rows::default(),
                System::Linux,
                Typed::Reach(offset),
            )
            .unwrap();
        assert_eq!(
            (field.editor.edit.selected(), field.editor.edit.caret()),
            (selected, caret)
        );
    }
    field.drag.release();
    assert_eq!(field.editor.edit.selected(), "two three four");
}

#[test]
fn a_triple_click_takes_all_of_one_line_and_of_a_password() {
    for (text, multiline, secure) in [
        ("one two three", false, false),
        ("one\ntwo", false, false),
        ("one two three", false, true),
        ("one\ntwo", true, true),
    ] {
        let mut field = Typing::field(InstanceId(1), text, multiline, 0, System::Linux, secure);
        for clicks in 1..=3 {
            click(&mut field, &Dictionary(&[]), 1, clicks);
        }
        assert_eq!(
            field.editor.edit.selection(),
            0..field.editor.edit.length(),
            "{text:?} {secure}"
        );
    }
}

#[test]
fn a_password_does_not_show_its_words() {
    let rules = Dictionary(&[]);
    let rows = Rows::default();
    let mut field = Typing::field(
        InstanceId(1),
        "correct horse",
        false,
        0,
        System::Linux,
        true,
    );
    click(&mut field, &rules, 3, 1);
    click(&mut field, &rules, 3, 2);
    assert_eq!(field.editor.edit.selected(), "correct horse");
    press(&mut field, &rules, &rows, System::Linux, END, 0);
    assert_eq!(field.editor.edit.caret(), 13);
    press(&mut field, &rules, &rows, System::Linux, LEFT, COMMAND);
    assert_eq!(field.editor.edit.caret(), 0);
    press(&mut field, &rules, &rows, System::Linux, RIGHT, COMMAND);
    assert_eq!(field.editor.edit.caret(), 13);
    press(&mut field, &rules, &rows, System::Linux, BACKSPACE, COMMAND);
    assert_eq!(field.editor.edit.text(), "");
}

#[test]
fn the_last_word_without_spaces_is_selected_and_deleted() {
    for (words, prefix) in [
        (&["今天"][..], ""),
        (&["我们", "周末", "去", "公园", "散步"], "我们周末去公园"),
        (&["漢字", "を", "読む"], "漢字を"),
    ] {
        let (rules, text) = (Dictionary(words), words.concat());
        let rows = one_line(units(&text));
        let mut field = Typing::new(InstanceId(1), &text, false, 0, System::Linux);
        press(&mut field, &rules, &rows, System::Linux, END, 0);
        press(
            &mut field,
            &rules,
            &rows,
            System::Linux,
            LEFT,
            COMMAND | SHIFT,
        );
        assert_eq!(
            field.editor.edit.selected(),
            words[words.len() - 1],
            "{text}"
        );
        press(&mut field, &rules, &rows, System::Linux, LEFT, 0);
        press(&mut field, &rules, &rows, System::Linux, DELETE, COMMAND);
        assert_eq!(field.editor.edit.text(), prefix);
    }
}

#[test]
fn words_of_a_language_without_spaces_are_taken_one_by_one() {
    let lists: [&[&str]; 6] = [
        &["เรา", "ไป", "เที่ยว", "ทะเล", "กัน", "ไหม"],
        &["今天", "很好"],
        &["カタカナ", "と", "東京"],
        &["iPhone", "手机", "15"],
        &["漢字", "를"],
        &["example.com", "今"],
    ];
    for words in lists {
        let (rules, rows) = (Dictionary(words), Rows::default());
        let joined = words.concat();
        let text = format!("go {joined}, ok");
        let stops: Vec<_> = (1..=words.len())
            .map(|count| 3 + units(&words[..count].concat()))
            .collect();
        let mut field = Typing::new(InstanceId(1), &text, false, 0, System::Linux);
        field.editor.edit.select(3, 3);
        for &stop in &stops {
            press(&mut field, &rules, &rows, System::Linux, RIGHT, COMMAND);
            assert_eq!(field.editor.edit.caret(), stop, "{text}");
        }
        for &stop in stops[..stops.len() - 1].iter().rev().chain(&[3, 0]) {
            press(&mut field, &rules, &rows, System::Linux, LEFT, COMMAND);
            assert_eq!(field.editor.edit.caret(), stop, "{text}");
        }
        for (word, &stop) in words.iter().zip(&stops) {
            click(&mut field, &rules, stop - 1, 1);
            click(&mut field, &rules, stop - 1, 2);
            assert_eq!(field.editor.edit.selected(), *word, "{text}");
        }
        let last = stops[stops.len() - 1];
        field.editor.edit.select(last, last);
        press(&mut field, &rules, &rows, System::Linux, BACKSPACE, COMMAND);
        assert_eq!(
            field.editor.edit.text(),
            format!("go {}, ok", words[..words.len() - 1].concat())
        );
    }
}

#[test]
fn command_right_stays_at_the_end_of_a_wrapped_line() {
    let rows = [0..30, 30..60, 60..80]
        .into_iter()
        .zip(0..)
        .map(|(units, line)| {
            let letters: Vec<_> = units
                .clone()
                .zip(0..)
                .map(|(start, column)| {
                    let leading = f64::from(column) * 10.;
                    Letter {
                        start,
                        end: start + 1,
                        leading,
                        trailing: leading + 10.,
                        rtl: false,
                    }
                })
                .collect();
            Row {
                units,
                y: f64::from(line) * 16.,
                height: 16.,
                band: None,
                right_to_left: false,
                places: CaretPlaces::new(&letters, false, false),
            }
        })
        .collect();
    let rows = Rows {
        rows,
        area: Frame {
            x: 0.,
            y: 0.,
            width: 300.,
            height: 64.,
        },
    };
    let (rules, text) = (Dictionary(&[]), "é".repeat(80));
    let mut field = Typing::new(InstanceId(1), &text, true, 0, System::Mac);
    press(&mut field, &rules, &rows, System::Mac, UP, COMMAND);
    press(&mut field, &rules, &rows, System::Mac, END, 0);
    let end = field.editor.edit.caret();
    assert!(end > 0 && end < 80);
    let place = |field: &Typing| {
        rows.place(super::Caret {
            index: field.editor.edit.caret(),
            upstream: field.editor.edit.upstream,
        })
    };
    let shown = place(&field);
    press(&mut field, &rules, &rows, System::Mac, UP, COMMAND);
    press(&mut field, &rules, &rows, System::Mac, RIGHT, COMMAND);
    assert_eq!((field.editor.edit.caret(), place(&field)), (end, shown));
    press(&mut field, &rules, &rows, System::Mac, BACKSPACE, COMMAND);
    assert_eq!(field.editor.edit.text(), "é".repeat(80 - end));
}
