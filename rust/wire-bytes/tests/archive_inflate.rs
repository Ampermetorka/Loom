#![forbid(unsafe_code)]

use loom_wire_bytes::{ROOM, adler32, crc32, decode_base64, inflate_raw, inflate_raw_into};

const DEFLATED: &str = "pdW7DcJQDEbhnik8AcI27xmyRIALBJKY5Ca8pkeipEOntk736XcR0UiZcxqkrtoks60M5yTdWO2vsuvj0coxnnIZm1uWuKf+e67L90sOcZpOip9eYW+wd9jPYb+A/RL2K9ivYb+hfjBAKlApQaUGlSJUqlApQ6UOlUJUKtGoRMNbSCUalWhUolGJRiUalWhUolGJTiU6lej4LVOJTiU6lehUolOJTiX6vxI/";

fn text() -> Vec<u8> {
    (0..40)
        .map(|i| format!("Loom asset line {i}: the quick brown fox jumps over the lazy dog.\n"))
        .collect::<String>()
        .into_bytes()
}

fn stored_blocks(data: &[u8], is_final: bool) -> Vec<u8> {
    let mut stream = Vec::new();
    let mut start = 0usize;
    loop {
        let count = (data.len() - start).min(65_535);
        stream.push(u8::from(is_final && start + count == data.len()));
        stream.extend_from_slice(&(count as u16).to_le_bytes());
        stream.extend_from_slice(&(!(count as u16)).to_le_bytes());
        stream.extend_from_slice(&data[start..start + count]);
        start += count;
        if start >= data.len() {
            break;
        }
    }
    stream
}

fn plain_crc32(data: &[u8]) -> u32 {
    let mut sum = !0u32;
    for &byte in data {
        sum ^= u32::from(byte);
        for _ in 0..8 {
            sum = if sum & 1 == 0 {
                sum >> 1
            } else {
                (sum >> 1) ^ 0xedb8_8320
            };
        }
    }
    !sum
}

#[test]
fn raw_inflater_matches_archive_inflate_cases() {
    let expected = text();
    let deflated = decode_base64(DEFLATED.as_bytes()).unwrap();
    let stored = stored_blocks(&expected, true);
    assert_eq!(inflate_raw(&deflated, expected.len()), Some(expected.clone()));
    assert_eq!(inflate_raw(&stored, expected.len()), Some(expected.clone()));
    let mut into = vec![0xAA; expected.len() + ROOM];
    assert!(inflate_raw_into(&deflated, &mut into).is_some());
    assert_eq!(&into[..expected.len()], expected.as_slice());
    assert_eq!(crc32(&expected), plain_crc32(&expected));

    let adler = adler32(&expected).to_be_bytes();
    for tail in [&[0u8][..], &[3, 0], &adler] {
        let with_tail = [deflated.as_slice(), tail].concat();
        assert_eq!(inflate_raw(&with_tail, expected.len()), None);
    }
    for length in 0..deflated.len() {
        assert_eq!(inflate_raw(&deflated[..length], expected.len()), None);
    }
    for size in [0, 1, expected.len() - 1, expected.len() + 1] {
        assert_eq!(inflate_raw(&deflated, size), None);
    }
    let empty_stored = stored_blocks(&[], true);
    for stream in [&[3u8, 0][..], &empty_stored] {
        assert_eq!(inflate_raw(stream, 0), Some(Vec::new()));
        let with_tail = [stream, &[0]].concat();
        assert_eq!(inflate_raw(&with_tail, 0), None);
        assert_eq!(inflate_raw(&stream[..stream.len() - 1], 0), None);
    }
    assert_eq!(inflate_raw(&[], 0), None);
}
