use crate::Error;

pub(super) struct Bits<'a> {
    data: &'a [u8],
    position: usize,
    end: usize,
}
impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        Ok(Self {
            data,
            position: 0,
            end: data.len().checked_mul(8).ok_or(Error::LimitExceeded)?,
        })
    }
    pub fn has(&self, n: usize) -> bool {
        self.position <= self.end && n <= self.end - self.position
    }
    pub fn flag(&mut self) -> bool {
        self.read(1) != 0
    }
    pub fn skip(&mut self, n: usize) {
        self.position = self.position.saturating_add(n);
    }
    fn window(&self) -> u64 {
        let data = self.data.get(self.position / 8..).unwrap_or_default();
        if let Some(word) = data.first_chunk::<8>() {
            return u64::from_le_bytes(*word) >> (self.position % 8);
        }
        let mut word = [0; 8];
        let len = data.len().min(8);
        word[..len].copy_from_slice(&data[..len]);
        u64::from_le_bytes(word) >> (self.position % 8)
    }
    pub fn read(&mut self, n: usize) -> usize {
        let v = self.window() & ((1u64 << n) - 1);
        self.skip(n);
        v as usize
    }
}
pub(super) fn width(v: usize) -> usize {
    (usize::BITS - v.leading_zeros()) as usize
}

