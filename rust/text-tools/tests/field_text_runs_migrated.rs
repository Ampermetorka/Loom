#![forbid(unsafe_code)]

use loom_text_tools::{FieldTextRuns, Position};

const LONGEST_RUN: usize = u8::MAX as usize;

fn texts<'a>(made: &FieldTextRuns, text: &'a str) -> Vec<&'a str> {
    made.runs().map(|run| &text[run.bytes]).collect()
}

fn check_round_trip(made: &FieldTextRuns, text: &str) {
    assert_eq!(texts(made, text).concat(), text);
    for run in made.runs() {
        let total: usize = run.characters.iter().map(|&n| usize::from(n)).sum();
        assert_eq!(total, run.bytes.len());
        assert!(run.characters.len() <= LONGEST_RUN);
    }
    let mut byte = 0;
    let mut utf16 = 0;
    for cluster in loom_strings::characters(text) {
        assert_eq!(
            made.offset(made.position(utf16, None)).map(|(offset, _)| offset),
            Some(utf16)
        );
        byte += cluster.len();
        utf16 += cluster.encode_utf16().count();
    }
    assert_eq!(byte, text.len());
    assert_eq!(
        made.offset(made.position(utf16, None)).map(|(offset, _)| offset),
        Some(utf16)
    );
}

#[test]
fn an_empty_field_has_one_empty_run() {
    let made = FieldTextRuns::new("", &[0], |_, _| false);
    assert_eq!(
        made.runs().map(|run| run.characters).collect::<Vec<_>>(),
        vec![&[][..]]
    );
    assert_eq!(made.position(0, None), Position { run: 0, character: 0 });
    assert_eq!(
        made.offset(Position { run: 0, character: 0 }).map(|(offset, _)| offset),
        Some(0)
    );
}

#[test]
fn characters_are_what_the_caret_steps_over() {
    let text = "e\u{301}a 👨‍👩‍👧🇺🇦я";
    let made = FieldTextRuns::new(text, &[0], |_, _| false);
    assert_eq!(
        made.runs().map(|run| run.characters).collect::<Vec<_>>(),
        vec![&[3, 1, 1, 18, 8, 2][..]]
    );
    check_round_trip(&made, text);
    assert_eq!(made.position(1, None), Position { run: 0, character: 0 });
    assert_eq!(made.position(7, None), Position { run: 0, character: 3 });
}

#[test]
fn words_begin_at_expected_utf16_offsets() {
    let text = "  don't stop, v2.0 👍 я_1\nта же";
    let made = &FieldTextRuns::new(text, &[0], |_, _| false);
    let starts: Vec<usize> = made
        .runs()
        .enumerate()
        .flat_map(|(index, run)| {
            run.words.iter().filter_map(move |&word| {
                made.offset(Position {
                    run: index,
                    character: usize::from(word),
                })
                .map(|(offset, _)| offset)
            })
        })
        .collect();
    assert_eq!(starts, [2, 8, 14, 19, 22, 26, 29]);
}

