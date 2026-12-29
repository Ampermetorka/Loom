#![forbid(unsafe_code)]

use loom_wire_bytes::{
    ROOM, adler32, crc32, decode_base64, inflate_raw, inflate_raw_into, inflate_zlib,
    inflate_zlib_into,
};

const STORED: &str = "eAEBYACf/wAAAAABAAAABAAAAAkAAAAQAAAAGQAAACQAAAAxAAAAQAAAAFEAAABkAAAAeQAAAJAAAACpAAAAxAAAAOEAAAAAAAAAIQAAAEQAAABpAAAAkAAAALkAAADkAAAAEQAAABuvB+U=";
const FIXED: &str = "eAFjYGBgYARiFiDmBGIBIJYEYhUgNgRiByAOBOIUIK4E4glAvBKIjwDxQwYIUARiFyDOhMrvBOInQCwIxAAbrwfl";
const DYNAMIC: &str = "eAEFwTERgCAAAMD3jsVNR0fuLEADBgvQgcUItqAGEdwp4p1B+IcFASs2HDiRkFFQ8aChY+ADRFy40fDix44JG68H5Q==";
const ZEROS: &str = "eNpjYBgFo2AUDHcAAAPoAAE=";
const LONG_CODES: &str = "eAHt7gGCJEmSJEm+DZBY1Dyyevb/z7mPHCCxqHlk9exq977f37///vd//+//0+59v79///3v//7f//f//wft3vf7+/ff//7v//1/////A+3e9/v799///u///X////8HtHvf7+/ff//7v//3//3/+/8BITY8Xw==";

fn cells() -> Vec<u8> {
    (0..96u32)
        .map(|index| if index % 4 == 0 { (index * index / 16) as u8 } else { 0 })
        .collect()
}

fn bytes(text: &str) -> Vec<u8> {
    decode_base64(text.as_bytes()).unwrap()
}

#[test]
fn reads_stored_fixed_and_dynamic_blocks() {
    let want = cells();
    for text in [STORED, FIXED, DYNAMIC] {
        let stream = bytes(text);
        assert_eq!(inflate_zlib(&stream, 96), Some(want.clone()));
        let mut buf = vec![0xAA; 96 + ROOM];
        assert!(inflate_zlib_into(&stream, &mut buf).is_some());
        assert_eq!(&buf[..96], want.as_slice());
    }
}

#[test]
fn repeats_that_overlap_their_source() {
    assert_eq!(inflate_zlib(&bytes(ZEROS), 1000), Some(vec![0; 1000]));
}

#[test]
fn rejects_other_sizes_truncation_and_trailing_bytes() {
    for text in [STORED, FIXED, DYNAMIC] {
        let stream = bytes(text);
        for expected in [0, 95, 97, i64::MAX as usize, usize::MAX] {
            assert_eq!(inflate_zlib(&stream, expected), None);
        }
        for length in 0..stream.len() {
            assert_eq!(inflate_zlib(&stream[..length], 96), None);
        }
        let mut with_tail = stream.clone();
        with_tail.push(0);
        assert_eq!(inflate_zlib(&with_tail, 96), None);
    }
}

