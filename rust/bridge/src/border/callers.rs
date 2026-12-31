use super::*;

const DEFLATE: u32 = 0;

#[test]
fn field_keys_and_commands_come_from_the_same_complete_selector() {
    let read = |name: &[u8]| loom_field_key(name.as_ptr().cast(), name.len());
    let escape = read(b"cancelOperation:");
    assert_eq!(escape.command, editing::FieldCommand::Cancel);
    assert!(!escape.key.is_null());
    for &(selector, _) in editing::FIELD_KEYS {
        assert!(!read(selector.to_bytes()).key.is_null());
    }
    let submit = read(b"insertNewline:");
    assert_eq!(submit.command, editing::FieldCommand::Submit);
    assert!(submit.key.is_null());
    for name in [b"cancelOperation:\0ignored".as_slice(), b"moveUp:\xff", b""] {
        let unused = read(name);
        assert_eq!(unused.command, editing::FieldCommand::Other);
        assert!(unused.key.is_null());
    }
}

#[test]
fn a_retained_drawing_leaves_the_wheel_with_the_live_editor() {
    use loom_motion::Phase;
    let old = crate::text_editor::open(0, &[]).id;
    assert!(loom_editor_wheel(old, 0., 20., -5., Phase::BEGAN.0, 0, false).handled);
    let live = crate::text_editor::open(old, &[]).id;
    let coast = |id| loom_editor_wheel(id, 5., 20., -2., 0, Phase::CHANGED.0, false);
    assert!(!coast(old).handled);
    assert_eq!(coast(live).offset, 7.);
    assert!(loom_bridge_free(old));
    assert!(loom_bridge_free(live));
}

fn checked(speller: u64, text: &str) -> Vec<u32> {
    let letters = text.encode_utf16().collect::<Vec<u16>>();
    numbers(loom_spelling_check(speller, letters.as_ptr(), letters.len(), 0, letters.len(), usize::MAX, usize::MAX, u64::MAX, true, 0))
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
    let opened = loom_spelling_open(b"SET UTF-8\n".as_ptr(), 10, b"1\nhello\n".as_ptr(), 8).id;
    assert_eq!(checked(opened, "word ")[6..], [0, 4]);
    std::thread::scope(|scope| {
        for thread in 0..8 {
            scope.spawn(move || {
                for index in (thread..200).step_by(8) {
                    let found = checked(opened, &"word ".repeat(index + 1));
                    assert_eq!(found[6..], (0..=index as u32).flat_map(|at| [at * 5, at * 5 + 4]).collect::<Vec<u32>>());
                }
            });
        }
    });
    assert!(loom_bridge_free(opened));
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

#[test]
fn dictionary_open_check_and_free_cross_the_border_cleanly() {
    let affixes = "SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n".as_bytes();
    let list = "2\nhello\nworld/S\n".as_bytes();
    let opened = loom_spelling_open(affixes.as_ptr(), affixes.len(), list.as_ptr(), list.len());
    assert_eq!((opened.length, opened.state, opened.reason), (0, DONE, 0));
    let bad = "SET KLINGON\n".as_bytes();
    assert!(is_refused(loom_spelling_open(bad.as_ptr(), bad.len(), list.as_ptr(), list.len())));
    let text = "hello worlds wrold world-wrold привет";
    assert_eq!(checked(opened.id, text), [1, 0, 0, 37, u32::MAX, u32::MAX, 13, 18, 25, 30]);
    let wrold = "wrold".encode_utf16().collect::<Vec<u16>>();
    let found = numbers(loom_spelling_suggestions(opened.id, wrold.as_ptr(), wrold.len(), 1, false, false, 0));
    assert_eq!(found, "world\nworld\n".encode_utf16().map(u32::from).collect::<Vec<u32>>());
    assert_eq!(numbers(loom_spelling_suggestions(opened.id, wrold.as_ptr(), wrold.len(), 0, true, false, 0)), [2]);
    assert_eq!(checked(opened.id, text)[6..], [19, 30]);
    assert!(loom_bridge_free(opened.id));
}
