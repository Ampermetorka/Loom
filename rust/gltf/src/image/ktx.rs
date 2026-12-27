use super::*;
const MODES: [[usize; 8]; 19] = [
    [4, 15, 3, 1, 1, 4, 6, 3],
    [6, 15, 3, 1, 1, 2, 8, 1],
    [5, 15, 3, 2, 1, 3, 4, 1],
    [5, 15, 3, 3, 1, 2, 2, 3],
    [5, 15, 3, 2, 1, 2, 3, 5],
    [5, 15, 3, 1, 1, 3, 8, 1],
    [5, 15, 3, 1, 2, 2, 5, 5],
    [5, 15, 3, 2, 1, 2, 3, 5],
    [5, 0, 4, 1, 1, 1, 8, 1],
    [5, 23, 4, 2, 1, 2, 4, 1],
    [3, 17, 4, 1, 1, 4, 4, 3],
    [2, 17, 4, 1, 2, 2, 4, 3],
    [3, 17, 4, 1, 1, 3, 6, 3],
    [5, 23, 4, 1, 2, 1, 8, 1],
    [5, 23, 4, 1, 1, 2, 8, 1],
    [7, 23, 2, 1, 1, 4, 8, 1],
    [6, 23, 2, 2, 1, 2, 8, 1],
    [6, 23, 2, 1, 2, 2, 8, 1],
    [4, 15, 3, 1, 1, 5, 5, 1],
];
const CODES: [usize; 19] = [
    1, 53, 29, 3, 19, 11, 27, 7, 23, 15, 2, 0, 6, 31, 13, 5, 21, 37, 9,
];
const PATTERNS: [u32; 61] = [
    0x0, 0x50505050, 0x40404040, 0x1010101, 0x54505040, 0x5151555, 0x55545450, 0x10515, 0x1051555,
    0x50400000, 0x105, 0x55544000, 0x1155555, 0x115, 0x5555, 0x55555500, 0x555555, 0x55551501,
    0x40545555, 0x405054, 0x4050, 0x15050100, 0x50545555, 0x15050501, 0x404050, 0x50545455,
    0x14141414, 0x55000055, 0x11111111, 0x550055, 0x5145041, 0x5500, 0x10101010, 0x10505,
    0x50504000, 0x55005555, 0x4040404, 0x55555040, 0x50505054, 0x5500005, 0x5454, 0x15150000,
    0x5000005, 0x5054, 0x55554000, 0x14555555, 0x1050505, 0x1015555, 0x1051450, 0x5455, 0xa5a50000,
    0xaa005555, 0xaa000055, 0xaa55, 0x25252525, 0x94949494, 0x58585858, 0x56560202, 0x92929292,
    0x55aa0055, 0xa05050a0,
];
const SHARES: [Shares; 16] = shares_of([
    [0, 64, 0, 64],
    [0, 21, 43, 64],
    [0, 9, 18, 27],
    [37, 46, 55, 64],
    [0, 4, 8, 12],
    [17, 21, 25, 29],
    [35, 39, 43, 47],
    [52, 56, 60, 64],
    [0, 2, 4, 6],
    [8, 10, 12, 14],
    [16, 18, 20, 22],
    [24, 26, 28, 30],
    [34, 36, 38, 40],
    [42, 44, 46, 48],
    [50, 52, 54, 56],
    [58, 60, 62, 64],
]);
const NUMBERS: [u8; 128] = {
    let mut numbers = [MODES.len() as u8; 128];
    let mut start = 0;
    while start < numbers.len() {
        let mut mode = 0;
        while mode < MODES.len() {
            if start & ((1 << MODES[mode][0]) - 1) == CODES[mode] {
                numbers[start] = mode as u8;
                break;
            }
            mode += 1
        }
        start += 1
    }
    numbers
};
const LEVELS: [[u8; 256]; 19] = {
    let mut levels = [[0; 256]; 19];
    let mut mode = 0;
    while mode < MODES.len() {
        let [.., bits, base] = MODES[mode];
        let mut code = 0;
        while code < base << bits {
            levels[mode][code] = level(bits, base, code & ((1 << bits) - 1), code >> bits);
            code += 1
        }
        mode += 1
    }
    levels
};
const fn level(bits: usize, base: usize, value: usize, digit: usize) -> u8 {
    if base == 1 {
        return match bits {
            4 => value * 17,
            5 => (value << 3) | (value >> 2),
            _ => value,
        } as u8;
    }
    let h = value >> 1;
    let mask = if value & 1 == 1 { 511 } else { 0 };
    let (factor, spread) = match bits {
        2 => (93, h << 8 | h << 4 | h << 2 | h << 1),
        3 => (26, h << 7 | h << 1 | h >> 1),
        4 => (22, h << 6 | h),
        5 => (6, h << 5 | h >> 3),
        _ => (5, h << 4 | h >> 4),
    };
    ((mask & 128) | (((digit * factor + spread) ^ mask) >> 2)) as u8
}
fn digits<const BASE: u64, const GROUP: usize>(mut fields: u64, width: usize, digits: &mut [u64]) {
    for group in digits.chunks_mut(GROUP) {
        let mut packed = fields & ((1 << width) - 1);
        fields >>= width;
        for digit in group {
            *digit = packed % BASE;
            packed /= BASE
        }
    }
}
fn uastc(data: &[u8; 16]) -> Option<Block> {
    let bits = u128::from_le_bytes(*data);
    match NUMBERS[usize::from(data[0] & 127)] {
        0 => uastc_block::<0>(bits),
        1 => uastc_block::<1>(bits),
        2 => uastc_block::<2>(bits),
        3 => uastc_block::<3>(bits),
        4 => uastc_block::<4>(bits),
        5 => uastc_block::<5>(bits),
        6 => uastc_block::<6>(bits),
        7 => uastc_block::<7>(bits),
        8 => Some([((bits >> 5) as u32).to_le_bytes(); 16]),
        9 => uastc_block::<9>(bits),
        10 => uastc_block::<10>(bits),
        11 => uastc_block::<11>(bits),
        12 => uastc_block::<12>(bits),
        13 => uastc_block::<13>(bits),
        14 => uastc_block::<14>(bits),
        15 => uastc_block::<15>(bits),
        16 => uastc_block::<16>(bits),
        17 => uastc_block::<17>(bits),
        18 => uastc_block::<18>(bits),
        _ => None,
    }
}
fn uastc_block<const MODE: usize>(bits: u128) -> Option<Block> {
    let [header, hint, channels, sets, planes, width, size, base] = MODES[MODE];
    let mut at = header + hint;
    let mut take = |n: usize| {
        let v = (bits >> at) as u64 & ((1 << n) - 1);
        at += n;
        v
    };
    let (from, to, place) = match sets {
        1 => (0, 1, 0),
        3 => (50, 61, take(4)),
        _ if MODE == 7 => (31, 50, take(5)),
        _ => (1, 31, take(5)),
    };
    let pattern = *PATTERNS[from..to].get(place as usize)?;
    let second = if channels == 2 {
        3
    } else if planes == 2 {
        take(2)
    } else {
        0
    };
    let mut parts = [0; 18];
    let count = sets * channels * 2;
    let used = &mut parts[..count];
    match base {
        3 => digits::<3, 5>(take(count / 5 * 8 + [0, 2, 4, 5, 7][count % 5]), 8, used),
        5 => digits::<5, 3>(take(count / 3 * 7 + [0, 3, 5][count % 3]), 7, used),
        _ => {}
    }
    let mut values = (bits >> at) as u64;
    at += count * size;
    let lanes = if channels == 2 {
        [0x0001_0001_0001, 1 << 48, 0, 0]
    } else {
        [1, 1 << 16, 1 << 32, 1 << 48]
    };
    let mut ends = [[if channels == 3 { 255 << 48 } else { 0 }; 2]; 4];
    for (set, digits) in ends.iter_mut().zip(used.chunks_exact(channels * 2)) {
        for (lane, digits) in lanes.iter().zip(digits.as_chunks::<2>().0) {
            for (end, digit) in set.iter_mut().zip(digits) {
                let code = (values & ((1 << size) - 1) | digit << size) as u8;
                values >>= size;
                *end |= u64::from(LEVELS[MODE][usize::from(code)]) * lane
            }
        }
    }
    let first = |set: u32| {
        let other = pattern ^ set * 0x5555_5555;
        1 << ((!(other | other >> 1) & 0x5555_5555).trailing_zeros() / 2)
    };
    let anchors = if planes == 2 {
        3
    } else {
        (0..sets as u32).fold(0, |all, set| all | first(set))
    };
    let indices = spaced(bits >> at, anchors, width);
    let rows = 1 << width >> 2;
    let shares = &SHARES[rows..(rows * 2).max(1)];
    if planes == 1 {
        let colors = mixes::<true>(&ends[..sets], shares);
        return Some(paint(&colors, pattern, indices, width, width));
    }
    let lane = 16 * second;
    let [mut block, other] = [(!(255 << lane), 0), (255 << lane, width)].map(|(kept, from)| {
        let colors = mixes::<true>(&[ends[0].map(|end: u64| end & kept)], shares);
        paint(&colors, 0, indices >> from, width, 2 * width)
    });
    join(&mut block, other);
    Some(block)
}
pub(super) const MAGIC: &[u8] = b"\xabKTX 20\xbb\r\n\x1a\n";
fn range(src: &[u8], at: usize) -> Option<&[u8]> {
    if word(src, at + 4)? != 0 || word(src, at + 12)? != 0 {
        return None;
    }
    src.get(word(src, at)?..)?.get(..word(src, at + 8)?)
}
pub(super) fn decode(src: &[u8], options: Options, alpha: bool) -> Option<Image> {
    let get = |n| word(src, n);
    let mut w = get(20)?;
    let mut h = get(24)?;
    let count = get(40)?.max(1);
    if get(12)? != 0
        || !(1..=16384).contains(&w)
        || !(1..=16384).contains(&h)
        || get(28)? != 0
        || get(32)? > 1
        || get(36)? != 1
        || count > w.max(h).ilog2() as usize + 1
        || src.len() < 80 + count * 24
    {
        return None;
    }
    let desc = src.get(get(48)?..)?.get(..get(52)?)?.get(4..)?;
    let size = u16::from_le_bytes(*desc.get(6..)?.first_chunk()?) as usize;
    if word(desc, 0)? != 0 || size < 40 || size > desc.len() {
        return None;
    }
    let channels = (size - 24) / 16;
    let mut chosen = 0;
    let max = options.limits.texture_dimension;
    while chosen + 1 < count && w.max(h) / 2 >= max {
        chosen += 1;
        w = (w / 2).max(1);
        h = (h / 2).max(1)
    }
    if w * h > options.source_pixels {
        return None;
    }
    let entry = 80 + chosen * 24;
    let packed = range(src, entry)?;
    if get(entry + 20)? != 0 {
        return None;
    }
    match (desc[8], get(44)?) {
        (163, 1) if channels <= 2 => {
            let mut slices = etc::Decoder::new(
                range(src, 64)?,
                packed,
                chosen,
                count,
                channels == 2,
                w.div_ceil(4),
            )?;
            let swap = channels == 2 && desc[27] & 15 == 3 && desc[43] & 15 == 4;
            blocks(w, h, max, alpha, swap, || slices.next())
        }
        (166, scheme @ (0 | 2)) => {
            let length = w.div_ceil(4) * h.div_ceil(4) * 16;
            if get(entry + 16)? != length {
                return None;
            }
            let raw;
            let data = if scheme == 0 {
                packed
            } else {
                raw = loom_wire_bytes::decode_zstandard(packed, length)?;
                &raw
            };
            if data.len() != length {
                return None;
            }
            let mut rows = data.as_chunks::<16>().0.iter();
            blocks(
                w,
                h,
                max,
                alpha,
                channels == 1 && desc[27] & 15 == 5,
                || uastc(rows.next()?),
            )
        }
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mip_levels_match_khronos() {
        let fixtures = include_str!("../../tests/fixtures/ktx2.txt");
        let mut count = 0;
        for line in fixtures.lines().filter(|s| s.contains("Sample(name: \"")) {
            let encoded = line
                .split_once("ktx: \"")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap();
            let bytes = loom_wire_bytes::decode_base64(encoded.as_bytes()).unwrap();
            let checksums = line
                .split_once("checksums: [")
                .unwrap()
                .1
                .split(']')
                .next()
                .unwrap();
            let side = word(&bytes, 20).unwrap().max(word(&bytes, 24).unwrap());
            for (level, hex) in checksums.split(", ").enumerate() {
                let expected = u32::from_str_radix(hex.trim_start_matches("0x"), 16).unwrap();
                let mut options = Options::from(loom_model_payload::Limits::UNTRUSTED);
                options.limits.texture_dimension = (side >> level).max(1);
                let mut img = decode(&bytes, options, true).unwrap();
                assert_eq!(img.width, (word(&bytes, 20).unwrap() >> level).max(1));
                assert_eq!(img.height, (word(&bytes, 24).unwrap() >> level).max(1));
                if line.contains("name: \"gray\"") {
                    for p in img.pixels.chunks_exact_mut(4) {
                        assert_eq!(&p[1..], &[p[0], p[0], 255]);
                        p[1] = 0;
                        p[2] = 0;
                    }
                }
                assert_eq!(loom_wire_bytes::crc32(&img.pixels), expected);
                count += 1
            }
        }
        assert!(count >= 5)
    }
}
