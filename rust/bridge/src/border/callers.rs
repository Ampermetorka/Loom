use super::*;
use std::ptr::NonNull;

const MODEL: usize = loom_motion::RadialProgress::NUMBERS;
const FRAME: usize = loom_motion::Frame::NUMBERS;
const START: u32 = 0;
const SET: u32 = 2;
const ANIMATED: u32 = 2;
const LATER: u32 = 1;
const TO_THE_END: u32 = 2;
const DEFLATE: u32 = 0;

fn check(ids: &[u64], scripts: &[u8], text: &[u16]) -> LoomBridgeAnswer {
    let none = NonNull::<u16>::dangling().as_ptr();
    loom_spelling_misspellings(
        ids.as_ptr(), scripts.as_ptr(), ids.len(), 0, text.as_ptr(), text.len(), 0, text.len(), usize::MAX, usize::MAX, u64::MAX,
        none, 0, none, 0, none, 0,
    )
}

fn checked(ids: &[u64], scripts: &[u8], text: &str) -> (Vec<u32>, Vec<u32>) {
    let letters = text.encode_utf16().collect::<Vec<u16>>();
    let raw = read(check(ids, scripts, &letters));
    let mut at = 20;
    let mut number = || {
        let found = whole_words(&raw[at..at + 4])[0];
        at += 4;
        found
    };
    let ranges = (0..number() * 2).map(|_| number()).collect();
    assert_eq!(number(), 0);
    at += match raw[at] {
        0 => 1,
        _ => 16 + whole_words(&raw[at + 12..at + 16])[0] as usize,
    };
    let mut places = Vec::new();
    let count = whole_words(&raw[at..at + 4])[0];
    at += 4;
    for _ in 0..count {
        places.extend(whole_words(&raw[at..at + 8]));
        at += 14 + whole_words(&raw[at + 10..at + 14])[0] as usize;
    }
    assert_eq!(at, raw.len());
    (places, ranges)
}

fn numbers(answer: LoomBridgeAnswer) -> Vec<u32> {
    assert_eq!(answer.state, DONE);
    let mut numbers = vec![0; answer.length / 4];
    assert!(loom_bridge_read_numbers(answer.id, numbers.as_mut_ptr(), numbers.len()));
    assert_eq!(loom_bridge_free(answer.id), answer.id != 0);
    numbers
}

fn read(answer: LoomBridgeAnswer) -> Vec<u8> {
    assert_eq!(answer.state, DONE);
    let mut bytes = vec![0; answer.length];
    if answer.id != 0 || answer.length != 0 {
        assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
        assert!(loom_bridge_free(answer.id));
    }
    bytes
}

fn whole_words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]])).collect()
}

fn is_refused(answer: LoomBridgeAnswer) -> bool {
    answer.state == REFUSED && !(1..=15).contains(&answer.reason)
}

#[test]
fn words_keep_their_places_in_the_text() {
    let cases: [(&str, &[u32]); 8] = [
        ("", &[]),
        (" ", &[]),
        ("a", &[]),
        ("hello, wrold", &[0, 5, 7, 12]),
        ("👍🏽 привет", &[5, 11]),
        ("машина-лапма и т.д. «кавычки»", &[0, 12, 21, 28]),
        ("me@example.com ~/one and/or", &[21, 24, 25, 27]),
        ("caf\u{65}\u{301} мо\u{438}\u{306} שלום", &[0, 5, 6, 10, 11, 15]),
    ];
    for (text, expected) in cases {
        assert_eq!(checked(&[], &[], text).0, expected, "{text}");
    }
    let long = "one два ".repeat(20_000);
    let expected = (0..20_000u32).flat_map(|index| [index * 8, index * 8 + 3, index * 8 + 4, index * 8 + 7]).collect::<Vec<u32>>();
    assert_eq!(checked(&[], &[], &long).0, expected);
}

