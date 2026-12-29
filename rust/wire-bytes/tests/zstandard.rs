#![forbid(unsafe_code)]

use loom_wire_bytes::{
    ROOM, crc32, decode_base64, decode_zstandard, decode_zstandard_into, xxhash64,
};

const FRAMES: &[(usize, u32, &str)] = &[
    (170, 0x12F4_6173, "KLUv/aSqAAAATAAAFQIeAVQSAg0KrAAAKTUFCJBizsXLHFdgovpwi5xc2QUBCwIASxPID94="),
    (57, 0x00FC_39C7, "KLUv/YRWOQAAAMwAAPEaBqBggmbB8ndgTKDDAQIBgRSkQEMgoIQxAAB9fX0aGhrxLr/N"),
    (75, 0xD3D0_4687, "KLUv/cRASwAAAAAAAAAEAQAZVA0gQBIZH6YAfAAIIBSEyMENyUJXqAEQAHMBMECwrnUAABBL7AT8PEEMYBcgA7wChrwdlw=="),
    (31, 0x244B_FCCB, "KLUv/SQfRAAACK8BVAECCwQIAABqeQAA2SgurLscp3I2hXt8iqnfYCkilQ=="),
    (396, 0xDB5E_77C0, "KLUv/UQFjAAkAAClAtoAFQIAYkIHjhEREREREREQSu+34/ix8bEk7GTc9xoTL2rjwgEDqNQqgFWB/+cfE1BgoH8U4P//f1oFsOofTJWXHAghD0AC6/YfPw=="),
    (2031, 0xFA07_29DA, "KLUv/WTvBns/AJDAP9iw"),
    (215, 0x58AD_F296, "KLUv/eTXAAAAAAAAAAAAACQCAEYEChOwJRkO+AiHYRgGoA9ANUmS5BQ/AwAEAAMAN/8fz25WB/vOnz+jdwMCqBTgfwIG3H8TGJh/FKCAAX//AfQDgCFADQEAg8cF//udYW0JO7/WLdeX4b//H/7XvTv5eAEBXBYFdgACE8KyhQ=="),
    (203, 0xF09B_EF1D, "KLUv/cRQywAAAAAAAABkAQDqA4gAD8AlHf+u/x+4ulTxqwPFLAMAAwADAF//B/vfDf/zC+X+BwFUFgQPjFIAANR9AQDeAgAJABOwJRkOgMOw4+AwTKcOw9RDklRoAgADAAMA/XezFzn3zQH/AwFUFAAoRsqDOfQ="),
    (198, 0xC3F6_6C76, "KLUv/YRbxgAAAJwBALQCPH3YIle7AEhtkNaz/01LvDM+Q9YS0a6xUO0tcpAl/HDtJYTV3hHiVYLTvwFUFgIllAIDAEhKAAAoAAAACQAAgCm53jY="),
    (165, 0x97DA_14E4, "KLUv/YQFpQAAAFwBAFJDBAnwGQM/0S/FDwr////v//3/BqhgmkWLBxB6dwdwwpceFBgUay8U8IbVAADXQwQDAAMAAwD//wH//wH/Kx/7fwFUCgUILTX8TYM="),
    (272, 0x0C84_4711, "KLUv/YQcEAEAAAAAAAAAAAQCAI4KQAoACeDpaNGqEQBwPgYABgAHAO///+/7P//9t///P9v3/4/bfwfv9///3n8CKBOwgf8UMGD+AxIAyglgIAX1AACLBVAAAwADAAQA//9///9/9x3/B3/f/wEBVAAGAkZGbu7p"),
    (208, 0xF116_D5F2, "KLUv/eTQAAAAAAAAAJQBANYDChOgpSDpo/7/2ev+f16s/+8bd2hUAwAEAAMAd/8H+3DoDs9/HolecwEBVBgEAP0B7QEAbwbABgAFAAUABgBfN+Pr6d9c/9UOCeutj5ej3zjW9RcCqBTgfwIGfP8BE7CB/xSAgAH//89/NrIuABgCBKpZ2gE="),
    (482, 0xC3C5_FB4F, "KLUv/cQu4gEAAAAAAADlBQAJp4CPqOAPIMQYpHIPcNsaRuSDxE0HSWGxwgBM4dtfbVcYRSQKpgKl4CM6AglyxdvhEuzGGyzygiQtTHAGYQ/OaX0vycfXj38Ew11kcB5O+d+658p3hnBsMMfoIVoNXTjuzA0Q7CmZmYEf9WoXgSfb03XEGZC2IAYOgCN71BD6JvaJTgZbc7bksfUAjPWijbtwsiADUW4yqZb1qdEt3KHQ1ANNsCZzKQLcnh0t7hy5iXFh9EhgsVAxBpBLAeyV31c="),
    (42580, 0x2A65_BA58, "KLUv/eRUpgAAAAAAADUBAN1CCqkCqBSAgAH///sfE1Bg4PsHFOD//38DBvAfcUm0Lf4AMAAQnVuy3g=="),
];