pub(super) struct Book {
    pub dimensions: usize,
    pub entries: usize,
    pub has_values: bool,
    pub values: Vec<f32>,
    fast: Box<[u32; 512]>,
    long: Vec<(u32, u32)>,
    numbers: Vec<usize>,
}
impl Book {
    pub fn new(b: &mut Bits<'_>, room: &mut (usize, usize)) -> Result<Self, Error> {
        if b.read(24) != 0x564342 {
            return Err(Error::BadFormat);
        }
        let dimensions = b.read(16);
        let entries = b.read(24);
        if dimensions == 0 || entries == 0 || entries > room.0 {
            return Err(Error::BadFormat);
        }
        room.0 -= entries;
        let mut lengths = Vec::with_capacity(entries);
        if b.flag() {
            let mut length = b.read(5) + 1;
            while lengths.len() < entries {
                let n = b.read(width(entries - lengths.len()));
                if length > 32 || n > entries - lengths.len() || !b.has(0) {
                    return Err(Error::BadFormat);
                }
                lengths.resize(lengths.len() + n, length);
                length += 1;
            }
        } else {
            let sparse = b.flag();
            if !b.has(entries * if sparse { 1 } else { 5 }) {
                return Err(Error::Truncated);
            }
            for _ in 0..entries {
                lengths.push(if !sparse || b.flag() {
                    b.read(5) + 1
                } else {
                    0
                });
            }
        }
        let kind = b.read(4);
        let used = lengths.iter().filter(|&&n| n > 0).count();
        let mut book = Self {
            dimensions,
            entries,
            has_values: kind > 0,
            values: Vec::new(),
            fast: Box::new([0; 512]),
            long: Vec::new(),
            numbers: Vec::new(),
        };
        let mut free = [0u32; 33];
        let mut mask = 0u64;
        let mut dense = 0;
        for (entry, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let place = ((if kind > 0 { dense } else { entry }) as u32) << 6 | length as u32;
            if kind > 0 && used != entries {
                book.numbers.push(entry);
            }
            if used == 1 {
                if length != 1 {
                    return Err(Error::BadFormat);
                }
                book.fast.fill(place);
                break;
            }
            let code = if dense == 0 {
                for step in 1..=length {
                    free[step] = 1u32 << (32 - step);
                    mask |= 1 << step;
                }
                0
            } else {
                let candidates = mask & ((1u64 << (length + 1)) - 1);
                if candidates == 0 {
                    return Err(Error::BadFormat);
                }
                let from = (63 - candidates.leading_zeros()) as usize;
                let code = free[from];
                mask &= !(1 << from);
                for step in from..length {
                    free[step + 1] = code | (1u32 << (31 - step));
                    mask |= 1 << (step + 1);
                }
                code
            };
            dense += 1;
            if length <= 9 {
                for i in (code.reverse_bits() as usize..book.fast.len()).step_by(1 << length) {
                    book.fast[i] = place;
                }
            } else {
                book.long.push((code, place));
            }
        }
        if mask != 0 || kind > 2 {
            return Err(Error::BadFormat);
        }
        book.long.sort_unstable_by_key(|p| p.0);
        if kind > 0 {
            let number = |v: usize| {
                let sign = if v >> 31 == 0 { 1.0 } else { -1.0 };
                (sign * (v & 0x1fffff) as f64 * 2.0f64.powi(((v >> 21) & 1023) as i32 - 788)) as f32
            };
            let least = number(b.read(32));
            let step = number(b.read(32));
            let width = b.read(4) + 1;
            let sequence = b.flag();
            let total = entries.checked_mul(dimensions).ok_or(Error::BadFormat)?;
            if total > room.1 {
                return Err(Error::BadFormat);
            }
            room.1 -= total;
            let count = if kind == 1 {
                (1..=entries)
                    .take_while(|&base| {
                        if base == 1 {
                            return true;
                        }
                        let mut product = 1usize;
                        for _ in 0..dimensions {
                            match product.checked_mul(base) {
                                Some(p) if p <= entries => product = p,
                                _ => return false,
                            }
                        }
                        true
                    })
                    .last()
                    .unwrap_or(1)
            } else {
                total
            };
            if !b.has(count * width) {
                return Err(Error::Truncated);
            }
            book.values
                .try_reserve_exact(used * dimensions)
                .map_err(|_| Error::LimitExceeded)?;
            let shared: Vec<_> = if kind == 1 {
                (0..count)
                    .map(|_| b.read(width) as f32 * step + least)
                    .collect()
            } else {
                vec![]
            };
            for (mut entry, &length) in lengths.iter().enumerate() {
                if length == 0 {
                    if kind == 2 {
                        b.skip(dimensions * width);
                    }
                    continue;
                }
                let mut last = 0.0;
                for _ in 0..dimensions {
                    let v = if kind == 2 {
                        b.read(width) as f32 * step + least
                    } else {
                        let v = shared[entry % count];
                        entry /= count;
                        v
                    };
                    let v = v + last;
                    if sequence {
                        last = v;
                    }
                    book.values.push(v);
                }
            }
        }
        if !b.has(0) {
            return Err(Error::Truncated);
        }
        Ok(book)
    }
    pub fn place(&self, b: &mut Bits<'_>) -> Option<usize> {
        let place = self.code(b.window())?;
        b.skip((place & 63) as usize);
        b.has(0).then_some((place >> 6) as usize)
    }

    #[inline(always)]
    fn code(&self, window: u64) -> Option<u32> {
        match self.fast[window as usize & 511] {
            0 => self.long_code(window),
            place => Some(place),
        }
    }

    fn long_code(&self, window: u64) -> Option<u32> {
        let code = (window as u32).reverse_bits();
        let after = self.long.partition_point(|p| p.0 <= code);
        Some(self.long.get(after.saturating_sub(1))?.1)
    }

