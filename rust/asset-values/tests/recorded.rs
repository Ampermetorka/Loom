use loom_asset_values::{Limits, decode, json, store};

const SOURCE: &str = "83b4eb2e4452aebb6d22d0c10c5a703e28bef7ca 2710 cases, seed 3947\n";
const REFUSED: u32 = u32::MAX;
const LONG: u32 = u32::MAX - 1;

fn recorded() -> Vec<u8> {
    let payload = include_bytes!("recorded.bin").strip_prefix(SOURCE.as_bytes()).expect("the recording of this Swift");
    let (size, compressed) = payload.split_first_chunk().unwrap();
    let size = u32::from_le_bytes(*size) as usize;
    assert!(size <= 8 << 20);
    loom_wire_bytes::inflate_zlib(compressed, size).expect("the recorded answers")
}

fn number(rest: &mut &[u8]) -> u32 {
    let (number, after) = rest.split_first_chunk().unwrap();
    *rest = after;
    u32::from_le_bytes(*number)
}

fn bytes<'a>(rest: &mut &'a [u8], count: u32) -> &'a [u8] {
    let (bytes, after) = rest.split_at(count as usize);
    *rest = after;
    bytes
}

fn answer(operation: u8, input: &[u8]) -> Option<Vec<u8>> {
    let limits = Limits::ALL[usize::from(operation & 7)];
    match operation >> 3 {
        kind @ 0..4 => json(input, limits, kind & 1 != 0, kind & 2 != 0),
        kind @ 4..6 => store(input, kind == 5, limits),
        _ => decode(input, limits).map(|values| values.encoded()),
    }
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn values_are_read_and_refused_as_by_the_last_swift() {
    let recorded = recorded();
    let mut rest = &recorded[..];
    let mut count = 0;
    while let Some((&operation, after)) = rest.split_first() {
        rest = after;
        let size = number(&mut rest);
        let input = bytes(&mut rest, size);
        let found = answer(operation, input);
        let is_same = match number(&mut rest) {
            REFUSED => found.is_none(),
            LONG => {
                let expected = u64::from_le_bytes(bytes(&mut rest, 8).try_into().unwrap());
                let size = number(&mut rest) as usize;
                found.as_ref().is_some_and(|found| found.len() == size && hash(found) == expected)
            }
            size => found.as_deref() == Some(bytes(&mut rest, size)),
        };
        let shown = input[..input.len().min(200)].escape_ascii();
        assert!(is_same, "case {count}, kind {}, limits {}, {shown}", operation >> 3, operation & 7);
        count += 1;
    }
    assert_eq!(count, 2710);
}
