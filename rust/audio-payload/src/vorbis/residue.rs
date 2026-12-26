use super::book::{Bits, Book, width};
use crate::Error;
pub(super) struct Residue {
    kind: usize,
    start: usize,
    end: usize,
    size: usize,
    classes: usize,
    chooser: usize,
    choices: usize,
    class_words: Vec<u8>,
    table: Vec<[Option<usize>; 8]>,
    passes: usize,
}
#[derive(Default)]
pub(super) struct Scratch {
    joined: Vec<f32>,
    active: Vec<usize>,
    kinds: Vec<u8>,
    entries: Vec<usize>,
}
impl Residue {
    pub fn new(b: &mut Bits<'_>, books: &[Book]) -> Result<Self, Error> {
        let kind = b.read(16);
        let start = b.read(24);
        let end = b.read(24);
        let size = b.read(24) + 1;
        let classes = b.read(6) + 1;
        let chooser = b.read(8);
        let flags: Vec<_> = (0..classes)
            .map(|_| {
                let l = b.read(3);
                if b.flag() { l | (b.read(5) << 3) } else { l }
            })
            .collect();
        let mut table = Vec::with_capacity(classes);
        for &f in &flags {
            let mut row = [None; 8];
            for (p, r) in row.iter_mut().enumerate() {
                if f >> p & 1 != 0 {
                    let j = b.read(8);
                    let book = books
                        .get(j)
                        .filter(|s| s.has_values)
                        .ok_or(Error::BadFormat)?;
                    if kind != 0 || book.dimensions <= size {
                        *r = Some(j);
                    }
                }
            }
            table.push(row);
        }
        if kind > 2 || start > end || !b.has(0) {
            return Err(Error::BadFormat);
        }
        let book = books.get(chooser).ok_or(Error::BadFormat)?;
        let mut choices = 1usize;
        if classes > 1 {
            for _ in 0..book.dimensions {
                choices = choices
                    .checked_mul(classes)
                    .filter(|&n| n <= book.entries)
                    .ok_or(Error::BadFormat)?;
            }
        }
        let mut class_words = Vec::new();
        if classes > 1 && choices <= 8192 {
            let count = choices
                .checked_mul(book.dimensions)
                .ok_or(Error::BadFormat)?;
            class_words.resize(count, 0);
            for (value, word) in class_words.chunks_exact_mut(book.dimensions).enumerate() {
                let mut digit = value;
                for place in word.iter_mut().rev() {
                    *place = (digit % classes) as u8;
                    digit /= classes;
                }
            }
        }
        Ok(Self {
            class_words,
            kind,
            start,
            end,
            size,
            classes,
            chooser,
            choices,
            table,
            passes: width(flags.into_iter().fold(0, |a, b| a | b)),
        })
    }
    pub fn decode(
        &self,
        b: &mut Bits<'_>,
        books: &[Book],
        planes: &mut [Vec<f32>],
        channels: &[usize],
        heard: &[bool],
        count: usize,
        scratch: &mut Scratch,
    ) {
        let Scratch {
            joined,
            active,
            kinds,
            entries,
        } = scratch;
        active.clear();
        active.extend(channels.iter().copied().filter(|&c| heard[c]));
        if active.is_empty() {
            return;
        }
        if self.kind == 2 {
            let len = count * channels.len();
            joined.resize(len, 0.0);
            joined.fill(0.0);
            self.read(
                b,
                books,
                std::slice::from_mut(joined),
                &[0],
                len,
                kinds,
                entries,
            );
            for (i, &ch) in channels.iter().enumerate() {
                let plane = &mut planes[ch][..count];
                if channels.len() == 2 {
                    for (to, pair) in plane.iter_mut().zip(joined.as_chunks::<2>().0) {
                        *to = pair[i];
                    }
                } else {
                    for (to, all) in plane.iter_mut().zip(joined.chunks_exact(channels.len())) {
                        *to = all[i];
                    }
                }
            }
        } else {
            self.read(b, books, planes, active, count, kinds, entries);
        }
    }
    fn read(
        &self,
        b: &mut Bits<'_>,
        books: &[Book],
        planes: &mut [Vec<f32>],
        channels: &[usize],
        count: usize,
        kinds: &mut Vec<u8>,
        entries: &mut Vec<usize>,
    ) -> Option<()> {
        let start = self.start.min(count);
        let parts = (self.end.min(count) - start) / self.size;
        if parts == 0 {
            return Some(());
        }
        let chooser = &books[self.chooser];
        let step = chooser.dimensions;
        kinds.resize(parts * channels.len(), 0);
        kinds.fill(0);
        for pass in 0..self.passes {
            for p in (0..parts).step_by(step) {
                let end = (p + step).min(parts);
                if pass == 0 {
                    for row in kinds.chunks_exact_mut(parts) {
                        let mut v = chooser.decode(b)?;
                        if v >= self.choices {
                            return None;
                        }
                        if !self.class_words.is_empty() {
                            let start = v * step;
                            row[p..end].copy_from_slice(&self.class_words[start..start + end - p]);
                        } else if self.classes > 1 {
                            for k in (p..p + step).rev() {
                                if k < parts {
                                    row[k] = (v % self.classes) as u8;
                                }
                                v /= self.classes;
                            }
                        }
                    }
                }
                for k in p..end {
                    for (row, &ch) in kinds.chunks_exact(parts).zip(channels) {
                        if let Some(j) = self.table[row[k] as usize][pass] {
                            let at = start + k * self.size;
                            self.add(b, &books[j], &mut planes[ch][at..at + self.size], entries)?;
                        }
                    }
                }
            }
        }
        Some(())
    }
    fn add(
        &self,
        b: &mut Bits<'_>,
        book: &Book,
        to: &mut [f32],
        entries: &mut Vec<usize>,
    ) -> Option<()> {
        let dim = book.dimensions;
        if self.kind == 0 {
            let step = to.len() / dim;
            entries.clear();
            for _ in 0..step {
                entries.push(book.place(b)?);
            }
            for (off, &entry) in entries.iter().enumerate() {
                for k in 0..dim {
                    to[off + k * step] += book.values[entry * dim + k];
                }
            }
        } else {
            match dim {
                1 => return book.add::<1>(b, to),
                2 => return book.add::<2>(b, to),
                4 => return book.add::<4>(b, to),
                8 => return book.add::<8>(b, to),
                _ => {}
            }
            for chunk in to.chunks_mut(dim) {
                let entry = book.place(b)?;
                for (s, &v) in chunk.iter_mut().zip(&book.values[entry * dim..]) {
                    *s += v;
                }
            }
        }
        Some(())
    }
}
