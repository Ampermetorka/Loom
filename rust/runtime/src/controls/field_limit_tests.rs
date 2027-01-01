use super::field::{EditKind, FieldEditor, FieldInput, tests::FixtureCharacters};

fn field(text: &str, limit: usize) -> FieldEditor {
    let mut field = FieldEditor::new(text, false, limit, 1);
    field.edit.select(usize::MAX, usize::MAX);
    field
}

fn put(field: &mut FieldEditor, text: &str) {
    field.edit.replace(&FixtureCharacters, text, EditKind::Typing).unwrap();
}

fn pasted(before: &str, at: usize, limit: usize, text: &str) -> (String, usize, usize) {
    let mut field = field(before, limit);
    field.edit.select(at, at);
    put(&mut field, text);
    (field.edit.text().into(), field.edit.anchor(), field.edit.caret())
}

#[test]
fn the_end_of_the_text_goes_and_not_what_was_typed() {
    for (before, at, limit, text, after, caret) in [
        ("abcd", 1, 4, "X", "aXbc", 2),
        ("abcd", 4, 4, "X", "abcd", 4),
        ("ab", 1, 4, "123456", "a123", 4),
        ("тир", 0, 4, "ри", "рити", 2),
        ("", 0, 3, "тирит", "тир", 3),
    ] {
        assert_eq!(pasted(before, at, limit, text), (after.into(), caret, caret), "{before} {text}");
    }
}

#[test]
fn the_count_is_utf16_units_and_a_cluster_stays_whole() {
    for (limit, text, after) in [
        (2, "ab\u{301}", "a"),
        (3, "ab\u{301}", "ab\u{301}"),
        (10, "👨‍👩‍👧‍👦", ""),
        (11, "👨‍👩‍👧‍👦", "👨‍👩‍👧‍👦"),
        (4, "a🇩🇪", "a"),
        (5, "a🇩🇪", "a🇩🇪"),
        (3, "ab😀", "ab"),
        (4, "ab😀c", "ab😀"),
        (1, "😀", ""),
        (0, "👩‍👩‍👧👍🏽e\u{301}", "👩‍👩‍👧👍🏽e\u{301}"),
    ] {
        assert_eq!(pasted("", 0, limit, text).0, after, "{limit} {text}");
    }
}

#[test]
fn a_caret_behind_the_cut_comes_to_the_end() {
    assert_eq!(pasted("abc", 3, 4, "😀x"), ("abc".into(), 3, 3));
    assert_eq!(pasted("abc", 1, 4, "😀"), ("a😀b".into(), 3, 3));
}

#[test]
fn composing_text_waits_and_the_commit_cuts_the_end() {
    let mut field = field("abcd", 4);
    field.edit.select(1, 1);
    for text in ["zh", "zhong"] {
        field.event(&FixtureCharacters, Some(1), FieldInput::Compose { text, cursor: 1 }).unwrap();
        assert_eq!(field.edit.text(), format!("a{text}bcd"));
    }
    field.event(&FixtureCharacters, Some(1), FieldInput::Commit { text: "中国", cursor: 1 }).unwrap();
    assert_eq!((field.edit.text(), field.edit.caret()), ("a中国b", 3));
    field.edit.undo();
    assert_eq!(field.edit.text(), "abcd");
}

#[test]
fn composing_past_the_end_of_a_full_field_is_cut_on_commit_and_the_caret_stays_inside() {
    let mut field = field("abcd", 4);
    field.event(&FixtureCharacters, Some(1), FieldInput::Compose { text: "zz", cursor: 1 }).unwrap();
    assert_eq!((field.edit.text(), field.edit.marked()), ("abcdzz", Some(4..6)));
    field.event(&FixtureCharacters, Some(1), FieldInput::Commit { text: "中国", cursor: 1 }).unwrap();
    assert_eq!((field.edit.text(), field.edit.caret(), field.edit.marked(), field.edit.undo_depth()), ("abcd", 4, None, 0));
}

#[test]
fn a_finished_composition_is_cut_the_same_way() {
    let mut field = field("ab", 3);
    field.edit.select(1, 1);
    field.edit.mark("xyz", None);
    field.edit.unmark(&FixtureCharacters).unwrap();
    assert_eq!((field.edit.text(), field.edit.caret(), field.edit.marked()), ("axy", 3, None));
}

#[test]
fn undo_brings_back_the_text_before_a_cut() {
    let mut field = field("abcd", 4);
    field.edit.select(1, 1);
    put(&mut field, "XY");
    assert_eq!(field.edit.text(), "aXYb");
    field.edit.undo();
    assert_eq!((field.edit.text(), field.edit.caret()), ("abcd", 1));
    field.edit.redo();
    assert_eq!(field.edit.text(), "aXYb");
}

#[test]
fn nothing_typed_at_the_end_of_a_full_field_is_no_undo_step() {
    let mut field = field("abcd", 4);
    put(&mut field, "e");
    assert_eq!((field.edit.text(), field.edit.undo_depth()), ("abcd", 0));
}

#[test]
fn a_secret_field_cuts_by_the_same_rule() {
    let mut field = field("", 4);
    field.edit.follow_limit(4, "secretly longer", true);
    put(&mut field, "pa😀ss");
    assert_eq!(field.edit.text(), "pa😀");
}

#[test]
fn a_longer_document_stays_and_cannot_grow() {
    let mut field = field("😀😀😀", 3);
    field.edit.follow_limit(3, "😀😀😀", false);
    put(&mut field, "x");
    assert_eq!(field.edit.text(), "😀😀😀");
    field.edit.select(0, 0);
    put(&mut field, "ab");
    assert_eq!(field.edit.text(), "ab😀😀");
}
