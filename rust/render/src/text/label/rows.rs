use super::{Label, Line, Mark, Row};
use crate::text::line_geometry::{self, Caret, Extent, Hit, Placed};
use std::{
    collections::BTreeMap,
    sync::{Arc, MutexGuard, PoisonError},
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineName {
    pub start: isize,
    pub length: isize,
    pub room: f64,
    pub mark: u64,
    pub mark_start: isize,
    pub mark_length: isize,
    pub truncation: u8,
    pub cut: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpotAsk {
    pub line: LineName,
    pub location: isize,
    pub length: isize,
    pub ink: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub from: Caret,
    pub to: Caret,
    pub extent: Extent,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want {
    pub location: isize,
    pub length: isize,
    pub ink: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WantedSpot {
    pub line: usize,
    pub want: usize,
    pub spot: Spot,
}

type Key = (isize, isize, bool, u64, u64, isize, isize, u8);

#[derive(Default)]
pub(super) struct Rows {
    pub(super) lines: BTreeMap<Key, (usize, Vec<Placed>)>,
    pub(super) places: usize,
}

impl LineName {
    pub fn of(row: &Row, mark: u64, mark_start: isize, mark_length: isize) -> Self {
        let line = Self { start: row.location, length: row.length, ..Self::default() };
        if !row.cut {
            return line;
        }
        Self { room: row.room, truncation: row.truncation, cut: true, mark, mark_start, mark_length, ..line }
    }

    fn key(&self) -> Key {
        let Self { start, length, room, mark, mark_start, mark_length, truncation, cut } = *self;
        (start, length, cut, room.to_bits(), mark, mark_start, mark_length, truncation)
    }
}

fn spot(placed: &[Placed], logical: usize, start: isize, held: isize, want: Want) -> Spot {
    let Want { location, length, ink } = want;
    let at = |index| line_geometry::caret(placed, logical, start, held, index);
    let from = at(location);
    let to = if length == 0 { from } else { at(location.wrapping_add(length)) };
    let extent = if ink { line_geometry::extent(placed, location, length) } else { Extent::default() };
    Spot { from, to, extent }
}

impl Line {
    pub fn spots(&self, line: usize, wants: &[Want], out: &mut Vec<WantedSpot>) {
        let Row { location, length, logical, .. } = self.row;
        for (want, &asked) in wants.iter().enumerate() {
            let start = asked.location.max(location);
            let end = asked.location.saturating_add(asked.length).min(location + length);
            if start < end && !self.row.marked {
                let part = Want { location: start, length: end - start, ..asked };
                let spot = spot(&self.placed, logical.max(0) as usize, location, length, part);
                out.push(WantedSpot { line, want, spot });
            }
        }
    }

    pub fn edge(&self) -> isize {
        line_geometry::hit(&self.placed, 0., self.row.location).character
    }
}

impl Label {
    pub(super) fn rows(&self) -> MutexGuard<'_, Rows> {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn room(&self) -> usize {
        self.classes.len() * 2 + 256
    }

    pub fn keep(&self, name: LineName, logical: isize, placed: Vec<Placed>) {
        let mut rows = self.rows();
        if rows.places >= self.room() {
            *rows = Rows::default();
        }
        rows.places += placed.len() + 1;
        if let Some((_, old)) = rows.lines.insert(name.key(), (logical.max(0) as usize, placed)) {
            rows.places -= old.len() + 1;
        }
    }

    fn lay_again(&self, name: LineName, held: &impl Fn(u64) -> Option<Arc<Label>>) -> Option<Line> {
        let line = self.line(name.start, name.length, true).ok()?;
        if !name.cut {
            return Some(line);
        }
        let marks = held(name.mark)?;
        let mark = marks.line(name.mark_start, name.mark_length, true).ok()?;
        Some(self.cut(&line, name.room, &Mark { line: &mark, looks: marks.looks() }, name.truncation))
    }

    fn row<'a>(&self, rows: &'a mut Rows, name: LineName, held: &impl Fn(u64) -> Option<Arc<Label>>) -> (usize, &'a [Placed]) {
        if rows.places >= self.room() {
            *rows = Rows::default();
        }
        let places = &mut rows.places;
        let (logical, placed) = rows.lines.entry(name.key()).or_insert_with(|| {
            let line = self.lay_again(name, held).unwrap_or_default();
            *places += line.placed.len() + 1;
            (line.row.logical.max(0) as usize, line.placed)
        });
        (*logical, placed)
    }

    pub fn spots(&self, asks: &[SpotAsk], out: &mut [Spot], held: impl Fn(u64) -> Option<Arc<Label>>) {
        let mut rows = self.rows();
        let mut slots = out.iter_mut();
        for group in asks.chunk_by(|a, b| a.line == b.line) {
            let line = group[0].line;
            let (logical, gs) = self.row(&mut rows, line, &held);
            for (&SpotAsk { location, length, ink, .. }, slot) in group.iter().zip(&mut slots) {
                *slot = spot(gs, logical, line.start, line.length, Want { location, length, ink });
            }
        }
    }

    pub fn hit(&self, name: LineName, x: f64, fallback: isize, held: impl Fn(u64) -> Option<Arc<Label>>) -> Hit {
        line_geometry::hit(self.row(&mut self.rows(), name, &held).1, x, fallback)
    }
}