#[test]
fn numbers_are_the_whole_words_of_the_bytes() {
    for length in (0..=9usize).chain([254, 255]) {
        let input = (0..length).map(|at| (((at + length) as u64).wrapping_mul(0x9E37_79B9) >> 13) as u8).collect::<Vec<u8>>();
        let mut stored = vec![1, length as u8, 0, !(length as u8), 0xFF];
        stored.extend(&input);
        let unpacked = loom_wire_bytes_unpack(DEFLATE, stored.as_ptr(), stored.len(), length);
        assert_eq!(numbers(unpacked), whole_words(&input), "{length}");
    }
}

#[test]
fn answers_of_many_threads_stay_apart() {
    std::thread::scope(|scope| {
        for thread in 0..8 {
            scope.spawn(move || {
                for index in (thread..200).step_by(8) {
                    assert_eq!(checked(&[], &[], &"word ".repeat(index)).0.len(), index * 2);
                }
            });
        }
    });
}

fn mask_at(name: &str, time: f64) -> loom_runtime::display::MaskBand {
    loom_mask_sample(
        name.as_ptr(),
        name.len(),
        100.,
        time,
        f64::NAN,
        f64::NAN,
        f64::NAN,
    )
}

#[test]
fn shimmer_alpha_peaks_at_the_middle_of_the_band() {
    let start = mask_at("shimmer", 0.);
    let half = mask_at("shimmer", 0.8);
    let next = mask_at("shimmer", 2.4);
    for band in [start, half, next] {
        assert_ne!(band.rest, 0.);
    }
    assert!((start.center + 30.).abs() <= 1e-6);
    assert!((loom_mask_alpha(start, 0.) - 0.35).abs() <= 1e-6);
    assert!((half.center - 50.).abs() <= 1e-6);
    for (x, alpha) in [
        (50., 1.),
        (65., 0.675),
        (35., 0.675),
        (80., 0.35),
        (20., 0.35),
        (90., 0.35),
    ] {
        assert!((loom_mask_alpha(half, x) - alpha).abs() <= 1e-6);
    }
    assert!((next.center - 50.).abs() <= 1e-6);
}

#[test]
fn pending_and_thinking_sample_the_default_band() {
    let start = mask_at("pending", 3.);
    assert_eq!(
        [start.center, start.reach, start.middle, start.rest],
        [-40., 40., 0.3, 1.]
    );
    let half = mask_at("thinking", 0.5);
    assert_ne!(half.rest, 0.);
    assert!((half.center - 50.).abs() <= 1e-6);
    assert!((loom_mask_alpha(half, 50.) - 0.6).abs() <= 1e-6);
    assert!((loom_mask_alpha(half, 0.) - 1.).abs() <= 1e-6);
    assert_eq!(mask_at("circle", 0.).rest, 0.);
}

#[test]
fn blur_stops_arrive_as_ordered_location_and_alpha_pairs() {
    let mut pairs = [[0.; 2]; 90];
    let output = pairs.as_flattened_mut();
    assert_eq!(loom_blur_stops(output.as_mut_ptr(), output.len()), DONE);
    assert_eq!(
        pairs,
        loom_motion::effects::GRADIENT_STOPS.map(|(at, alpha)| [at, alpha])
    );
    assert_eq!(pairs[0], [0., 1.]);
    assert_eq!(pairs[89], [1., 0.]);
    assert!(
        pairs
            .windows(2)
            .all(|p| p[0][0] < p[1][0] && p[0][1] >= p[1][1])
    );
    assert!((pairs[38][1] - 0.6862745098039216 / 0.8470588235294118).abs() <= 1e-12);
}

fn radial(kind: u32, model: &mut [f64], time: f64, glyph: f64) -> u32 {
    loom_radial_change(kind, time, glyph, 0.5, ANIMATED, model.as_mut_ptr(), model.len())
}

