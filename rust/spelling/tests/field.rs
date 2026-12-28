use loom_spelling::{Edited, FieldSpelling};
use std::{ops::Range, time::Duration};

fn range(text: &str) -> Range<usize> {
    let (start, end) = text.split_once('-').unwrap();
    start.parse().unwrap()..end.parse().unwrap()
}

#[test]
fn the_marks_of_a_field_are_those_of_swift_after_any_edits() {
    let field = || FieldSpelling::with_longest_turn(Duration::MAX);
    let mut spelling = field();
    for line in include_str!("fixtures/field.txt").lines() {
        if line == "field" {
            spelling = field();
            continue;
        }
        let [text, selection, seen, revision, flags, marks] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let letters: Vec<_> = text.encode_utf16().collect();
        let [is_typing, is_composing, is_left, is_pending, waits] = flags.chars().map(|flag| flag == '1').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let edit = Edited { letters: &letters, selection: range(selection), is_typing, is_composing, is_left };
        let revision = revision.parse().unwrap();
        spelling.update(edit, revision, range(seen), |word, found| {
            if (word.range.len() + revision) % 3 == 1 {
                found.push(word.range.clone());
            }
        });
        assert_eq!(spelling.marks(), marks.split_terminator(' ').map(range).collect::<Vec<_>>(), "{line}");
        assert_eq!([spelling.is_pending(), spelling.waits_in(0..10)], [is_pending, waits], "{line}");
    }
}

#[test]
fn the_first_mark_still_wins_on_shared_edges_and_nested_ranges() {
    let letters: Vec<_> = "example".encode_utf16().collect();
    for ranges in [[0..2, 2..4, 6..7], [0..7, 1..3, 5..6]] {
        let mut field = FieldSpelling::default();
        let edit = Edited { letters: &letters, selection: 0..0, is_typing: false, is_composing: false, is_left: true };
        field.update(edit, 1, 0..letters.len(), |_, found| found.extend_from_slice(&ranges));
        assert_eq!(field.marks(), ranges);
        for at in 0..=8 {
            assert_eq!(field.mark_at(at), ranges.iter().find(|r| r.start <= at && at <= r.end).cloned());
        }
    }
}
