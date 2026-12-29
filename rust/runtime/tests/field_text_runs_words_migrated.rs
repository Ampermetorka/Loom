#![forbid(unsafe_code)]

use loom_runtime::controls::{
    characters::{Characters, WordMap},
    field::Grapheme,
};
use loom_text_tools::{FieldTextRuns, Position};
use std::borrow::Cow;

struct UnicodeRules;

impl Characters for UnicodeRules {
    fn non_ascii(&self, text: &str) -> Option<Cow<'_, [Grapheme]>> {
        let found: Vec<Grapheme> = loom_strings::characters(text)
            .map(|cluster| {
                let first = cluster.chars().next().unwrap();
                Grapheme {
                    bytes: cluster.len(),
                    letter: first.is_alphabetic(),
                    number: first.is_numeric(),
                    decimal: first.to_digit(10).map(|d| d as u8),
                    newline: matches!(
                        first,
                        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
                    ),
                    whitespace: first.is_whitespace(),
                }
            })
            .collect();
        Some(Cow::Owned(found))
    }
}

#[test]
fn field_text_run_words_match_backwards_word_stops_of_text_edit() {
    let text = "  don't stop, v2.0 👍 я_1\nта же";
    let made = &FieldTextRuns::new(text, &[0], |_, _| false);
    let mut words = WordMap::default();
    words.update(&UnicodeRules, text).unwrap();
    let mut stops = Vec::new();
    let mut at = text.encode_utf16().count();
    while at > 0 {
        at = words.move_word(at, false);
        stops.insert(0, at);
    }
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
    let non_zero_stops: Vec<usize> = stops.into_iter().filter(|&s| s > 0).collect();
    assert_eq!(starts, non_zero_stops);
    assert_eq!(starts, [2, 8, 14, 19, 22, 26, 29]);
}
