use loom_strings::capitalized;
use std::borrow::Cow;

#[test]
fn words_start_with_a_capital_as_in_swift() {
    for (text, expected) in [
        ("привет МИР", "Привет Мир"),
        ("it's o’clock l·l", "It's O’clock L·L"),
        ("snake_case-key 3d a1b", "Snake_Case-Key 3D A1B"),
        ("a.b:c;d a\u{ad}b a\u{200d}b", "A.B:C;D A\u{ad}b A\u{200d}b"),
        ("ǆǆ ǅ Ǆǆ", "ǅǆ ǅ Ǆǆ"),
        ("ßß ﬁﬁ ŉ ΐ", "Ssß Fiﬁ ʼN \u{399}\u{308}\u{301}"),
        ("ᾳ ὀδυσσεύς ΣΑΣ", "ᾼ Ὀδυσσεύς Σασ"),
        ("თბილისი ᲗᲑ", "თბილისი Თბ"),
        ("aªb aⅷb ⓐb aʰb a˂b", "AªB AⅷB ⓐB Aʰb A˂b"),
        ("e\u{301}É 日a अa", "E\u{301}é 日A अA"),
        ("ɷB ĸB a\u{1ae0}b", "ɷb ĸb A\u{1ae0}b"),
        ("i\u{307}İ", "I\u{307}i\u{307}"),
        ("2nd place, camelCase rock'n'roll", "2Nd Place, Camelcase Rock'n'roll"),
        ("ǆemal ﬁsh x·y שלום world", "ǅemal Fish X·Y שלום World"),
    ] {
        assert_eq!(capitalized(text), expected, "{text:?}");
    }
}

#[test]
fn a_text_that_stays_is_not_copied() {
    for text in ["", "Привет, Мир!", "日本語 123", "It's", "თბილისი", "ĸ ɷ"] {
        assert!(matches!(capitalized(text), Cow::Borrowed(same) if same == text));
    }
}

#[test]
fn every_letter_begins_and_ends_words_as_foundation_recorded() {
    for line in include_str!("capitals.txt").lines() {
        let fields: Vec<_> = line.split(' ').collect();
        let bound = |at: usize| u32::from_str_radix(fields[at], 16).unwrap();
        for letter in (bound(0)..=bound(1)).filter_map(char::from_u32) {
            let (shown, end) = match fields[2] {
                "inside" => (letter.to_string(), 'a'),
                "between" => (letter.to_string(), 'A'),
                _ => (letter.to_lowercase().collect(), 'a'),
            };
            assert_eq!(capitalized(&format!("a{letter}a")), format!("A{shown}{end}"), "{:X}", u32::from(letter));
        }
    }
}
