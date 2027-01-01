use loom_spelling::{Script, finished, surroundings, words};

fn shown(text: &str) -> Vec<String> {
    let letters: Vec<u16> = text.encode_utf16().collect();
    words(&letters, 0..letters.len())
        .into_iter()
        .map(|word| String::from_utf16(&letters[word.range]).unwrap())
        .collect()
}

fn texts(text: &str) -> Vec<String> {
    let letters: Vec<u16> = text.encode_utf16().collect();
    words(&letters, 0..letters.len())
        .into_iter()
        .map(|word| String::from_utf16_lossy(&word.letters))
        .collect()
}

fn finished_text(text: &str) -> Option<String> {
    let letters: Vec<u16> = text.encode_utf16().collect();
    finished(&letters).map(|done| {
        let prefix = if done.starts_sentence { "^" } else { "" };
        format!("{prefix}{}", String::from_utf16_lossy(&done.word.letters))
    })
}

fn places(text: &str) -> Vec<usize> {
    let letters: Vec<u16> = text.encode_utf16().collect();
    words(&letters, 0..letters.len())
        .into_iter()
        .flat_map(|word| [word.range.start, word.range.end])
        .collect()
}

#[test]
fn words_keep_their_places_in_the_text() {
    let cases: [(&str, &[usize]); 8] = [
        ("", &[]),
        (" ", &[]),
        ("a", &[]),
        ("hello, wrold", &[0, 5, 7, 12]),
        ("👍🏽 привет", &[5, 11]),
        ("машина-лапма и т.д. «кавычки»", &[0, 12, 21, 28]),
        ("me@example.com ~/one and/or", &[21, 24, 25, 27]),
        (
            "caf\u{65}\u{301} мо\u{438}\u{306} שלום",
            &[0, 5, 6, 10, 11, 15],
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(places(text), expected, "{text}");
    }
    let long = "one два ".repeat(20_000);
    let expected = (0..20_000)
        .flat_map(|index| [index * 8, index * 8 + 3, index * 8 + 4, index * 8 + 7])
        .collect::<Vec<usize>>();
    assert_eq!(places(&long), expected);
}

#[test]
fn every_letter_of_the_first_plane_keeps_its_kind() {
    let text = (0..=0xFFFF)
        .filter_map(char::from_u32)
        .map(|letter| format!("ab{letter}ab ab.{letter}ab"))
        .collect::<Vec<_>>();
    let found = places(&text.join(" "));
    let hash = found
        .iter()
        .fold(0xCBF2_9CE4_8422_2325_u64, |hash, &place| {
            (hash ^ place as u64).wrapping_mul(0x100_0000_01B3)
        });
    assert_eq!(
        (text.len(), found.len(), hash),
        (63_488, 110_222, 839_593_573_990_874_729)
    );
}

#[test]
fn words_are_whole_and_of_one_script() {
    assert_eq!(shown("hello, (wrold)"), ["hello", "wrold"]);
    assert_eq!(shown("don't «кавычки» שלום"), ["don't", "кавычки", "שלום"]);
    assert_eq!(shown("mиx a b2 NASA IMPORTANT"), ["IMPORTANT"]);
}

#[test]
fn addresses_and_long_runs_are_passed_over() {
    assert_eq!(shown("me@example.com ~/one a//b #tag example.com"), [""; 0]);
    assert_eq!(shown("and/or End.Start"), ["and", "or", "End", "Start"]);
    assert_eq!(shown(&"a".repeat(256)).len(), 1);
    assert_eq!(shown(&"a".repeat(257)).len(), 0);
}

#[test]
fn a_word_with_hyphens_keeps_its_parts() {
    let letters: Vec<u16> = "- машина-лапма".encode_utf16().collect();
    let words = words(&letters, 0..usize::MAX);
    assert_eq!((words.len(), words[0].script), (1, Script::Cyrillic));
    let parts: Vec<_> = words[0]
        .parts
        .iter()
        .map(|part| part.range.clone())
        .collect();
    assert_eq!((words[0].range.clone(), parts), (2..14, vec![2..8, 9..14]));
}

#[test]
fn invisible_hyphens_and_combining_marks_are_normalized() {
    assert_eq!(
        texts("hel\u{AD}lo кто\u{2011}то по\u{2011}русски"),
        ["hello", "кто-то", "по-русски"]
    );
    assert_eq!(texts("hello caf\u{65}\u{301}"), ["hello", "café"]);
    let letters: Vec<u16> = "мо\u{438}\u{306} дом".encode_utf16().collect();
    let found = words(&letters, 0..letters.len());
    assert_eq!(
        found
            .iter()
            .map(|word| String::from_utf16_lossy(&word.letters))
            .collect::<Vec<_>>(),
        ["мой", "дом"]
    );
    assert_eq!(
        found
            .iter()
            .map(|word| word.range.clone())
            .collect::<Vec<_>>(),
        [0..4, 5..8]
    );
    assert_eq!(texts("e\u{302}\u{301}a"), ["ếa"]);
    let emoji: Vec<u16> = "👍🏽 привет".encode_utf16().collect();
    assert_eq!(
        words(&emoji, 0..emoji.len())
            .into_iter()
            .map(|word| word.range)
            .collect::<Vec<_>>(),
        [5..11]
    );
}

#[test]
fn surroundings_reach_word_boundaries_up_to_run_limit() {
    let letters: Vec<u16> = "one two-three, @four five".encode_utf16().collect();
    assert_eq!(surroundings(&letters, 6..6), 4..14);
    assert_eq!(surroundings(&letters, 3..4), 0..14);
    assert_eq!(surroundings(&letters, 90..99), 21..25);
    assert_eq!(
        words(&letters, 4..20)
            .into_iter()
            .map(|word| word.range)
            .collect::<Vec<_>>(),
        [4..13]
    );
    let long = vec![0x61; 10_000];
    assert_eq!(surroundings(&long, 5_000..5_000), 4_743..5_257);
}

#[test]
fn a_word_is_finished_by_the_first_space_after_it() {
    let inputs = [
        "teh",
        "teh ",
        "teh  ",
        "one teh ",
        "one teh\n",
        "One. Teh ",
        "one (teh), ",
        "one \"teh.\" ",
        "said: «teh» ",
    ];
    let expected = [
        None,
        Some("^teh"),
        None,
        Some("teh"),
        Some("teh"),
        Some("^Teh"),
        Some("teh"),
        Some("teh"),
        Some("teh"),
    ];
    for (input, want) in inputs.into_iter().zip(expected) {
        assert_eq!(finished_text(input).as_deref(), want, "{input}");
    }
    assert_eq!(finished_text("Fine!\u{201D} Teh ").as_deref(), Some("^Teh"));
    assert_eq!(finished_text("привет мри\u{A0}").as_deref(), Some("мри"));
}

#[test]
fn sentence_marks_finish_a_word_and_start_the_next_sentence() {
    for mark in ['؟', '۔', '।', '॥', '。', '！', '．', '？'] {
        assert_eq!(
            finished_text(&format!("one teh{mark} ")).as_deref(),
            Some("teh")
        );
        assert_eq!(
            finished_text(&format!("One{mark} Teh ")).as_deref(),
            Some("^Teh")
        );
    }
}

#[test]
fn inverted_marks_may_stand_before_a_finished_word() {
    for (input, want) in [
        ("¿teh ", "^teh"),
        ("¡teh! ", "^teh"),
        ("One. ¿Teh ", "^Teh"),
        ("One, ¿teh? ", "teh"),
        ("«¡teh!» ", "^teh"),
        ("(¿teh?) ", "^teh"),
        ("¡¿teh?! ", "^teh"),
    ] {
        assert_eq!(finished_text(input).as_deref(), Some(want), "{input}");
    }
    for input in ["teh¿ ", "teh¡ ", "¿@teh ", "¿teh.com? "] {
        assert_eq!(finished_text(input), None, "{input}");
    }
}

#[test]
fn commas_colons_and_semicolons_finish_only_the_current_word() {
    for mark in [',', ':', ';', '،', '؛', '、', '，', '：', '；'] {
        assert_eq!(
            finished_text(&format!("one teh{mark} ")).as_deref(),
            Some("teh")
        );
        assert_eq!(
            finished_text(&format!("One{mark} Teh ")).as_deref(),
            Some("Teh")
        );
    }
}

#[test]
fn code_addresses_tags_and_joined_words_are_not_finished() {
    for text in [
        "@teh ",
        "#teh ",
        "/teh ",
        ":teh: ",
        "`teh` ",
        "teh_one ",
        "x=teh ",
        "wrold.com ",
        "https://teh.com ",
        "teh/one ",
        "well-knwon ",
        "v2teh ",
        "TEH ",
        "teh👍 ",
        " ",
        "",
    ] {
        assert_eq!(finished_text(text), None, "{text}");
    }
    assert_eq!(finished_text(&format!("{} ", "a".repeat(300))), None);
    assert_eq!(
        finished_text(&format!("{} ", "a".repeat(256))).map(|word| word.len()),
        Some(257)
    );
}

#[test]
fn broken_utf16_does_not_panic_in_text_helpers() {
    let units = [0xD800, 0x0061, 0x0062, 0x0020, 0xDC00, 0x0301, 0x0020];
    let found = words(&units, 0..units.len());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].range, 1..3);
    assert_eq!(surroundings(&units, 0..1), 0..3);
    assert_eq!(finished(&units), None);
}