const CELLS_FRAME: &str =
    "KLUv/QRorQEAAkYMF8CnNdB779Yz/27N37a1sn8YDMNDKHYKV1+O/F5cOPsrT378bpz48ODA29fT0c/NBwB9prF0";

fn cells() -> Vec<u8> {
    (0..96u32)
        .map(|i| if i % 4 == 0 { (i * i / 16) as u8 } else { 0 })
        .collect()
}

fn bytes(text: &str) -> Vec<u8> {
    decode_base64(text.as_bytes()).unwrap()
}

fn little(value: u64, count: usize) -> Vec<u8> {
    value.to_le_bytes()[..count].to_vec()
}

fn block(kind: u8, size: usize, content: &[u8], is_last: bool) -> Vec<u8> {
    let header = ((size as u64) << 3) | (u64::from(kind) << 1) | u64::from(is_last);
    [&little(header, 3), content].concat()
}

fn compressed(content: &[u8], is_last: bool) -> Vec<u8> {
    block(2, content.len(), content, is_last)
}

fn frame(descriptor: u8, header: &[u8], blocks: &[u8]) -> Vec<u8> {
    [&[0x28, 0xB5, 0x2F, 0xFD, descriptor], header, blocks].concat()
}

fn default_frame(blocks: &[u8]) -> Vec<u8> {
    frame(0, &[0x58], blocks)
}

#[test]
fn reads_every_kind_of_block() {
    for &(size, checksum, text) in FRAMES {
        let input = bytes(text);
        let output = decode_zstandard(&input, size).expect(text);
        assert_eq!(crc32(&output), checksum, "{text}");
        let mut into = vec![0xAA; size + ROOM];
        decode_zstandard_into(&input, &mut into).expect(text);
        assert_eq!(&into[..size], output.as_slice(), "{text}");
    }
    assert_eq!(decode_zstandard(&bytes(CELLS_FRAME), 96), Some(cells()));
}

#[test]
fn reads_a_slice_of_a_larger_file() {
    let input = [&[1, 2, 3][..], &bytes(CELLS_FRAME), &[4, 5]].concat();
    assert_eq!(
        decode_zstandard(&input[3..input.len() - 2], 96),
        Some(cells())
    );
}

#[test]
fn joins_frames_and_skips_user_data() {
    let note = [&little(0x184D_2A50, 4)[..], &little(5, 4), b"hello"].concat();
    let empty = [&little(0x184D_2A5F, 4)[..], &little(0, 4)].concat();
    let input = bytes(CELLS_FRAME);
    let joined = [&note[..], &input, &empty, &input, &note].concat();
    let double = [cells(), cells()].concat();
    assert_eq!(decode_zstandard(&joined, 192), Some(double));
    assert_eq!(decode_zstandard(&note, 0), Some(Vec::new()));
    assert_eq!(decode_zstandard(&note[..note.len() - 1], 0), None);
    assert_eq!(decode_zstandard(&[], 0), None);
}

#[test]
fn reads_long_literal_headers() {
    let literals: Vec<u8> = (0..5000usize).map(|i| (i * 7) as u8).collect();
    let raw_content = [&little((5000 << 4) | (3 << 2), 3)[..], &literals, &[0]].concat();
    assert_eq!(
        decode_zstandard(&default_frame(&compressed(&raw_content, true)), 5000),
        Some(literals)
    );
    let rle_content = [&little((5000 << 4) | (3 << 2) | 1, 3)[..], &[9, 0]].concat();
    assert_eq!(
        decode_zstandard(&default_frame(&compressed(&rle_content, true)), 5000),
        Some(vec![9; 5000])
    );
}