#[test]
fn a_break_ends_its_run_and_the_caret_before_it_stays_on_its_line() {
    let text = "ab\n\ncd\r\n";
    let made = FieldTextRuns::new(text, &[0, 3, 4, 8], |_, _| false);
    assert_eq!(texts(&made, text), ["ab\n", "\n", "cd\r\n", ""]);
    assert_eq!(made.runs().map(|run| run.line).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_eq!(
        made.runs().map(|run| run.characters).collect::<Vec<_>>(),
        vec![&[1, 1, 1][..], &[1][..], &[1, 1, 2][..], &[][..]]
    );
    assert_eq!(made.position(2, None), Position { run: 0, character: 2 });
    assert_eq!(made.position(3, Some(0)), Position { run: 1, character: 0 });
    assert_eq!(made.position(8, None), Position { run: 3, character: 0 });
    check_round_trip(&made, text);
}

#[test]
fn hard_breaks_keep_the_spoken_caret_out_of_the_previous_run() {
    for mark in ["\r", "\n", "\r\n", "\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}"] {
        let text = format!("א{mark}");
        let end = text.encode_utf16().count();
        let made = FieldTextRuns::new(&text, &[0, text.len()], |_, bytes| bytes.start == 0);
        assert_eq!(texts(&made, &text), [text.as_str(), ""], "{mark:?}");
        let first = made.run(0).unwrap();
        assert!(first.ends_with_break && first.is_backwards);
        assert_eq!(made.position(end, Some(0)), Position { run: 1, character: 0 });
        check_round_trip(&made, &text);

        let unseen = FieldTextRuns::new(&text, &[0], |_, _| false);
        assert_eq!(texts(&unseen, &text), [text.as_str(), ""]);
    }
}

#[test]
fn a_break_that_the_layout_does_not_show_still_ends_a_run() {
    let made = FieldTextRuns::new("ab\ncd\n", &[0], |_, _| false);
    assert_eq!(texts(&made, "ab\ncd\n"), ["ab\n", "cd\n", ""]);
    assert_eq!(made.runs().map(|run| run.line).collect::<Vec<_>>(), [0, 0, 0]);
    assert!(!made.runs().any(|run| run.joins_previous));
}

#[test]
fn the_caret_at_a_wrap_stands_on_the_line_it_was_placed_on() {
    let made = FieldTextRuns::new("one two", &[0, 4], |_, _| false);
    assert_eq!(made.position(4, None), Position { run: 1, character: 0 });
    assert_eq!(made.position(4, Some(1)), Position { run: 1, character: 0 });
    assert_eq!(made.position(4, Some(0)), Position { run: 0, character: 4 });
    assert_eq!(
        made.offset(Position { run: 0, character: 4 }).map(|(_, line)| line),
        Some(0)
    );
    assert_eq!(made.position(2, Some(1)), Position { run: 0, character: 2 });
}

#[test]
fn a_long_line_is_split_into_joined_runs() {
    let text = "word ".repeat(120);
    let made = FieldTextRuns::new(&text, &[0], |_, _| false);
    assert_eq!(
        made.runs().map(|run| run.characters.len()).collect::<Vec<_>>(),
        [255, 255, 90]
    );
    assert_eq!(
        made.runs().map(|run| run.joins_previous).collect::<Vec<_>>(),
        [false, true, true]
    );
    let word_count: usize = made.runs().map(|run| run.words.len()).sum();
    assert_eq!(word_count, 120);
    assert_eq!(made.run(1).unwrap().words.first().copied(), Some(0));
    check_round_trip(&made, &text);
}

#[test]
fn a_word_cut_by_the_limit_does_not_begin_again() {
    let text = "a".repeat(300);
    let made = FieldTextRuns::new(&text, &[0], |_, _| false);
    assert_eq!(
        made.runs().map(|run| run.words).collect::<Vec<_>>(),
        vec![&[0][..], &[][..]]
    );
}

#[test]
fn a_character_over_255_bytes_is_divided_between_its_scalars() {
    let text = format!("a{}b", "\u{301}".repeat(200));
    assert_eq!(loom_strings::characters(&text).count(), 2);
    let made = FieldTextRuns::new(&text, &[0], |_, _| false);
    assert_eq!(
        made.runs().map(|run| run.characters).collect::<Vec<_>>(),
        vec![&[255, 146, 1][..]]
    );
    assert_eq!(
        made.runs().map(|run| run.words).collect::<Vec<_>>(),
        vec![&[0][..]]
    );
    check_round_trip(&made, &text);
}

#[test]
fn a_run_has_one_direction_and_the_break_follows_the_text_before_it() {
    let text = "ab שלום 12\ncd";
    let bytes = text.as_bytes();
    let made = FieldTextRuns::new(text, &[0, 15], |_, range| bytes[range.start] == 0xd7);
    assert_eq!(texts(&made, text), ["ab ", "שלום", " 12\n", "cd"]);
    assert_eq!(
        made.runs().map(|run| run.is_backwards).collect::<Vec<_>>(),
        [false, true, false, false]
    );
    assert_eq!(
        made.runs().map(|run| run.joins_previous).collect::<Vec<_>>(),
        [false, true, true, false]
    );
    let hebrew = FieldTextRuns::new("של\n", &[0, 5], |_, _| true);
    assert_eq!(
        hebrew.runs().map(|run| run.is_backwards).collect::<Vec<_>>(),
        [true, false]
    );
    check_round_trip(&made, text);
}

#[test]
fn a_position_of_another_text_is_refused_or_stays_in_its_run() {
    let made = FieldTextRuns::new("ab", &[0], |_, _| false);
    assert_eq!(made.offset(Position { run: 1, character: 0 }), None);
    assert_eq!(
        made.offset(Position { run: 0, character: 9 }).map(|(offset, _)| offset),
        Some(2)
    );
    assert_eq!(
        made.offset(Position { run: 0, character: 0 }).map(|(offset, _)| offset),
        Some(0)
    );
    assert_eq!(made.position(9, None), Position { run: 0, character: 2 });
}
