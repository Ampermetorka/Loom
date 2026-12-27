use super::*;

pub(super) struct Reader<'a> {
    pub bytes: &'a [u8],
    bit: usize,
}
impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, bit: 0 }
    }
    pub fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.bytes.split_at_checked(len).ok_or_else(damaged)?;
        self.bytes = tail;
        Ok(head)
    }
    pub fn byte(&mut self) -> Result<usize> {
        Ok(self.take(1)?[0] as usize)
    }
    pub fn number(&mut self, size: usize) -> Result<u32> {
        let mut word = [0; 4];
        word.get_mut(..size)
            .ok_or_else(damaged)?
            .copy_from_slice(self.take(size)?);
        Ok(u32::from_le_bytes(word))
    }
    pub fn float(&mut self) -> Result<f32> {
        let value = f32::from_bits(self.number(4)?);
        value.is_finite().then_some(value).ok_or_else(damaged)
    }
    pub fn count(&mut self) -> Result<usize> {
        let mut value = 0u64;
        for shift in (0..35).step_by(7) {
            let next = self.byte()?;
            value |= ((next & 127) as u64) << shift;
            if next < 128 {
                return (value <= i32::MAX as u64)
                    .then_some(value as usize)
                    .ok_or_else(damaged);
            }
        }
        Err(damaged())
    }
    pub fn bits(&mut self, n: usize) -> Result<u32> {
        if n > 32 {
            return Err(damaged());
        }
        let last = self.bit + n;
        let word = if let Some(word) = self.bytes.first_chunk() {
            u64::from_le_bytes(*word)
        } else {
            let mut scratch = [0; 8];
            let len = last.div_ceil(8);
            scratch[..len].copy_from_slice(self.bytes.get(..len).ok_or_else(damaged)?);
            u64::from_le_bytes(scratch)
        };
        let value = word >> self.bit & ((1 << n) - 1);
        self.take(last / 8)?;
        self.bit = last % 8;
        Ok(value as u32)
    }
    pub fn align(&mut self) -> Result<()> {
        if self.bit != 0 {
            self.take(1)?;
            self.bit = 0
        }
        Ok(())
    }
    pub fn flags(&mut self) -> Result<Flags<'a>> {
        let share = 256 - self.byte()? as u32;
        Ok(Flags {
            coder: self.coder(4096)?,
            share,
        })
    }
    fn coder(&mut self, base: u32) -> Result<Coder<'a>> {
        let len = self.count()?;
        let data = self.take(len)?;
        let size = (data.last().ok_or_else(damaged)? >> 6) as usize + 1;
        let (bytes, word) = data.split_at(len.checked_sub(size).ok_or_else(damaged)?);
        let state = (Reader::new(word).number(size)? & ((1 << (size * 8 - 2)) - 1)) + base;
        if state >= base * 256 {
            return Err(damaged());
        }
        Ok(Coder { bytes, base, state })
    }
    pub fn symbols(&mut self, count: usize, components: usize) -> Result<Vec<u32>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut values = Vec::with_capacity(count);
        match self.byte()? {
            0 => {
                let table = Table::read(self, 12, count / components)?;
                let mut coder = self.coder(1 << 14)?;
                for _ in 0..count / components {
                    let size = coder.symbol(&table) as usize;
                    for _ in 0..components {
                        values.push(self.bits(size)?)
                    }
                }
                self.align()?;
            }
            1 => {
                let length = self.byte()?;
                if !(1..=18).contains(&length) {
                    return Err(damaged());
                }
                let precision = (3 * length / 2).clamp(12, 20);
                let table = Table::read(self, precision, count)?;
                let mut coder = self.coder(4 << precision)?;
                values.extend((0..count).map(|_| coder.symbol(&table)))
            }
            _ => return Err(damaged()),
        }
        Ok(values)
    }
    pub fn metadata(&mut self) -> Result<()> {
        for _ in 0..self.count()? {
            self.count()?;
            self.element(0)?;
        }
        self.element(0)
    }
    fn element(&mut self, depth: usize) -> Result<()> {
        if depth >= 32 {
            return Err(LimitExceeded("Draco metadata is nested too deeply".into()));
        }
        for _ in 0..self.count()? {
            let size = self.byte()?;
            self.take(size)?;
            let size = self.count()?;
            self.take(size)?;
        }
        for _ in 0..self.count()? {
            let size = self.byte()?;
            self.take(size)?;
            self.element(depth + 1)?;
        }
        Ok(())
    }
}
struct Coder<'a> {
    bytes: &'a [u8],
    base: u32,
    state: u32,
}
impl Coder<'_> {
    fn refill(&mut self) {
        if let Some((&last, rest)) = self.bytes.split_last() {
            self.bytes = rest;
            self.state = self.state << 8 | u32::from(last)
        }
    }
    #[inline]
    fn symbol(&mut self, table: &Table) -> u32 {
        while self.state < self.base && !self.bytes.is_empty() {
            self.refill()
        }
        let rest = self.state & ((1 << table.bits) - 1);
        let id = if table.direct {
            table.symbols[rest as usize]
        } else {
            let slot = table
                .symbols
                .partition_point(|&i| table.entries[i as usize].1 <= rest);
            table.symbols[slot - 1]
        };
        let (share, start) = table.entries[id as usize];
        self.state = (self.state >> table.bits) * share + (rest - start);
        id
    }
}
pub(super) struct Flags<'a> {
    coder: Coder<'a>,
    share: u32,
}
impl Flags<'_> {
    pub fn next(&mut self) -> bool {
        let c = &mut self.coder;
        if c.state < c.base {
            c.refill()
        }
        let whole = (c.state >> 8) * self.share;
        let rest = c.state & 255;
        if rest >= self.share {
            c.state -= whole + self.share;
            false
        } else {
            c.state = whole + rest;
            true
        }
    }
}
struct Table {
    bits: usize,
    entries: Vec<(u32, u32)>,
    direct: bool,
    symbols: Vec<u32>,
}
impl Table {
    fn read(r: &mut Reader<'_>, bits: usize, reads: usize) -> Result<Self> {
        let total = 1usize << bits;
        let count = r.count()?;
        if !(1..=1 << 18).contains(&count) {
            return Err(damaged());
        }
        let direct = reads >= total / 8;
        let mut entries = Vec::new();
        let mut symbols = Vec::new();
        let mut filled = 0;
        while entries.len() < count {
            let first = r.byte()?;
            if first & 3 == 3 {
                let end = entries.len() + (first >> 2) + 1;
                if end > count {
                    return Err(damaged());
                }
                entries.resize(end, (0, 0));
                continue;
            }
            let mut share = first >> 2;
            for j in 0..(first & 3) {
                share |= r.byte()? << (8 * j + 6)
            }
            if share > total - filled {
                return Err(damaged());
            }
            let id = entries.len() as u32;
            entries.push((share as u32, filled as u32));
            if direct {
                symbols.resize(symbols.len() + share, id)
            } else if share != 0 {
                symbols.push(id)
            }
            filled += share;
        }
        if filled != total {
            return Err(damaged());
        }
        Ok(Self {
            bits,
            entries,
            direct,
            symbols,
        })
    }
}
