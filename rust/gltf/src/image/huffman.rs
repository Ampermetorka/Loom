pub(super) struct Bits<'a> {
    data: &'a [u8],
    word: u64,
    used: u32,
}
impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            word: 0,
            used: 0,
        }
    }
    fn fill(&mut self) {
        if let Some(bytes) = self.data.first_chunk::<8>() {
            let count = (63 - self.used) / 8;
            self.word |= u64::from_le_bytes(*bytes) << self.used;
            self.data = &self.data[count as usize..];
            self.used += count * 8;
        } else {
            while self.used <= 56
                && let Some((&byte, rest)) = self.data.split_first()
            {
                self.word |= u64::from(byte) << self.used;
                self.data = rest;
                self.used += 8
            }
        }
    }
    #[inline]
    pub fn bits(&mut self, n: u32) -> Option<usize> {
        if self.used < n {
            self.fill()
        }
        self.used = self.used.checked_sub(n)?;
        let v = self.word & ((1u64 << n) - 1);
        self.word >>= n;
        Some(v as usize)
    }
}
pub(super) struct Code {
    quick: Vec<u32>,
    counts: [u16; 17],
    symbols: Vec<u16>,
    prefix: usize,
    index: usize,
    depth: usize,
}
impl Code {
    pub fn only(symbol: usize) -> Self {
        Self {
            quick: vec![(symbol as u32) << 5],
            counts: [0; 17],
            symbols: Vec::new(),
            prefix: 0,
            index: 0,
            depth: 0,
        }
    }
    pub fn single(&self) -> Option<usize> {
        (self.depth == 0).then(|| (self.quick[0] >> 5) as usize)
    }
    pub fn entries(&self) -> usize {
        self.quick.len() + self.symbols.len()
    }
    pub fn from_lengths(lengths: &[usize], partial: bool) -> Option<Self> {
        let mut counts = [0u16; 17];
        for &n in lengths {
            if n > 0 {
                let count = counts.get_mut(n)?;
                *count = count.checked_add(1)?
            }
        }
        let mut next = [0; 17];
        let mut used = 0usize;
        let mut left = 1u32;
        for n in 1..=16 {
            left = (left * 2).checked_sub(counts[n] as u32)?;
            next[n] = used;
            used += counts[n] as usize;
        }
        if !partial && used == 0 || left != 0 && used > 1 {
            return None;
        }
        if used == 1 && !partial {
            return Some(Self::only(lengths.iter().position(|&n| n != 0)?));
        }
        let mut symbols = vec![0; used];
        for (i, &n) in lengths.iter().enumerate() {
            if n == 0 {
                continue;
            }
            symbols[next[n]] = i.try_into().ok()?;
            next[n] += 1
        }
        let depth = counts.iter().rposition(|&v| v > 0).unwrap_or(1).min(9);
        let mut quick = vec![0; 1 << depth];
        let mut prefix = 0usize;
        let mut index = 0;
        for (n, &count) in counts.iter().enumerate().take(depth + 1).skip(1) {
            for _ in 0..count {
                let reversed = prefix.reverse_bits() >> (usize::BITS as usize - n);
                for i in (reversed..quick.len()).step_by(1 << n) {
                    quick[i] = u32::from(symbols[index]) << 5 | n as u32
                }
                index += 1;
                prefix += 1
            }
            prefix <<= 1
        }
        Some(Self {
            quick,
            counts,
            symbols,
            prefix,
            index,
            depth,
        })
    }
    #[inline]
    pub fn read(&self, r: &mut Bits<'_>) -> Option<usize> {
        if r.used < 16 {
            r.fill()
        }
        let code = self.quick[r.word as usize & (self.quick.len() - 1)];
        let n = code & 31;
        if n != 0 || self.depth == 0 {
            r.used = r.used.checked_sub(n)?;
            r.word >>= n;
            return Some((code >> 5) as usize);
        }
        self.read_long(r)
    }
    #[inline(never)]
    fn read_long(&self, r: &mut Bits<'_>) -> Option<usize> {
        let word = (r.word as u16).reverse_bits() as usize;
        let mut first = self.prefix;
        let mut index = self.index;
        for n in self.depth + 1..=16 {
            let v = word >> (16 - n);
            let count = self.counts[n] as usize;
            if v >= first && v - first < count {
                r.bits(n as u32)?;
                return Some(*self.symbols.get(index + v - first)? as usize);
            }
            index += count;
            first = (first + count) << 1
        }
        None
    }
}