#[test]
fn a_radial_model_of_another_size_or_with_an_unknown_glyph_is_refused() {
    for length in [0, 1, MODEL - 1, MODEL + 1] {
        let mut model = vec![7.0; length];
        assert_eq!(radial(START, &mut model, 0.0, 0.0), REFUSED);
        assert_eq!(model, vec![7.0; length]);
    }
    let mut model = vec![0.0; MODEL];
    assert_eq!(radial(START, &mut model, 0.0, 0.0), DONE);
    let made = model.clone();
    for (kind, glyph) in [(9, 0.0), (SET, -1.0), (SET, 0.5), (SET, f64::NAN), (SET, f64::INFINITY)] {
        assert_eq!(radial(kind, &mut model, 0.0, glyph), REFUSED);
        assert_eq!(model, made);
    }
}

#[test]
fn radial_frames_fit_their_struct_and_take_any_time() {
    let mut model = vec![0.0; MODEL];
    assert_eq!([radial(START, &mut model, 0.0, 0.0), radial(SET, &mut model, 1.0, 1.0)], [DONE, DONE]);
    for (kind, length, answer) in [(LATER, FRAME, DONE), (LATER, FRAME - 1, REFUSED), (TO_THE_END, 7 * FRAME, DONE), (TO_THE_END, FRAME, REFUSED), (9, FRAME, REFUSED)] {
        for time in [1.1, f64::NAN, f64::INFINITY, -f64::INFINITY] {
            let mut frames = vec![7.0; length];
            let state = loom_radial_frames(kind, time, model.as_ptr(), model.len(), frames.as_mut_ptr(), length);
            if time == 1.1 {
                assert_eq!(state, answer);
            }
            assert_ne!(state, FAILED);
            if state == DONE {
                assert_eq!(frames[0], 1.0);
            }
        }
    }
}

#[test]
fn dictionary_open_check_and_free_cross_the_border_cleanly() {
    let affixes = "SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n".as_bytes();
    let list = "2\nhello\nworld/S\n".as_bytes();
    let opened = loom_spelling_open(affixes.as_ptr(), affixes.len(), list.as_ptr(), list.len());
    assert_eq!((opened.length, opened.state, opened.reason), (2, DONE, 0));
    let bad = "SET KLINGON\n".as_bytes();
    assert!(is_refused(loom_spelling_open(bad.as_ptr(), bad.len(), list.as_ptr(), list.len())));
    let (ids, scripts) = ([opened.id], [0u8]);
    assert_eq!(checked(&ids, &scripts, "hello worlds wrold world-wrold привет").1, [13, 18, 25, 30]);
    let text = "hello".encode_utf16().collect::<Vec<u16>>();
    assert!(is_refused(check(&ids, &[99], &text)));
    let wrold = "wrold".encode_utf16().collect::<Vec<u16>>();
    let found = read(loom_spelling_suggestions(opened.id, wrold.as_ptr(), wrold.len(), 4));
    assert_eq!(&found[..9], [5, 0, 0, 0, b'w', b'o', b'r', b'l', b'd']);
    let candidates = [5u16, 0, 0x77, 0x6F, 0x72, 0x6C, 0x64];
    let chosen = read(loom_spelling_choice(wrold.as_ptr(), wrold.len(), candidates.as_ptr(), candidates.len()));
    assert_eq!(chosen, b"world");
    assert!(loom_bridge_free(opened.id));
}

#[test]
fn a_spoken_frame_is_whole_only_for_a_trusted_page_that_asks_for_it() {
    const NOTHING: u8 = 0;
    const WHOLE: u8 = 1;
    const VISIBLE: u8 = 2;
    for (clipped, includes_offscreen, trusted, is_visible, frame) in [
        (true, false, true, true, VISIBLE),
        (false, false, true, true, WHOLE),
        (false, false, false, true, VISIBLE),
        (false, false, true, false, NOTHING),
        (false, true, true, false, WHOLE),
        (false, true, false, false, NOTHING),
        (true, true, true, false, NOTHING),
    ] {
        let found = loom_access_shown_frame(clipped, includes_offscreen, trusted, is_visible);
        assert_eq!(found, frame, "{clipped} {includes_offscreen} {trusted} {is_visible}");
    }
}
