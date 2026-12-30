use loom_strings::{canonical, equal, less};

const SOURCE: &str = "Swift 6.4.4 Linux, 792576 and 16823 pairs, seed 3947\n";

fn recorded() -> Vec<u8> {
    let payload = include_bytes!("recorded.bin").strip_prefix(SOURCE.as_bytes()).expect("the recording of this Swift");
    let (size, compressed) = payload.split_first_chunk().unwrap();
    let size = u32::from_le_bytes(*size) as usize;
    assert!(size <= 8 << 20);
    loom_wire_bytes::inflate_zlib(compressed, size).expect("the recorded answers")
}

fn answer(a: &str, b: &str) -> char {
    let answers = [equal(a, b), less(a, b), less(b, a), canonical(a) == canonical(b)];
    let bits = answers.iter().fold(0, |bits, &answer| bits << 1 | u32::from(answer));
    char::from_digit(bits, 16).unwrap()
}

fn text(hex: &str) -> String {
    let letters = hex.split(',').filter(|part| !part.is_empty());
    letters.map(|part| char::from_u32(u32::from_str_radix(part, 16).unwrap()).unwrap()).collect()
}

#[test]
fn every_assigned_character_is_equal_and_ordered_as_in_swift() {
    let recorded = String::from_utf8(recorded()).unwrap();
    let mut expected = recorded.lines().next().unwrap().chars();
    let letters: Vec<char> = (0..0x4_0000).chain(0xE_0000..0xE_1000).filter_map(char::from_u32).collect();
    for (at, &letter) in letters.iter().enumerate() {
        let next = letters[(at + 1) % letters.len()];
        let below = (format!("a{letter}\u{323}"), format!("a\u{323}{letter}"));
        let above = (format!("a{letter}\u{301}"), format!("\u{e1}{letter}"));
        for (a, b) in [below, above, (letter.into(), next.into())] {
            assert_eq!(Some(answer(&a, &b)), expected.next(), "{a:?} {b:?}");
        }
    }
    assert_eq!(expected.next(), None);
}

#[test]
fn pairs_of_texts_are_equal_and_ordered_as_in_swift() {
    let recorded = String::from_utf8(recorded()).unwrap();
    let mut count = 0;
    for line in recorded.lines().skip(1) {
        let mut fields = line.split(' ');
        let (a, b) = (text(fields.next().unwrap()), text(fields.next().unwrap()));
        assert_eq!(answer(&a, &b).to_string(), fields.next().unwrap(), "{line}");
        count += 1;
    }
    assert_eq!(count, 16_823);
}