    pub fn add<const N: usize>(&self, b: &mut Bits<'_>, to: &mut [f32]) -> Option<()> {
        let values = self.values.as_chunks::<N>().0;
        let (groups, rest) = to.as_chunks_mut::<N>();
        let mut window = b.window();
        let mut left = b.end.saturating_sub(b.position);
        let mut used = 0;
        let mut next = || {
            if used > 25 {
                b.skip(used);
                window = b.window();
                (left, used) = (left - used, 0);
            }
            let place = self.code(window)?;
            window >>= place & 63;
            used += (place & 63) as usize;
            (used <= left).then_some((place >> 6) as usize)
        };
        let read = || {
            for samples in groups {
                let entry = &values[next()?];
                for (sample, value) in samples.iter_mut().zip(entry) {
                    *sample += value;
                }
            }
            if !rest.is_empty() {
                for (sample, value) in rest.iter_mut().zip(&values[next()?]) {
                    *sample += value;
                }
            }
            Some(())
        };
        let done = read();
        b.skip(used);
        done
    }
    pub fn decode(&self, b: &mut Bits<'_>) -> Option<usize> {
        let p = self.place(b)?;
        if self.numbers.is_empty() {
            Some(p)
        } else {
            self.numbers.get(p).copied()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bits, Book};

    #[test]
    fn skips_over_word_boundaries_and_counts_missing_bits() {
        let mut b = Bits::new(&[
            0xaa, 0x55, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33,
        ])
        .unwrap();
        assert_eq!(b.read(0), 0);
        assert_eq!(b.read(8), 0xaa);
        b.skip(3);
        assert_eq!(b.read(5), 0x55 >> 3);
        assert_eq!(b.read(32), 0x78563412);
        b.skip(40);
        assert_eq!(b.end - b.position, 16);
        assert_eq!(b.read(16), 0x3322);
        assert_eq!(b.position, b.end);
        b.skip(7);
        assert_eq!(b.position - b.end, 7);
        assert_eq!(b.read(4), 0);
        assert_eq!(b.position - b.end, 11);
        let mut short = Bits::new(&[0x5a, 0xa5]).unwrap();
        short.skip(96);
        assert_eq!(short.position - short.end, 80);
        short.skip(5);
        assert_eq!(short.position - short.end, 85);
    }

    #[test]
    fn sparse_books_keep_source_entry_numbers_and_decode_only_used_values() {
        let mut room = (1 << 20, 1 << 22);
        let mut bits = Bits::new(&[
            66, 67, 86, 2, 0, 9, 0, 0, 10, 12, 12, 196, 0, 0, 128, 120, 0, 0, 128, 216, 8, 58,
        ])
        .unwrap();
        let shared = Book::new(&mut bits, &mut room).unwrap();
        assert!(shared.has_values);
        assert_eq!(shared.values.len(), 6);
        let mut probe = Bits::new(&[13, 0, 0, 0]).unwrap();
        let positions: [usize; 3] = std::array::from_fn(|_| shared.place(&mut probe).unwrap());
        assert_eq!(positions, [1, 2, 0]);
        let mut probe = Bits::new(&[13, 0, 0, 0]).unwrap();
        assert_eq!(
            std::array::from_fn::<_, 3, _>(|_| shared.decode(&mut probe)),
            [Some(3), Some(6), Some(1)]
        );
        for (index, expected) in positions.into_iter().zip([
            [-2.0 / 16.0, 1.0 / 16.0],
            [-2.0 / 16.0, 4.0 / 16.0],
            [1.0 / 16.0, -2.0 / 16.0],
        ]) {
            assert_eq!(&shared.values[index * 2..index * 2 + 2], &expected);
        }
        let mut bits = Bits::new(&[
            66, 67, 86, 2, 0, 4, 0, 0, 10, 4, 50, 0, 0, 32, 30, 0, 0, 32, 54, 67, 134, 202, 14, 1,
        ])
        .unwrap();
        let direct = Book::new(&mut bits, &mut room).unwrap();
        assert_eq!(direct.values.len(), 4);
        let mut probe = Bits::new(&[2, 0, 0, 0]).unwrap();
        for expected in [[0.0, 1.0 / 16.0], [4.0 / 16.0, 9.0 / 16.0]] {
            let index = direct.place(&mut probe).unwrap() * 2;
            assert_eq!(&direct.values[index..index + 2], &expected);
        }
    }
    fn length_book(lengths: &[usize]) -> Result<Book, crate::Error> {
        let mut bytes = Vec::new();
        let mut cursor = 0;
        let mut write = |value: usize, width| {
            for bit in 0..width {
                if cursor % 8 == 0 {
                    bytes.push(0);
                }
                bytes[cursor / 8] |= (((value >> bit) & 1usize) as u8) << (cursor % 8);
                cursor += 1;
            }
        };
        let sparse = lengths.contains(&0);
        write(0x564342, 24);
        write(1, 16);
        write(lengths.len(), 24);
        write(0, 1);
        write(usize::from(sparse), 1);
        for &length in lengths {
            if sparse {
                write(usize::from(length > 0), 1);
            }
            if length > 0 {
                write(length - 1, 5);
            }
        }
        write(0, 4);
        Book::new(&mut Bits::new(&bytes)?, &mut (1 << 20, 1 << 22))
    }

    fn added<const N: usize>(book: &mut Book, seed: &mut u64) {
        book.dimensions = N;
        book.values = (0..book.entries * N).map(|v| v as f32).collect();
        for _ in 0..300 {
            let mut next = || {
                *seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (*seed >> 33) as usize
            };
            let bytes: Vec<_> = (0..next() % 40).map(|_| (next() | next()) as u8).collect();
            let start = next() % (bytes.len() * 8 + 2);
            let count = next() % 60;
            let (mut quick, mut slow) = (vec![1.0; count], vec![1.0; count]);
            let mut both = [(); 2].map(|_| Bits::new(&bytes).unwrap());
            both.iter_mut().for_each(|bits| bits.skip(start));
            let [first, second] = &mut both;
            let found = book.add::<N>(first, &mut quick);
            let expected = slow.chunks_mut(N).try_for_each(|samples| {
                let entry = book.place(second)? * N;
                for (sample, value) in samples.iter_mut().zip(&book.values[entry..]) {
                    *sample += value;
                }
                Some(())
            });
            assert_eq!((found, quick), (expected, slow));
            assert_eq!(first.position, second.position);
        }
    }

    #[test]
    fn many_codes_of_one_window_are_the_codes_read_one_by_one() {
        let mut seed = 9;
        let deep: Vec<_> = (1..=31).chain([32, 32]).collect();
        let even = [6; 64];
        for lengths in [&deep[..], &even, &[1, 1], &[0, 1], &[0, 0], &[2, 1, 2]] {
            let mut book = length_book(lengths).unwrap();
            added::<1>(&mut book, &mut seed);
            added::<2>(&mut book, &mut seed);
            added::<4>(&mut book, &mut seed);
            added::<8>(&mut book, &mut seed);
        }
    }

    #[test]
    fn huffman_lengths_fill_the_tree() {
        for lengths in [
            &[1, 1, 1][..],
            &[1, 2],
            &[2, 2, 2],
            &[0, 2],
            &[1, 2, 3, 3, 3],
            &[32, 32],
        ] {
            assert!(length_book(lengths).is_err());
        }
        for lengths in [&[1, 1][..], &[0, 1], &[0, 0], &[2, 1, 2]] {
            assert!(length_book(lengths).is_ok());
        }
        let lengths: Vec<_> = (1..=31).chain([32, 32]).collect();
        let deep = length_book(&lengths).unwrap();
        for entry in 0usize..33 {
            let ones = entry.min(32);
            let word = (1u64 << ones) - 1;
            let length = (entry + 1).min(32);
            let mut bytes = word.to_le_bytes()[..length.div_ceil(8)].to_vec();
            bytes.extend_from_slice(&[0; 8]);
            let mut bits = Bits::new(&bytes).unwrap();
            assert_eq!(deep.decode(&mut bits), Some(entry));
            assert_eq!(bits.end - bits.position, bytes.len() * 8 - length);
        }
        assert_eq!(
            length_book(&[0, 0])
                .unwrap()
                .decode(&mut Bits::new(&[255]).unwrap()),
            None
        );
    }
}
