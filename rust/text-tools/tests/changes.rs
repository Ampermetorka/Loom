use loom_text_tools::{Kind, Run, Window, clusters, is_space_unit, pairs, pairs_in, unit_window, window};
use std::ops::Range;

type Place = (usize, usize);

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn composition_preserves_the_committed_span_even_when_only_attributes_changed() {
    let same = units("かなかな");
    assert_eq!(unit_window(&same, &same, Some(1..3)), Window { old: 1..3, new: 1..3 });
    assert_eq!(unit_window(&same, &same, None), Window { old: 4..4, new: 4..4 });
    let short = units("かな");
    assert_eq!(unit_window(&short, &same, Some(0..2)), Window { old: 0..0, new: 0..2 });
    assert_eq!(unit_window(&same, &short, Some(0..0)), Window { old: 0..2, new: 0..0 });
}

#[test]
fn composition_compares_code_units_without_expanding_to_clusters() {
    let old = units("a\u{301}🙂z");
    let new = units("a\u{300}🙃z");
    assert_eq!(unit_window(&old, &new, Some(2..3)), Window { old: 1..4, new: 1..4 });
    assert_eq!(unit_window(&old, &units("a\u{301}🙃z"), None), Window { old: 3..4, new: 3..4 });
    assert_eq!(unit_window(&[], &new, None), Window { old: 0..0, new: 0..5 });
}

fn paired(old: &[u16], new: &[u16]) -> Vec<Place> {
    let found = pairs(old, new);
    (0..old.len()).filter_map(|at| Some((at, found.get(at)?))).collect()
}

fn letters(text: &[u16], range: Range<usize>) -> Vec<Place> {
    clusters(text, range).into_iter().map(|(range, _)| (range.start, range.end)).collect()
}

fn singles(range: Range<usize>) -> Vec<Place> {
    range.map(|at| (at, at + 1)).collect()
}

struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % count as u64) as usize
    }
}

#[test]
fn letters_that_stay_are_paired() {
    let cases: [(&str, &str, &[Place]); 7] = [
        ("да нет да", "да нет, да", &[(0, 0), (1, 1), (3, 3), (4, 4), (5, 5), (7, 8), (8, 9)]),
        ("one two", "one twx", &[(0, 0), (1, 1), (2, 2), (4, 4), (5, 5)]),
        ("1,234 a", "1,235 a", &[(0, 0), (1, 1), (2, 2), (3, 3), (6, 6)]),
        (
            "one two three",
            "one twx three",
            &[(0, 0), (1, 1), (2, 2), (4, 4), (5, 5), (8, 8), (9, 9), (10, 10), (11, 11), (12, 12)],
        ),
        (
            "1,234 members",
            "1,235 members",
            &[(0, 0), (1, 1), (2, 2), (3, 3), (6, 6), (7, 7), (8, 8), (9, 9), (10, 10), (11, 11), (12, 12)],
        ),
        ("", "a", &[]),
        ("\u{37E}x", ";x", &[(0, 0), (1, 1)]),
    ];
    for (old, new, expected) in cases {
        assert_eq!(paired(&units(old), &units(new)), expected, "{old}");
    }
}

#[test]
fn one_changed_letter_keeps_both_edges_and_a_single_word_can_still_move() {
    assert_eq!(paired(&units("e\u{301}3f"), &units("é4f")), [(0, 0), (3, 2)]);
    assert_eq!(paired(&units("3"), &units("1 3 2")), [(0, 2)]);
    assert_eq!(paired(&units("1 3 2"), &units("3")), [(2, 0)]);
}

#[test]
fn the_shared_word_is_paired_at_40000_cells_but_not_at_40001() {
    let words = |n: usize, letter: &str| {
        let mut words = vec![letter; n];
        words[1] = "x";
        units(&words.join(" "))
    };
    assert_eq!(paired(&words(200, "a"), &words(200, "b")), [(2, 2)]);
    assert!(paired(&words(181, "a"), &words(221, "b")).is_empty());
}