#[test]
fn matches_the_hash_of_the_specification() {
    assert_eq!(xxhash64(b""), 0xEF46_DB37_51D8_E999);
    assert_eq!(xxhash64(b"abc"), 0x44BC_2CF5_AD77_0999);
    assert_eq!(
        xxhash64(&b"xNobody inspects the spammish repetition"[1..40]),
        0xFBCE_A83C_8A37_8BF1
    );
}

#[test]
fn refuses_other_sizes_truncation_and_trailing_bytes() {
    for &(size, _, text) in FRAMES {
        let input = bytes(text);
        for other in [0, size - 1, size + 1, i64::MAX as usize, usize::MAX] {
            assert_eq!(decode_zstandard(&input, other), None, "{text} {other}");
        }
        for length in 0..input.len() {
            assert_eq!(
                decode_zstandard(&input[..length], size),
                None,
                "{text} {length}"
            );
        }
        let mut with_tail = input.clone();
        with_tail.push(0);
        assert_eq!(decode_zstandard(&with_tail, size), None, "{text}");
    }
}

#[test]
fn damage_never_changes_the_content_unnoticed_on_a_small_stack() {
    let samples: Vec<(usize, u32, Vec<u8>)> = FRAMES
        .iter()
        .filter(|&&(size, _, _)| size < 1000)
        .map(|&(size, checksum, text)| (size, checksum, bytes(text)))
        .collect();
    let handle = std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(move || {
            for (size, checksum, input) in samples {
                for index in 0..input.len() {
                    for bit in 0..8 {
                        let mut damaged = input.clone();
                        damaged[index] ^= 1 << bit;
                        let Some(output) = decode_zstandard(&damaged, size) else {
                            continue;
                        };
                        assert_eq!(
                            crc32(&output),
                            checksum,
                            "byte {index} bit {bit} of {size}"
                        );
                    }
                }
            }
        })
        .unwrap();
    handle.join().unwrap();
}

#[test]
fn stated_sizes_do_not_replace_the_real_size() {
    let content = vec![7u8; 400];
    let blocks = block(1, 400, &[7], true);
    assert_eq!(decode_zstandard(&default_frame(&blocks), 400), Some(content.clone()));
    for (descriptor, width) in [(0x40u8, 2usize), (0x80, 4), (0xC0, 8)] {
        for stated in [256usize, 399, 400, 401, 65_791] {
            let value = if width == 2 { stated - 256 } else { stated } as u64;
            let header = [&[0x58][..], &little(value, width)].concat();
            let input = frame(descriptor, &header, &blocks);
            let mut expecteds = vec![400];
            if stated != 400 {
                expecteds.push(stated);
            }
            for expected in expecteds {
                let want = (stated == 400 && expected == 400).then(|| content.clone());
                assert_eq!(
                    decode_zstandard(&input, expected),
                    want,
                    "{width} bytes state {stated} expected {expected}"
                );
            }
        }
    }
    for stated in [1u64 << 60, i64::MAX as u64, u64::MAX] {
        let input = frame(0xE0, &little(stated, 8), &blocks);
        for expected in [400, stated as usize] {
            assert_eq!(decode_zstandard(&input, expected), None);
        }
    }
}

#[test]
fn small_files_unpack_to_exactly_the_expected_size() {
    let window = 1usize << 17;
    let repeated = block(1, window, &[5], false);
    let matched = compressed(&[1 << 3, 6, 1, 0x54, 1, 0, 52, 0xFC, 0xFF, 1], false);
    for (part, byte) in [(&repeated, 5u8), (&matched, 6)] {
        let mut blocks = Vec::new();
        for _ in 0..63 {
            blocks.extend_from_slice(part);
        }
        blocks.extend_from_slice(&block(0, 0, &[], true));
        let input = default_frame(&blocks);
        assert!(input.len() < 1024);
        assert_eq!(
            decode_zstandard(&input, 63 * window),
            Some(vec![byte; 63 * window])
        );
        for expected in [0, window, 63 * window - 1, 63 * window + 1] {
            assert_eq!(decode_zstandard(&input, expected), None);
        }
    }
    let oversized = default_frame(&compressed(
        &[1 << 3, 6, 1, 0x54, 1, 0, 52, 0xFD, 0xFF, 1],
        true,
    ));
    assert_eq!(decode_zstandard(&oversized, window + 1), None);
}

