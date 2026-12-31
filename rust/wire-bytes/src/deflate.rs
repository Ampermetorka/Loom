use crate::inflate::{LENGTHS, LONGEST_MATCH};

pub const BLOCK: usize = u16::MAX as usize;
const WINDOW: usize = 1 << 15;
const WORTH_COPYING: usize = 4;
const PATIENCE: usize = 64;
const PLACE_BITS: u32 = 14;

#[derive(Clone, Copy, Default)]
struct Code {
    bits: u64,
    width: u32,
}

impl Code {
    fn number(bits: usize, width: u32) -> Self {
        let bits = bits as u64 & ((1 << width) - 1);
        Self { bits, width }
    }

    fn reversed(bits: usize, width: u32) -> Self {
        Self::number(bits.reverse_bits() >> (usize::BITS - width), width)
    }

    fn symbol(symbol: usize) -> Self {
        match symbol {
            0..144 => Self::reversed(0x30 + symbol, 8),
            144..256 => Self::reversed(0x190 + symbol - 144, 9),
            256..280 => Self::reversed(symbol - 256, 7),
            _ => Self::reversed(0xC0 + symbol - 280, 8),
        }
    }

    fn copy(length: usize, distance: usize) -> Self {
        let place = LENGTHS.partition_point(|(base, _)| *base as usize <= length) - 1;
        let (base, extra) = LENGTHS[place];
        let offset = distance - 1;
        let offset_extra = offset.max(2).ilog2() - 1;
        Self::symbol(257 + place)
            .then(Self::number(length - base as usize, extra))
            .then(Self::reversed(
                2 * offset_extra as usize + (offset >> offset_extra),
                5,
            ))
            .then(Self::number(offset, offset_extra))
    }

    fn then(self, next: Self) -> Self {
        Self {
            bits: self.bits | next.bits << self.width,
            width: self.width + next.width,
        }
    }
}

struct Writer<'a> {
    output: &'a mut Vec<u8>,
    pending: Code,
}

impl Writer<'_> {
    fn put(&mut self, code: Code) {
        self.pending = self.pending.then(code);
        if self.pending.width >= 32 {
            self.output.extend((self.pending.bits as u32).to_le_bytes());
            self.pending.bits >>= 32;
            self.pending.width -= 32;
        }
    }

    fn put_plain(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.put(Code::symbol((*byte).into()));
        }
    }

    fn align(&mut self) {
        let Code { bits, width } = std::mem::take(&mut self.pending);
        self.output
            .extend(&bits.to_le_bytes()[..width.div_ceil(8) as usize]);
    }
}

fn plain_width(bytes: &[u8]) -> usize {
    let width = |byte: &u8| Code::symbol((*byte).into()).width as usize;
    bytes.iter().map(width).sum()
}

pub fn deflate(bytes: &[u8], output: &mut Vec<u8>) {
    let pending = Code::default();
    let mut writer = Writer { output, pending };
    let mut seen = vec![0; 1 << PLACE_BITS];
    let mut copies = Vec::new();
    for start in (0..bytes.len().max(1)).step_by(BLOCK) {
        let block = &bytes[..bytes.len().min(start + BLOCK)];
        let is_last = usize::from(block.len() == bytes.len());
        let (mut at, mut plain, mut width) = (start, start, 0);
        copies.clear();
        while let Some(word) = block.get(at..).and_then(|rest| rest.first_chunk()) {
            let hash = u32::from_le_bytes(*word).wrapping_mul(0x9E37_79B1) >> (32 - PLACE_BITS);
            let earlier = std::mem::replace(&mut seen[hash as usize], at);
            let mut length = 0;
            if (1..=WINDOW).contains(&(at - earlier)) {
                let pairs = block[at..].iter().zip(&block[earlier..]);
                let same = pairs.take_while(|(now, then)| now == then);
                length = same.take(LONGEST_MATCH).count();
            }
            if length < WORTH_COPYING {
                at += 1 + (at - plain) / PATIENCE;
                continue;
            }
            let copy = Code::copy(length, at - earlier);
            width += plain_width(&block[plain..at]) + copy.width as usize;
            copies.push((plain..at, copy));
            at += length;
            plain = at;
        }
        width += plain_width(&block[plain..]);
        let size = block.len() - start;
        if width < 8 * size {
            writer.put(Code::number(is_last | 0b010, 3));
            for (plain, copy) in &copies {
                writer.put_plain(&block[plain.clone()]);
                writer.put(*copy);
            }
            writer.put_plain(&block[plain..]);
            writer.put(Code::symbol(256));
        } else {
            writer.put(Code::number(is_last, 3));
            writer.align();
            writer.output.extend((size as u16).to_le_bytes());
            writer.output.extend((!size as u16).to_le_bytes());
            writer.output.extend(&block[start..]);
        }
    }
    writer.align();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate_raw;

    fn noise(count: usize) -> Vec<u8> {
        let mut state = 7u64;
        let next = |_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 56) as u8
        };
        (0..count).map(next).collect()
    }

    fn packed(bytes: &[u8]) -> usize {
        let mut output = vec![];
        deflate(bytes, &mut output);
        assert!(inflate_raw(&output, bytes.len()).unwrap() == bytes);
        output.len()
    }

    #[test]
    fn copies_of_every_length_and_distance_come_back() {
        let near = (1..15).flat_map(|power| [1 << power, (1 << power) + 1]);
        for distance in near.chain([1, WINDOW]) {
            let mut bytes = noise(distance);
            let mut output = vec![];
            let mut writer = Writer {
                output: &mut output,
                pending: Code::default(),
            };
            writer.put(Code::number(0b011, 3));
            writer.put_plain(&bytes);
            for length in 3..=LONGEST_MATCH {
                writer.put(Code::copy(length, distance));
                for _ in 0..length {
                    bytes.push(bytes[bytes.len() - distance]);
                }
            }
            writer.put(Code::symbol(256));
            writer.align();
            assert!(
                inflate_raw(&output, bytes.len()).unwrap() == bytes,
                "{distance}"
            );
        }
    }

    #[test]
    fn repeated_bytes_take_a_few_and_noise_is_stored() {
        for length in 0..=2 * LONGEST_MATCH {
            assert!(packed(&vec![9; length]) < 16, "{length}");
        }
        for count in [0, 1, BLOCK - 1, BLOCK, BLOCK + 1, 3 * BLOCK] {
            let blocks = count.div_ceil(BLOCK).max(1);
            assert_eq!(packed(&noise(count)), count + 5 * blocks, "{count}");
        }
        let mixed = [vec![0; 2 * BLOCK], noise(2 * BLOCK), vec![0; 2 * BLOCK]].concat();
        assert!(packed(&mixed) < 2 * BLOCK + 3000);
    }
}