#[test]
fn one_word_in_two_spellings_is_paired_as_far_as_both_go() {
    let (joined, split) = (units("\u{16D68}"), units("\u{16D67}\u{16D67}"));
    assert_eq!(paired(&joined, &split), [(0, 0)]);
    assert_eq!(paired(&split, &joined), [(0, 0)]);
    let around = |before: &str, text: &[u16], after: &str| [&units(before), text, &units(after)].concat();
    assert_eq!(paired(&around("a ", &split, ""), &around("b ", &joined, "")), [(2, 2)]);
    assert_eq!(paired(&around("", &split, " a"), &around("", &joined, " b")), [(0, 0)]);
    let words = ["café", "привет", "мир", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    for count in [3, 8, 9, 12] {
        let kept = words[..count].join(" ");
        let old = units(&format!("old {kept} gone"));
        let new = units(&format!("fresh start {kept} added here").replace('é', "e\u{301}"));
        let found = pairs(&old, &new);
        for word in &words[..count] {
            let place = |text: &[u16]| {
                let word: Vec<u16> = word.encode_utf16().take(3).collect();
                text.windows(word.len()).position(|part| part == word)
            };
            assert_eq!(found.get(place(&old).unwrap()), place(&new), "{word} of {count}");
        }
    }
}

#[test]
fn a_part_of_a_text_gets_no_letter_from_outside() {
    let text = units("ab 👍🏽 cd 🇷🇺 ef");
    assert_eq!(letters(&text, 3..7), [(3, 7)]);
    assert_eq!(letters(&text, 8..15), [(8, 9), (9, 10), (10, 11), (11, 15)]);
    assert_eq!(letters(&units("\u{10400}\u{34F}B c"), 3..6), singles(3..6));
    assert_eq!(letters(&units("e\u{301}x"), 1..3), singles(1..3));
    assert_eq!(letters(&units("ae\u{301}"), 0..2), singles(0..2));
    assert_eq!(letters(&units("👍a"), 1..3), singles(1..3));
    assert_eq!(letters(&units("a\r\nb"), 0..4), singles(0..4));
}

#[test]
fn letters_are_joined_as_the_system_joins_them() {
    let cases: [(&str, &[Place]); 8] = [
        ("\u{F862}ABCDE", &[(0, 5), (5, 6)]),
        ("a🇺🇦\u{301}🇺🇦", &[(0, 1), (1, 5), (3, 6), (6, 10)]),
        ("👩\u{200D}💻x", &[(0, 5), (5, 6)]),
        ("한\u{1100}\u{1161}\u{11A8}", &[(0, 1), (1, 4)]),
        ("क\u{94D}षि", &[(0, 4)]),
        ("\u{600}👍", &[(0, 3)]),
        ("x\u{E33}", &[(0, 1), (1, 2)]),
        ("❤\u{FE0F}\u{200D}🔥", &[(0, 5)]),
    ];
    for (text, expected) in cases {
        let text = units(text);
        assert_eq!(letters(&text, 0..text.len()), expected, "{text:x?}");
    }
}

#[test]
fn spaces_words_and_marks_are_told_apart() {
    let text = units("a1\u{A0}\u{200B}é。\u{17000}日");
    let kinds: Vec<_> = clusters(&text, 0..text.len()).into_iter().map(|(_, kind)| kind).collect();
    use Kind::{Mark, Space, Word};
    assert_eq!(kinds, [Word, Word, Space, Space, Word, Mark, Mark, Word]);
    assert!(is_space_unit(&text, 3));
    assert!(!is_space_unit(&text, 4));
}

#[test]
fn the_last_of_two_letters_at_one_place_is_paired() {
    let text = [0xF862; 9];
    assert_eq!(letters(&text, 5..9), [(5, 6), (5, 7), (5, 8), (5, 9)]);
    let found = pairs_in(&text, &text, &Window { old: 5..9, new: 5..9 });
    assert_eq!(found.runs(), [Run { old: 5, new: 5, count: 1 }]);
}

#[test]
fn a_part_is_paired_by_the_places_of_the_whole_text() {
    let (old, new) = (units("old a b"), units("a b"));
    let found = pairs_in(&old, &new, &Window { old: 4..7, new: 0..3 });
    assert_eq!([4, 5, 6].map(|at| found.get(at)), [Some(0), None, Some(2)]);
}

#[test]
fn the_changed_part_starts_and_ends_between_words() {
    let (old, new) = (units("send it, now"), units("send that, now"));
    assert_eq!(window(&old, &new, false), Window { old: 5..7, new: 5..9 });
    assert_eq!(window(&old, &new, true), Window { old: 5..8, new: 5..10 });
    assert_eq!(window(&old, &old, false), Window { old: 12..12, new: 12..12 });
    let found = pairs_in(&old, &new, &Window { old: 0..7, new: 0..9 });
    assert_eq!((found.get(0), found.get(3), found.get(8)), (Some(0), Some(3), None));
}

#[test]
fn three_thousand_edits_give_the_pairs_recorded_from_swift() {
    let ranges = [
        0..=0x7E,
        0xA0..=0xAC,
        0xAE..=0x2FF,
        0x370..=0x482,
        0x48A..=0x52F,
        0x2010..=0x2027,
        0x2030..=0x205E,
        0x20A0..=0x20BF,
        0x2116..=0x2116,
    ];
    let plain: Vec<u16> = ranges.into_iter().flatten().collect();
    let common = ["👍", "🔥", "😀", "🎉", "❤", "中", "한", "\n"];
    let text = |random: &mut Random, parts: usize| {
        let mut text = Vec::new();
        for _ in 0..parts {
            if random.below(25) == 0 {
                text.extend(common[random.below(common.len())].encode_utf16());
            } else {
                let count = if random.below(3) == 0 { plain.len() } else { 127 };
                text.push(plain[random.below(count)]);
            }
        }
        text
    };
    let (mut random, mut hash) = (Random(9), 14_695_981_039_346_656_037_u64);
    let mut mix = |value: u64| hash = (hash ^ value).wrapping_mul(1_099_511_628_211);
    for round in 0..3000 {
        let count = 1 + random.below(if round % 10 == 0 { 400 } else { 40 });
        let old = text(&mut random, count);
        let mut new = old.clone();
        for _ in 0..1 + random.below(4) {
            let at = random.below(new.len() + 1);
            let count = random.below(6);
            let inserted = text(&mut random, count);
            let dropped = random.below(5).min(new.len() - at);
            new.splice(at..at + dropped, inserted);
        }
        for (old, new) in paired(&old, &new) {
            mix(old as u64);
            mix(new as u64);
        }
        mix(u64::MAX);
    }
    assert_eq!(hash, 0x934d_b075_527e_a916);
}

fn kept_letters(old: &str, new: &str) -> usize {
    let (old, new) = (units(old), units(new));
    let found = pairs(&old, &new);
    let letters = clusters(&old, 0..old.len()).into_iter();
    letters.filter(|(range, kind)| *kind == Kind::Word && found.get(range.start).is_some()).count()
}

#[test]
fn a_word_edit_keeps_the_unchanged_letters_paired() {
    let (old, new) = ("Hello wrold, see you at 5", "Hello world, see you at 6 tomorrow");
    let found = pairs(&units(old), &units(new));
    for at in 0..5 {
        assert_eq!(found.get(at), Some(at));
    }
    assert_eq!(found.get(6), Some(6), "the w of the corrected word stays");
    for part in [",", "see"] {
        assert_eq!(found.get(old.find(part).unwrap()), new.find(part), "{part}");
    }
    assert_eq!(found.get(old.find('5').unwrap()), None, "a replaced digit fades");
    assert_eq!(kept_letters(old, new), 5 + 4 + 3 + 3 + 2);
}

#[test]
fn a_translation_pairs_no_letters() {
    let (old, new) = ("Good morning, how are you doing today?", "Buenos días, ¿cómo estás hoy?");
    assert_eq!(kept_letters(old, new), 0);
    assert!(paired(&units("online"), &units("typing")).is_empty());
}

#[test]
fn pairs_go_forward_in_both_texts_and_join_equal_letters() {
    let old = units("The quick brown fox jumps over the lazy dog. The quick brown fox jumps again.");
    let new = units("A quick red fox jumped over the lazy dogs, and the quick brown fox jumps again!");
    let found = paired(&old, &new);
    assert!(!found.is_empty());
    assert!(found.is_sorted_by(|a, b| a.0 < b.0 && a.1 < b.1));
    assert!(found.iter().all(|&(from, to)| old[from] == new[to]));
}

#[test]
fn a_single_token_keeps_the_first_interior_match_in_both_directions() {
    let one = units("é");
    let many = units("ab e\u{301} é z");
    let full = Window { old: 0..one.len(), new: 0..many.len() };
    assert_eq!(pairs_in(&one, &many, &full).get(0), Some(3));
    let back = Window { old: full.new, new: full.old };
    let found = pairs_in(&many, &one, &back);
    assert_eq!(found.get(3), Some(0));
    assert_eq!(found.get(6), None);

    let a = units("a cat z");
    let b = units("a red cat cat dog z");
    let found = pairs_in(&a, &b, &Window { old: 0..a.len(), new: 0..b.len() });
    assert_eq!(found.get(2), Some(6));
    assert_eq!(found.get(6), Some(18));
}

#[test]
fn a_single_token_respects_the_same_cell_limit_as_a_table() {
    let one = units("a");
    let many = units(&format!("!a{}", "?".repeat(39_999)));
    for (count, expected) in [(40_000, Some(1)), (40_001, None)] {
        let found = pairs_in(&one, &many[..count], &Window { old: 0..1, new: 0..count });
        assert_eq!(found.get(0), expected);
    }
}

#[test]
fn long_lists_of_words_stay_bounded() {
    let words: Vec<_> = (0..3000).map(|i| format!("w{}", i % 97)).collect();
    let old = units(&words.join(" "));
    let new = units(&words.iter().rev().map(String::as_str).collect::<Vec<_>>().join(" "));
    let start = std::time::Instant::now();
    pairs(&old, &new);
    assert!(start.elapsed().as_secs_f64() < 0.5);
}

#[test]
fn one_changed_letter_of_a_long_text_loses_only_its_own_pair() {
    let base =
        "The quick brown fox jumps over the lazy dog and runs through the forest every single morning. ".repeat(55);
    assert!(base.len() > 5000);
    let total = base.chars().filter(|letter| letter.is_alphanumeric()).count();
    let changed = |at: usize| format!("{}a{}", &base[..at], &base[at + 1..]);
    let middle = base.len() / 2 + base[base.len() / 2..].find("forest").unwrap() + 3;
    for at in [middle, 6, base.len() - 12] {
        assert_eq!(kept_letters(&base, &changed(at)), total - 1, "{at}");
    }
    let spaced = base.replacen("The quick", "The  quick", 1);
    assert_eq!(kept_letters(&spaced, &changed(base.len() - 12)), total - 1);
}

#[test]
fn hostile_texts_end() {
    let parts = ["\u{301}", "\u{200D}", "\u{200C}", "\u{600}", "क\u{94D}", "\u{1100}", "\u{F860}", "👩\u{200D}", "a "];
    let chains = ["\u{E33}\u{903}\u{200D}", "\u{11A5}"].map(|part| part.repeat(50_000));
    let accents = "\u{11A5}".repeat(50_000) + &"\u{301}".repeat(50_000);
    let texts = parts.map(|part| (part.repeat(50_000), 2)).into_iter();
    for (text, share) in texts.chain(chains.map(|text| (text, 1))).chain([(accents, 2)]) {
        let old = units(&text);
        let mut new = old.clone();
        new.insert(old.len() / share - 1, 0x78);
        let found = pairs(&old, &new);
        assert!(found.runs().iter().all(|run| ((run.old + run.count) as usize) <= old.len()));
        assert!(window(&new, &old, true).old.end <= new.len());
    }
}

#[test]
fn marks_stay_with_the_letters_of_every_script() {
    let cases: [(&str, &[usize]); 12] = [
        ("ที่นี่", &[3, 3]),
        ("กำ", &[1, 1]),
        ("ນ້ຳ", &[2, 1]),
        ("हिन्दी", &[2, 4]),
        ("क़लम", &[2, 1, 1]),
        ("বাংলা", &[3, 2]),
        ("தமிழ்", &[1, 2, 2]),
        ("မြန်မာ", &[2, 4]),
        ("ខ្មែរ", &[4, 1]),
        ("བོད", &[2, 1]),
        ("ქართული", &[1; 7]),
        ("አማርኛ", &[1; 4]),
    ];
    for (text, expected) in cases {
        let units = units(text);
        let found = clusters(&units, 0..units.len());
        assert_eq!(found.iter().map(|(range, _)| range.len()).collect::<Vec<_>>(), expected, "{text}");
        assert!(found.iter().all(|&(_, kind)| kind == Kind::Word), "{text}");
        assert_eq!(pairs(&units, &units).runs().iter().map(|run| run.count as usize).sum::<usize>(), expected.len());
    }
}