#[test]
fn rejects_broken_codes_and_distances() {
    let cases: &[&[u8]] = &[
        &[0x07],
        &[0x01, 1, 0, 0, 0, 7],
        &[0x03, 0x02, 0x00, 0x00],
        &[0xFD, 0xFF, 0xFF, 0xFF],
        &[0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ];
    for body in cases {
        assert_eq!(inflate_raw(body, 4), None, "{body:?}");
    }
}

#[test]
fn block_without_distances_cannot_use_codes_of_previous_block() {
    let mut stream: [u8; 29] = [
        0x0C, 0xE0, 0x01, 0x09, 0x00, 0x00, 0x00, 0x80, 0x20, 0x6C, 0xF3, 0xFF, 0xA9, 0xD2, 0x6A,
        0x00, 0x0F, 0x48, 0x00, 0x00, 0x00, 0x00, 0x04, 0x61, 0x9B, 0xFF, 0x4F, 0x95, 0x16,
    ];
    assert_eq!(inflate_raw(&stream, 8), Some(vec![65; 8]));
    stream[27] = 0x15;
    assert_eq!(inflate_raw(&stream, 8), None);
}

#[test]
fn damaged_streams_get_the_answers_recorded_from_zlib() {
    let recorded: &[(&str, usize, &[usize], u32)] = &[
        (STORED, 96, &[19, 20, 21, 22, 23], 0x6EF0_E244),
        (FIXED, 96, &[495], 0x85A7_2BA8),
        (DYNAMIC, 96, &[294, 298, 500, 501, 502, 503], 0x5760_F331),
        (
            ZEROS,
            1000,
            &[47, 59, 60, 72, 73, 88, 89, 90, 91, 99, 100, 101, 102, 103],
            0x7F07_038B,
        ),
        (LONG_CODES, 1102, &[906, 907, 908, 909, 910, 911], 0x547D_B337),
    ];
    for &(text, expected, harmless, recorded_answers) in recorded {
        let stream = bytes(text);
        let whole = inflate_zlib(&stream, expected).unwrap();
        let mut answers = Vec::new();
        for bit in 0..stream.len() * 8 {
            let mut damaged = stream.clone();
            damaged[bit / 8] ^= 1 << (bit % 8);
            let want = harmless.contains(&bit).then(|| whole.clone());
            assert_eq!(inflate_zlib(&damaged, expected), want, "bit {bit}");
            match inflate_raw(&damaged[2..damaged.len() - 4], expected) {
                Some(output) => {
                    answers.push(1);
                    answers.extend_from_slice(&output);
                }
                None => answers.push(0),
            }
        }
        assert_eq!(crc32(&answers), recorded_answers, "raw answers for {text}");
    }
}

#[test]
fn reads_empty_streams_and_rejects_damaged_empty_streams() {
    let empty_fixed: &[u8] = &[0x03, 0x00];
    let empty_stored: &[u8] = &[0x01, 0x00, 0x00, 0xFF, 0xFF];
    for body in [empty_fixed, empty_stored] {
        assert_eq!(inflate_raw(body, 0), Some(Vec::new()));
        assert_eq!(inflate_raw(body, 1), None);
        let mut with_tail = body.to_vec();
        with_tail.push(0);
        assert_eq!(inflate_raw(&with_tail, 0), None);
        assert_eq!(inflate_raw(&body[..body.len() - 1], 0), None);
    }
    assert_eq!(inflate_raw(&[], 0), None);
    let empty_zlib: &[u8] = &[0x78, 0x01, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    assert_eq!(inflate_zlib(empty_zlib, 0), Some(Vec::new()));
    assert_eq!(inflate_zlib(empty_zlib, 1), None);
    assert_eq!(inflate_zlib(&[0x78, 0x01, 0x03, 0x00, 0x00, 0x00, 0x00, 0x02], 0), None);
    let mut zlib_tail = empty_zlib.to_vec();
    zlib_tail.push(0);
    assert_eq!(inflate_zlib(&zlib_tail, 0), None);
}

#[test]
fn checksums_match_known_values() {
    let digits = b"123456789";
    assert_eq!(crc32(digits), 0xCBF4_3926);
    assert_eq!(adler32(digits), 0x091E_01DE);
    assert_eq!(adler32(&[]), 1);
    let long: Vec<u8> = (0..6000u32).map(|i| (i * i / 16) as u8).collect();
    assert_eq!(crc32(&long), 0xD941_FDF9);
    assert_eq!(adler32(&long), 0x9B95_333C);
}

struct FixedWriter {
    bytes: Vec<u8>,
    used: usize,
}

impl FixedWriter {
    fn new(is_last: bool) -> Self {
        let mut writer = Self { bytes: Vec::new(), used: 8 };
        writer.bits(if is_last { 0b011 } else { 0b010 }, 3);
        writer
    }

    fn bits(&mut self, value: usize, count: usize) {
        for index in 0..count {
            if self.used == 8 {
                self.bytes.push(0);
                self.used = 0;
            }
            if (value >> index) & 1 == 1 {
                let last = self.bytes.len() - 1;
                self.bytes[last] |= 1u8 << self.used;
            }
            self.used += 1;
        }
    }

    fn code(&mut self, value: usize, count: usize) {
        for index in (0..count).rev() {
            self.bits((value >> index) & 1, 1);
        }
    }

    fn symbol(&mut self, value: usize) {
        match value {
            0..=143 => self.code(0x30 + value, 8),
            144..=255 => self.code(0x190 + value - 144, 9),
            256..=279 => self.code(value - 256, 7),
            _ => self.code(0xC0 + value - 280, 8),
        }
    }

    fn copy(&mut self, length_code: usize, extra: usize, extra_bits: usize, distance: usize) {
        self.symbol(length_code);
        self.bits(extra, extra_bits);
        let mut base = 1usize;
        let mut index = 0usize;
        loop {
            let more = (index / 2).saturating_sub(1);
            if distance < base + (1 << more) {
                self.code(index, 5);
                self.bits(distance - base, more);
                return;
            }
            base += 1 << more;
            index += 1;
        }
    }
}

#[test]
fn copies_of_every_distance_match_a_plain_copy() {
    let mut random = 7u64;
    let mut next = |limit: usize| -> usize {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((random >> 33) as usize) % limit
    };
    let lengths = [
        (257, 3, 0),
        (260, 6, 0),
        (262, 8, 0),
        (263, 9, 0),
        (264, 10, 0),
        (265, 11, 1),
        (273, 35, 3),
        (284, 227, 5),
        (285, 258, 0),
    ];
    for round in 0..20usize {
        let mut writer = FixedWriter::new(true);
        let mut expected = Vec::new();
        for step in 0..1500 {
            if step < 20 || next(3) == 0 {
                let byte = next(256) as u8;
                writer.symbol(usize::from(byte));
                expected.push(byte);
            } else {
                let (code, base, extra_bits) = lengths[next(lengths.len())];
                let extra = next((1 << extra_bits) - usize::from(code == 284));
                let max_dist = expected.len().min(if next(2) == 0 { 20 } else { 32_768 });
                let distance = 1 + next(max_dist);
                writer.copy(code, extra, extra_bits, distance);
                for _ in 0..base + extra {
                    let byte = expected[expected.len() - distance];
                    expected.push(byte);
                }
            }
        }
        writer.symbol(256);
        let pad = round % 9;
        let whole = [vec![9u8; pad], writer.bytes.clone()].concat();
        assert_eq!(inflate_raw(&whole[pad..], expected.len()), Some(expected.clone()));
        let mut into = vec![0xBB; expected.len() + ROOM];
        assert!(inflate_raw_into(&whole[pad..], &mut into).is_some());
        assert_eq!(&into[..expected.len()], expected.as_slice());
        assert_eq!(inflate_raw(&writer.bytes, expected.len() - 1), None);
        assert_eq!(
            inflate_raw(&writer.bytes[..writer.bytes.len() - 1], expected.len()),
            None
        );
    }
}

#[test]
fn long_copies_that_end_near_the_limit() {
    for distance in 1..=20usize {
        for rest in 0..12usize {
            let mut writer = FixedWriter::new(false);
            let mut expected: Vec<u8> = (0..20u8).map(|i| i + 1).collect();
            for &byte in &expected {
                writer.symbol(usize::from(byte));
            }
            writer.copy(285, 0, 0, distance);
            for _ in 0..258 {
                let byte = expected[expected.len() - distance];
                expected.push(byte);
            }
            for byte in 0..rest {
                writer.symbol(byte);
                expected.push(byte as u8);
            }
            for block_index in 1..=20 {
                writer.symbol(256);
                writer.bits(if block_index == 20 { 0b011 } else { 0b010 }, 3);
            }
            writer.symbol(256);
            assert_eq!(
                inflate_raw(&writer.bytes, expected.len()),
                Some(expected.clone()),
                "distance {distance}, {rest} bytes left"
            );
            assert_eq!(inflate_raw(&writer.bytes, expected.len() - 1), None);
        }
    }
}

#[test]
fn checksums_match_one_byte_at_a_time() {
    let bytes: Vec<u8> = (0..70_000usize)
        .map(|index| {
            if index > 40_000 {
                255
            } else {
                ((index.wrapping_mul(index)) >> 3) as u8
            }
        })
        .collect();
    let ranges = (0..34usize)
        .map(|i| i..(i * 2 + 5))
        .chain([0..0, 0..bytes.len(), 3..69_990, 40_001..bytes.len()]);
    for range in ranges {
        let slice = &bytes[range];
        let mut low = 1u32;
        let mut high = 0u32;
        let mut crc = !0u32;
        for &byte in slice {
            low = (low + u32::from(byte)) % 65_521;
            high = (high + low) % 65_521;
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    0xEDB8_8320 ^ (crc >> 1)
                } else {
                    crc >> 1
                };
            }
        }
        assert_eq!(adler32(slice), (high << 16) | low);
        assert_eq!(crc32(slice), !crc);
    }
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}
