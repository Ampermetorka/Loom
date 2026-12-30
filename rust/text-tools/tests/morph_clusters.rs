//! The twins of `Tests/LoomUIPortableTests/TextMorphDiffTests.swift`, with the same texts, ranges and random numbers.
use loom_text_tools::{clusters, window};
use std::ops::Range;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn ranges(units: &[u16], range: Range<usize>) -> Vec<Range<usize>> {
    clusters(units, range).into_iter().map(|(range, _)| range).collect()
}

fn whole(units: &[u16]) -> Vec<Range<usize>> {
    ranges(units, 0..units.len())
}

/// The units Swift calls plain, up to U+2200.
fn plain() -> Vec<u16> {
    (0..=0x2200)
        .filter(|unit| {
            matches!(unit, 0x00..=0x7E | 0xA0..=0xAC | 0xAE..=0x2FF | 0x370..=0x3FF | 0x400..=0x482 | 0x48A..=0x52F
            | 0x2010..=0x2027 | 0x2030..=0x205E | 0x20A0..=0x20BF | 0x2116)
        })
        .collect()
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

#[test]
fn graphemes_of_a_range_stay_inside_the_range() {
    let text = units("ab 👍🏽 cd 🇷🇺 ef");
    let starts = |range| ranges(&text, range).into_iter().map(|found| found.start).collect::<Vec<_>>();
    assert_eq!(starts(3..7), [3]);
    assert_eq!(starts(8..15), [8, 9, 10, 11]);
    let found: Vec<_> =
        ranges(&text, 0..2).into_iter().map(|found| String::from_utf16(&text[found]).unwrap()).collect();
    assert_eq!(found, ["a", "b"]);
}

#[test]
fn a_transcoding_hint_keeps_the_units_that_foundation_joins_to_it() {
    // The starts Foundation gives: the hint takes as many letters as it names.
    for (text, starts) in
        [("ab\u{F860}ABcd", &[0, 1, 2, 5, 6][..]), ("\u{F862}ABCDE", &[0, 5]), ("a\u{F861}ABC", &[0, 1])]
    {
        let found: Vec<_> = whole(&units(text)).into_iter().map(|found| found.start).collect();
        assert_eq!(found, starts, "{text:?}");
    }
}

#[test]
fn a_range_gets_no_letter_from_outside() {
    assert_eq!(ranges(&units("\u{10400}\u{034F}B c"), 3..6), [3..4, 4..5, 5..6]);
}

#[test]
fn a_range_cuts_a_letter_that_reaches_outside() {
    let found = |text: &str, start: usize, length: usize| ranges(&units(text), start..start + length);
    assert_eq!(found("e\u{301}x", 1, 2), [1..2, 2..3]);
    assert_eq!(found("ae\u{301}", 0, 2), [0..1, 1..2]);
    assert_eq!(found("👍a", 1, 2), [1..2, 2..3]);
    assert_eq!(found("a👍", 0, 2), [0..1, 1..2]);
    assert_eq!(found("a\r\nb", 0, 4), [0..1, 1..2, 2..3, 3..4]);
    assert_eq!(found("a\r\nb", 2, 2), [2..3, 3..4]);
}

#[test]
fn plain_units_are_single_clusters_beside_each_other() {
    let plain = plain();
    for (index, &unit) in plain.iter().enumerate() {
        let mut row = vec![unit; 320];
        for k in 0..160 {
            row[k * 2 + 1] = plain[(k * 8 + index) % plain.len()];
        }
        let found = whole(&row);
        assert_eq!(found.len(), row.len(), "unit {unit:x}");
        assert!(found.iter().all(|range| range.len() == 1), "unit {unit:x}");
    }
}

#[test]
fn clusters_of_a_range_are_the_clusters_of_the_whole_text() {
    let hard: [&[u16]; 38] = [
        &[0x301],
        &[0x200D],
        &[0xFE0F],
        &[0xD83D, 0xDC68, 0x200D, 0xD83D, 0xDC69, 0x200D, 0xD83D, 0xDC67],
        &[0xD83C, 0xDDF7, 0xD83C, 0xDDFA],
        &[0xD83C, 0xDDFA],
        &[0xD83D, 0xDC4D, 0xD83C, 0xDFFD],
        &[0xD83C, 0xDFFD],
        &[0xD55C],
        &[0x1100, 0x1161],
        &[0x11A8],
        &[0x600],
        &[0x903],
        &[0x915, 0x94D, 0x937],
        &[0xE33],
        &[0xE01, 0xE31],
        &[0x200B],
        &[0xAD],
        &[0x7F],
        &[0x85],
        &[0x2028],
        &[0x23, 0xFE0F, 0x20E3],
        &[0x308],
        &[0x0D, 0x0A],
        &[0x0A],
        &[0xA9],
        &[0x203C],
        &[0x4E2D],
        &[0x3099],
        &[0xD83D],
        &[0xDC4D],
        &[0xF860],
        &[0xF861],
        &[0xF862],
        &[0xF86B],
        &[0xF86C],
        &[0xD801, 0xDC00],
        &[0x34F],
    ];
    let plain = plain();
    let (mut random, mut checked) = (Random(5), 0);
    for round in 0..4000 {
        let mut text = Vec::new();
        for _ in 0..1 + random.below(14) {
            if random.below(if round % 3 == 0 { 2 } else { 5 }) == 0 {
                text.extend_from_slice(hard[random.below(hard.len())]);
            } else {
                let limit = if random.below(3) == 0 { plain.len() } else { 127 };
                text.push(plain[random.below(limit)]);
            }
        }
        let all = whole(&text);
        if !all.windows(2).all(|pair| pair[0].end == pair[1].start) {
            continue;
        }
        let cuts: Vec<_> = all.iter().map(|range| range.start).chain([text.len()]).collect();
        for _ in 0..5 {
            let low = random.below(cuts.len());
            let high = low + random.below(cuts.len() - low);
            let range = cuts[low]..cuts[high];
            let expected: Vec<_> =
                all.iter().filter(|found| found.start >= range.start && found.end <= range.end).cloned().collect();
            assert_eq!(ranges(&text, range.clone()), expected, "{text:x?} {range:?}");
            checked += 1;
        }
    }
    assert!(checked > 15000, "{checked}");
}

/// The twin of `testWindowKeepsSurrogatesTogetherAcrossChunkBoundaries` in `Tests/LoomUITests/TextMorphTests.swift`.
#[test]
fn a_window_keeps_surrogates_together_across_chunk_boundaries() {
    for length in [255, 256, 257, 511, 512] {
        let side = " ".repeat(length);
        let found = window(&units(&format!("{side}😃{side}")), &units(&format!("{side}😄{side}")), false);
        assert_eq!(found.old, length..length + 2);
        assert_eq!(found.new, found.old);
    }
}
