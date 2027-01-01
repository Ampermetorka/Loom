use crate::category;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Class {
    bytes: [u64; 4],
    wide: Wide,
    pub(crate) spans: Option<Spans>,
    pub(crate) literal: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
enum Wide {
    None,
    All,
    Set(Box<Set>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Set {
    pub(crate) categories: u8,
    inverted: bool,
    parts: usize,
    ascii: u128,
    ranges: Vec<(u32, u32)>,
}

const SPANS: usize = 3;

pub(crate) type Spans = [(u8, u8); SPANS];

pub(crate) const DIGIT: &[(u32, u32)] = &[(48, 57)];
pub(crate) const WORD: &[(u32, u32)] = &[(48, 57), (65, 90), (95, 95), (97, 122)];
pub(crate) const SPACE: &[(u32, u32)] = &[(9, 13), (32, 32)];

pub(crate) fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub(crate) fn decode(text: &[u8], at: usize) -> (u32, usize) {
    let next = |index: usize| u32::from(text.get(at + index).copied().unwrap_or(0) & 0x3F);
    let lead = u32::from(text[at]);
    match lead {
        0..0x80 => (lead, at + 1),
        0x80..0xE0 => ((lead & 0x1F) << 6 | next(1), at + 2),
        0xE0..0xF0 => ((lead & 0x0F) << 12 | next(1) << 6 | next(2), at + 3),
        _ => ((lead & 0x07) << 18 | next(1) << 12 | next(2) << 6 | next(3), at + 4),
    }
}

pub(crate) fn before(text: &[u8], mut at: usize) -> usize {
    at -= 1;
    while at > 0 && text[at] & 0xC0 == 0x80 {
        at -= 1;
    }
    at
}

pub(crate) fn after(text: &[u8], mut at: usize) -> usize {
    at += 1;
    while at < text.len() && text[at] & 0xC0 == 0x80 {
        at += 1;
    }
    at
}

pub(crate) fn scalars(text: &[u8]) -> usize {
    text.iter().filter(|&&byte| byte & 0xC0 != 0x80).count()
}

pub(crate) fn has_any(text: &[u8], spans: &Spans) -> bool {
    text.chunks(64).any(|chunk| {
        chunk.iter().fold(false, |any, byte| {
            spans.iter().fold(any, |any, &(low, width)| any | (byte.wrapping_sub(low) <= width))
        })
    })
}

pub(crate) fn find(text: &[u8], from: usize, word: &[u8]) -> Option<usize> {
    let (&first, &last) = (word.first()?, word.last()?);
    let (starts, ends) = (text.get(from..)?, text.get(from + word.len() - 1..)?);
    let (whole, rest) = ends.as_chunks::<16>();
    let mut at = from;
    for (starts, ends) in starts.as_chunks::<16>().0.iter().zip(whole) {
        let mut found = 0;
        for index in 0..16 {
            found |= u8::from(starts[index] == first) & u8::from(ends[index] == last);
        }
        if found != 0
            && let Some(index) = (0..16)
                .find(|&index| starts[index] == first && ends[index] == last && text[at + index..].starts_with(word))
        {
            return Some(at + index);
        }
        at += 16;
    }
    (at..at + rest.len()).find(|&at| text[at] == first && text[at..].starts_with(word))
}

fn spans(ascii: u128, wide: &Wide) -> Option<Spans> {
    let mut starts = ascii & !(ascii << 1);
    if starts == 0 || starts.count_ones() as usize > SPANS {
        return None;
    }
    let mut spans = [(0, 0); SPANS];
    for index in 0..SPANS {
        let low = starts.trailing_zeros();
        if low == 128 {
            spans[index] = spans[0];
            continue;
        }
        let length = (ascii >> low).trailing_ones();
        spans[index] =
            (low as u8, if low + length == 128 && *wide == Wide::All { 255 - low } else { length - 1 } as u8);
        starts &= starts - 1;
    }
    Some(spans)
}

impl Set {
    pub(crate) fn new(inverted: bool) -> Set {
        Set { inverted, ..Set::default() }
    }

    pub(crate) fn add(&mut self, low: u32, high: u32) {
        self.parts += 1;
        if low < 128 {
            self.ascii |= u128::MAX << low & u128::MAX >> (127 - high.min(127));
        }
        if high >= 128 {
            self.ranges.push((low, high));
        }
    }

    fn is_listed(&self) -> bool {
        self.categories == 0 && !self.inverted
    }

    fn leads(&self) -> [u64; 2] {
        let lead = |scalar: u32| match scalar {
            0..0x800 => 0xC0 | scalar >> 6,
            0x800..0x1_0000 => 0xE0 | scalar >> 12,
            _ => 0xF0 | scalar >> 18,
        };
        let mut leads = 0u128;
        for &(low, high) in &self.ranges {
            leads |= u128::MAX << (lead(low.max(128)) - 128) & u128::MAX >> (255 - lead(high));
        }
        [leads as u64, (leads >> 64) as u64]
    }
}

impl Class {
    pub(crate) fn new(set: Set) -> Class {
        let ascii = set.ascii | category::ascii(set.categories);
        let is_ascii = set.categories == 0 && set.ranges.is_empty();
        let literal = (is_ascii && !set.inverted && set.parts == 1 && ascii.is_power_of_two())
            .then(|| ascii.trailing_zeros() as u8);
        let ascii = if set.inverted { !ascii } else { ascii };
        let wide = match (is_ascii, set.inverted) {
            (true, false) => Wide::None,
            (true, true) => Wide::All,
            _ => Wide::Set(Box::new(set)),
        };
        Class::with(ascii, wide, literal)
    }

    fn with(ascii: u128, wide: Wide, literal: Option<u8>) -> Class {
        let upper = if wide == Wide::All { !0 } else { 0 };
        let bytes = [ascii as u64, (ascii >> 64) as u64, upper, upper];
        Class { spans: spans(ascii, &wide), bytes, wide, literal }
    }

    pub(crate) fn has(&self, byte: u8) -> bool {
        self.bytes[usize::from(byte >> 6)] >> (byte & 63) & 1 != 0
    }

    pub(crate) fn frequency(&self) -> u32 {
        let is_mark = self.literal.is_some_and(|byte| byte.is_ascii_punctuation());
        self.bytes.iter().map(|word| word.count_ones()).sum::<u32>() - u32::from(is_mark)
    }

    pub(crate) fn is_wide(&self) -> bool {
        self.wide != Wide::None
    }

    pub(crate) fn has_list(&self) -> bool {
        matches!(&self.wide, Wide::Set(set) if set.is_listed())
    }

    pub(crate) fn has_set(&self) -> bool {
        matches!(self.wide, Wide::Set(_))
    }

    pub(crate) fn accepts_wide(&self, scalar: u32) -> bool {
        match &self.wide {
            Wide::None => false,
            Wide::All => true,
            Wide::Set(set) => {
                let found = set.ranges.iter().any(|&(low, high)| (low..=high).contains(&scalar));
                (found || set.categories != 0 && category::has(set.categories, scalar)) != set.inverted
            }
        }
    }

    pub(crate) fn meets(&self, other: &Class) -> bool {
        self.bytes[0] & other.bytes[0] != 0 || self.bytes[1] & other.bytes[1] != 0 || self.is_wide() && other.is_wide()
    }

    fn starts(&self) -> [u64; 4] {
        let wide = if self.is_wide() { !0 } else { 0 };
        [self.bytes[0], self.bytes[1], wide, wide]
    }

    pub(crate) fn leads(&self) -> [u64; 4] {
        match &self.wide {
            Wide::Set(set) if set.is_listed() => {
                let [low, high] = set.leads();
                [self.bytes[0], self.bytes[1], low, high]
            }
            _ => self.starts(),
        }
    }

    pub(crate) fn union(&self, other: &Class) -> Option<Class> {
        let wide = match (&self.wide, &other.wide) {
            (Wide::All, _) | (_, Wide::All) => Wide::All,
            (Wide::None, wide) | (wide, Wide::None) => wide.clone(),
            (Wide::Set(a), Wide::Set(b)) if !a.inverted && !b.inverted => Wide::Set(Box::new(Set {
                categories: a.categories | b.categories,
                ranges: [&a.ranges[..], &b.ranges[..]].concat(),
                ..Set::default()
            })),
            _ => return None,
        };
        let ascii = |class: &Class| u128::from(class.bytes[0]) | u128::from(class.bytes[1]) << 64;
        Some(Class::with(ascii(self) | ascii(other), wide, None))
    }

    #[inline]
    pub(crate) fn step(&self, text: &[u8], at: usize) -> Option<usize> {
        let byte = *text.get(at)?;
        if byte < 128 {
            return self.has(byte).then_some(at + 1);
        }
        let (scalar, next) = decode(text, at);
        self.accepts_wide(scalar).then_some(next)
    }

    #[inline(never)]
    fn run_far(&self, text: &[u8], mut at: usize) -> usize {
        if self.bytes == [u64::MAX; 4] {
            return text.len();
        }
        if let Some(spans) = self.spans {
            for chunk in text[at..].as_chunks::<32>().0 {
                let mut is_inside = [false; 32];
                for (low, width) in spans {
                    for (inside, byte) in is_inside.iter_mut().zip(chunk) {
                        *inside |= byte.wrapping_sub(low) <= width;
                    }
                }
                if !is_inside.iter().fold(true, |all, inside| all & inside) {
                    break;
                }
                at += 32;
            }
        }
        text[at..].iter().position(|&byte| !self.has(byte)).map_or(text.len(), |index| at + index)
    }

    pub(crate) fn run(&self, text: &[u8], mut at: usize) -> usize {
        loop {
            let near = text.len().min(at + 32);
            at = match text[at..near].iter().position(|&byte| !self.has(byte)) {
                Some(index) => at + index,
                None => self.run_far(text, near),
            };
            match self.wide {
                Wide::Set(_) if at < text.len() && text[at] >= 128 => match self.step(text, at) {
                    Some(next) => at = next,
                    None => return at,
                },
                _ => return at,
            }
        }
    }
}