#[test]
fn reserves_memory_for_real_data_only() {
    let expected = 1usize << 34;
    let filler = [
        &little(0x184D_2A50, 4)[..],
        &little(1 << 19, 4),
        &vec![0u8; 1 << 19],
    ]
    .concat();
    let short = block(1, 4, &[0], true);
    let header_huge = [&[0x58][..], &little(expected as u64, 8)].concat();
    for start in [
        default_frame(&short),
        frame(0xC0, &header_huge, &short),
        default_frame(&[]),
        Vec::new(),
    ] {
        let input = [&start[..], &filler].concat();
        assert_eq!(decode_zstandard(&input, expected), None);
    }
}

#[test]
fn reads_many_small_frames_and_skipped_ones() {
    let skipped = [&little(0x184D_2A5A, 4)[..], &little(1, 4), &[9]].concat();
    let part = [
        &bytes(CELLS_FRAME)[..],
        &skipped,
        &default_frame(&block(0, 0, &[], true)),
    ]
    .concat();
    let input = part.repeat(500);
    assert_eq!(decode_zstandard(&input, 500 * 96), Some(cells().repeat(500)));
    for expected in [499 * 96, 500 * 96 - 1, 500 * 96 + 1] {
        assert_eq!(decode_zstandard(&input, expected), None);
    }
    for size in [2u64, 1 << 31, 0xFFFF_FFFF] {
        let bad = [&little(0x184D_2A50, 4)[..], &little(size, 4), &[0]].concat();
        assert_eq!(decode_zstandard(&bad, 0), None);
    }
}

#[test]
fn refuses_what_the_specification_forbids() {
    let zeros = block(1, 4, &[0], true);
    assert_eq!(decode_zstandard(&default_frame(&zeros), 4), Some(vec![0; 4]));
    assert_eq!(
        decode_zstandard(&frame(0x01, &[0x58, 0], &zeros), 4),
        Some(vec![0; 4])
    );
    let mut wrong_magic = default_frame(&zeros);
    wrong_magic[0] = 0x27;
    let lits_above_window = [&little((1025 << 4) | (3 << 2) | 1, 3)[..], &[9, 0]].concat();
    let cases: &[(&str, Vec<u8>, usize)] = &[
        ("reserved header bit", frame(0x08, &[0x58], &zeros), 4),
        ("dictionary", frame(0x01, &[0x58, 7], &zeros), 4),
        ("other magic number", wrong_magic, 4),
        ("wrong content size", frame(0x20, &[5], &zeros), 4),
        ("reserved block", default_frame(&block(3, 4, &[0], true)), 4),
        ("block above the window", frame(0, &[0], &block(1, 1025, &[0], true)), 1025),
        ("block above 128 KB", default_frame(&block(1, 131_073, &[0], true)), 131_073),
        (
            "literals above the window",
            frame(0, &[0], &compressed(&lits_above_window, true)),
            1025,
        ),
        ("no sequence count", default_frame(&compressed(&[1 << 3, 65], true)), 1),
        ("bytes after zero sequences", default_frame(&compressed(&[1 << 3, 65, 0, 0], true)), 1),
        ("no tree to repeat", default_frame(&compressed(&[0x13, 0x40, 0, 1, 0], true)), 1),
        ("no tables to repeat", default_frame(&compressed(&[1 << 3, 65, 1, 0xFC, 1], true)), 4),
        ("reserved sequence bits", default_frame(&compressed(&[1 << 3, 65, 1, 0x55, 1, 0, 0, 1], true)), 4),
        ("length code above the last", default_frame(&compressed(&[1 << 3, 65, 1, 0x54, 36, 0, 0, 1], true)), 4),
        ("offset before the frame", default_frame(&compressed(&[1 << 3, 65, 1, 0x54, 1, 2, 0, 5], true)), 4),
        ("offset of zero", default_frame(&compressed(&[0, 1, 0x54, 0, 1, 0, 3], true)), 3),
    ];
    for (name, input, size) in cases {
        assert_eq!(decode_zstandard(input, *size), None, "{name}");
    }
    assert_eq!(
        decode_zstandard(&default_frame(&compressed(&[1 << 3, 65, 1, 0x54, 1, 0, 0, 1], true)), 4),
        Some(vec![65, 65, 65, 65])
    );
}
