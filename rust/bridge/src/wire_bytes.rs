#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes};
use loom_wire_bytes::{
    decode_base64_into, decode_zstandard, decode_zstandard_into, inflate_raw, inflate_raw_into,
    inflate_zlib, inflate_zlib_into,
};

pub(crate) fn unpack(kind: u32, input: Option<&[u8]>, expected: usize) -> LoomBridgeAnswer {
    bytes(|| match kind {
        0 => inflate_raw(input?, expected),
        1 => inflate_zlib(input?, expected),
        2 => decode_zstandard(input?, expected),
        _ => None,
    })
}

pub(crate) fn unpack_into(kind: u32, input: &[u8], output: &mut [u8]) -> bool {
    let unpacked = match kind {
        0 => inflate_raw_into(input, output),
        1 => inflate_zlib_into(input, output),
        2 => decode_zstandard_into(input, output),
        3 => {
            let (groups, rest) = input.as_chunks::<4>();
            return rest.is_empty() && decode_base64_into(groups, output).is_some();
        }
        _ => None,
    };
    unpacked.is_some()
}

pub(crate) fn write_digest(output: &mut [u8], digest: impl FnOnce() -> [u8; 32]) -> bool {
    if output.len() != loom_wire_bytes::sha256::DIGEST_LENGTH {
        return false;
    }
    output.copy_from_slice(&digest());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DONE, REFUSED, free};
    use loom_wire_bytes::ROOM;

    const STORED: [u8; 8] = [1, 3, 0, 0xFC, 0xFF, b'a', b'b', b'c'];

    #[test]
    fn a_buffer_has_the_room_that_the_header_names() {
        let mut header = include_str!("../include/loom_wire_bytes.h").lines();
        let named = format!("#define LOOM_WIRE_BYTES_ROOM {ROOM}");
        assert!(header.any(|line| line == named));
        let mut buffer = [7; ROOM + 4];
        for length in 0..=buffer.len() {
            let is_whole = unpack_into(0, &STORED, &mut buffer[..length]);
            assert_eq!(is_whole, length == ROOM + 3, "{length}");
            for kind in 1..5 {
                assert!(!unpack_into(kind, &STORED, &mut buffer[..length]));
            }
        }
        assert_eq!(buffer[..3], *b"abc");
    }

    #[test]
    fn an_answer_has_exactly_the_expected_size() {
        for (kind, expected) in [(0, 2), (0, 4), (0, usize::MAX), (1, 3), (2, 3), (3, 3)] {
            assert_eq!(unpack(kind, Some(&STORED), expected).state, REFUSED);
        }
        assert_eq!(unpack(0, None, 3).state, REFUSED);
        let answer = unpack(0, Some(&STORED), 3);
        assert_eq!((answer.length, answer.state), (3, DONE));
        assert!(free(answer.id));
    }

    #[test]
    fn base64_fills_three_bytes_per_group_including_padding() {
        let mut output = [0; 7];
        for length in 5..=7 {
            assert_eq!(
                unpack_into(3, b"YWJjZA==", &mut output[..length]),
                length == 6
            );
        }
        assert_eq!(&output[..6], b"abcd\0\0");
        for text in [
            b"YWJjZA=".as_slice(),
            b"YWJjZB==",
            b"YWJjZA==A",
            b"YW=jZA==",
        ] {
            assert!(!unpack_into(3, text, &mut output[..6]));
        }
    }
}
