#![forbid(unsafe_code)]

use crate::{find, keep};
use loom_render::text::{
    label::{Ask, Label, Letter, Line, Mark, Missing, Opened, Row, Source, Wanted},
    line_fit::Widths,
    line_geometry::{self, Found, Laid, Placed, Question, Run},
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Held {
    pub id: u64,
    pub unchanged: isize,
    pub count: usize,
    pub tabs: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Lay {
    pub width: f64,
    pub height: f64,
    pub lines: usize,
    pub glyphs: usize,
    pub runs: usize,
    pub wanted_start: isize,
    pub wanted_length: isize,
    pub mark_at: isize,
    pub laid: bool,
    pub truncated: bool,
    pub wants_mark: bool,
    pub mark_styled: bool,
    pub short: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Marked {
    pub id: u64,
    pub start: isize,
    pub length: isize,
}

pub struct Buffers<'a> {
    pub rows: &'a mut [Row],
    pub placed: &'a mut [Placed],
    pub runs: &'a mut [Run],
}

impl Buffers<'_> {
    fn write(&mut self, lines: &[Line]) -> (usize, usize, usize, bool) {
        let (mut glyphs, mut runs, mut short) = (0, 0, lines.len() > self.rows.len());
        for (index, line) in lines.iter().enumerate() {
            let room = self.runs.get_mut(runs..).unwrap_or_default();
            let found = line_geometry::runs(&line.placed, room);
            match self.placed.get_mut(glyphs..glyphs + line.placed.len()) {
                Some(slot) => slot.copy_from_slice(&line.placed),
                None => short = true,
            }
            short |= found.is_none();
            let found = found.unwrap_or(line.placed.len());
            if let Some(slot) = self.rows.get_mut(index) {
                *slot = Row { glyphs: line.placed.len(), runs: found, ..line.row };
            }
            glyphs += line.placed.len();
            runs += found;
        }
        (lines.len(), glyphs, runs, short)
    }
}

pub fn open(earlier: u64, source: Source) -> Held {
    let earlier = (earlier != 0).then(|| find::<Label>(earlier)).flatten();
    let Some((label, Opened { unchanged, tabs, count })) = Label::open(earlier.as_deref(), source) else {
        return Held::default();
    };
    Held { id: keep(|_| 0, || Some(label)).id, unchanged, tabs, count }
}

pub fn line(id: u64, question: Question, letters: &[Letter], buffers: Buffers) -> Found {
    let refused = Found { line: Laid { kept: -1, ..Default::default() }, ..Default::default() };
    let Some(label) = find::<Label>(id) else { return refused };
    if !question.exact {
        return label.found(question, &label.shape(letters));
    }
    let length = label.taken(question.start, question.count);
    let keeps = Some(question.width)
        .filter(|&width| width != 0.)
        .and_then(|width| label.keeps(question.start, question.count, width))
        .unwrap_or_default();
    let found = Found { line: refused.line, length, keeps, ..Default::default() };
    let Some(slot) = buffers.rows.first_mut() else { return found };
    if !letters.is_empty() {
        label.supply(Wanted { start: question.start, length }, letters);
    }
    let draws = !buffers.placed.is_empty();
    let Ok(mut row) = label.walk(question.start, question.count, buffers.placed) else {
        return Found { reshape: true, ..found };
    };
    let Some(runs) = line_geometry::runs(&buffers.placed[..row.glyphs], buffers.runs) else { return refused };
    if draws && row.logical < 0 {
        return refused;
    }
    row.runs = runs;
    *slot = row;
    let laid = Laid {
        width: row.width,
        trailing: row.trailing,
        kept: row.logical,
        contains_rtl: row.contains_rtl,
        starts_rtl: row.starts_rtl,
        ..Default::default()
    };
    Found { line: laid, count: row.glyphs, ..found }
}

pub fn lay(id: u64, ask: Ask, mark: Marked, wanted: Wanted, letters: &[Letter], mut buffers: Buffers) -> Lay {
    let Some(label) = find::<Label>(id) else { return Lay::default() };
    if wanted.length > 0 {
        label.supply(wanted, letters);
    }
    let held = (mark.id != 0).then(|| find::<Label>(mark.id)).flatten();
    let marked = held.as_ref().and_then(|held| {
        let line = held.line(mark.start, mark.length, true).ok()?;
        Some((line, held))
    });
    let stacked = label.stack(ask, |at, styled| {
        marked
            .as_ref()
            .map(|(line, held)| Mark { line, looks: held.looks() })
            .ok_or(Missing::Mark { at, styled })
    });
    match stacked {
        Ok(Some(stacked)) => {
            let (lines, glyphs, runs, short) = buffers.write(&stacked.lines);
            Lay {
                width: stacked.width,
                height: stacked.height,
                lines,
                glyphs,
                runs,
                laid: true,
                truncated: stacked.truncated,
                short,
                ..Default::default()
            }
        }
        Ok(None) => Lay::default(),
        Err(Missing::Letters(Wanted { start, length })) => {
            Lay { wanted_start: start, wanted_length: length, ..Default::default() }
        }
        Err(Missing::Mark { at, styled }) => {
            Lay { wants_mark: true, mark_at: at, mark_styled: styled, ..Default::default() }
        }
    }
}
