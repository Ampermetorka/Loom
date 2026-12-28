use loom_strings::{has_emoji_style, is_emoji};

#[test]
fn a_picture_is_an_emoji_and_a_sign_is_not() {
    for text in ["😀", "👍🏽", "🇷🇺", "❤️", "👨‍👩‍👧", "©️", "1️⃣", "#️⃣", "*️⃣", "1\u{20e3}", "ℹ️", "🅰️"]
    {
        assert!(is_emoji(text), "{text}");
    }
    for text in ["", "a", "7", "#", ",", " ", "\u{301}", "©", "❤", "1", "*", "1\u{fe0f}", "a\u{20e3}", "ℹ", "🅰", "字"]
    {
        assert!(!is_emoji(text), "{text}");
    }
}

#[test]
fn a_letter_with_a_skin_tone_keeps_its_own_style() {
    for text in ["1️⃣", "9\u{20e3}", "#️⃣", "*️⃣", "ℹ️", "Ⓜ️", "🅿️", "❤️"] {
        assert!(has_emoji_style(text), "{text}");
    }
    for text in ["", "1", "12", "a🏽", "я🏽", "1🏽", "a\u{fe0f}", "字\u{fe0f}", "é", "😀"] {
        assert!(!has_emoji_style(text), "{text}");
    }
}

#[test]
fn every_scalar_has_the_flags_of_the_recorded_ranges() {
    let mut flags = vec![0u8; char::MAX as usize + 1];
    for line in include_str!("../unicode/emoji-properties.tsv").lines() {
        let fields: Vec<usize> = line.split_whitespace().map(|field| field.parse().unwrap()).collect();
        flags[fields[0]..=fields[1]].fill(fields[2] as u8);
    }
    for letter in char::MIN..=char::MAX {
        assert_eq!(loom_strings::emoji_properties(letter), flags[letter as usize], "{letter:?}");
    }
}
