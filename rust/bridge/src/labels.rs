#![forbid(unsafe_code)]

use crate::{find, keep};
use loom_render::text::{
    block_layout::{Backdrop, Block, Options},
    label::{Ask, Label, Letter, Line, LineName, Mark, Missing, Row, Source, Spot, SpotAsk, Want, Wanted, WantedSpot},
    line_geometry::{self, Hit, Laid, Placed, Question, Run},
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Held {
    pub id: u64,
    pub seam: usize,
    pub tabs: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Lay {
    pub width: f64,
    pub height: f64,
    pub box_width: f64,
    pub lines: usize,
    pub glyphs: usize,
    pub runs: usize,
    pub boxes: usize,
    pub spots: usize,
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

pub struct Blocks<'a> {
    pub options: Option<&'a Options>,
    pub items: &'a [Block],
    pub wants: &'a [Want],
}

pub struct Found<'a> {
    pub boxes: &'a mut [Backdrop],
    pub spots: &'a mut [WantedSpot],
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
                *slot = Row { glyphs: line.placed.len(), runs: found, edge: line.edge(), ..line.row };
            }
            glyphs += line.placed.len();
            runs += found;
        }
        (lines.len(), glyphs, runs, short)
    }
}

pub fn open(earlier: u64, source: Source) -> Held {
    let earlier = (earlier != 0).then(|| find::<Label>(earlier)).flatten();
    let Some(label) = Label::open(earlier.as_deref(), source) else {
        return Held::default();
    };
    Held { seam: label.seam(), tabs: label.tabs(), id: keep(|_| 0, || Some(label)).id }
}

pub fn line(id: u64, question: Question, letters: &[Letter], buffers: Buffers) -> line_geometry::Found {
    use line_geometry::Found;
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
    if draws {
        label.keep(LineName { start: row.location, length: row.length, ..Default::default() }, row.logical, buffers.placed[..row.glyphs].to_vec());
    }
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

fn copied<T: Copy>(from: &[T], into: &mut [T]) -> bool {
    into.get_mut(..from.len()).map(|slots| slots.copy_from_slice(from)).is_some()
}

pub fn lay(
    id: u64,
    ask: Ask,
    mark: Marked,
    blocks: Blocks,
    (wanted, letters): (Wanted, &[Letter]),
    mut buffers: Buffers,
    out: Found,
) -> Lay {
    let Some(label) = find::<Label>(id) else { return Lay::default() };
    if wanted.length > 0 {
        label.supply(wanted, letters);
    }
    let held = (mark.id != 0).then(|| find::<Label>(mark.id)).flatten();
    let marked = held.as_ref().and_then(|held| {
        let line = held.line(mark.start, mark.length, true).ok()?;
        Some((line, held))
    });
    let mark_at = |at, styled| {
        marked
            .as_ref()
            .map(|(line, held)| Mark { line, looks: held.looks() })
            .ok_or(Missing::Mark { at, styled })
    };
    let stacked = match blocks.options {
        Some(options) => label.flow(ask, options, blocks.items, mark_at).map(Some),
        None => label.stack(ask, mark_at),
    };
    match stacked {
        Ok(Some(stacked)) => {
            let (lines, glyphs, runs, short) = buffers.write(&stacked.lines);
            let mut spots = Vec::new();
            if !blocks.wants.is_empty() {
                for (index, line) in stacked.lines.iter().enumerate() {
                    line.spots(index, blocks.wants, &mut spots);
                }
            }
            let short = !copied(&stacked.boxes, out.boxes) | !copied(&spots, out.spots) | short;
            for Line { row, placed, .. } in stacked.lines.into_iter().filter(|line| !line.row.marked) {
                label.keep(LineName::of(&row, mark.id, mark.start, mark.length), row.logical, placed);
            }
            Lay {
                width: stacked.width,
                height: stacked.height,
                box_width: stacked.box_width,
                lines,
                glyphs,
                runs,
                boxes: stacked.boxes.len(),
                spots: spots.len(),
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

pub fn spots(id: u64, asks: &[SpotAsk], out: &mut [Spot]) -> bool {
    let Some(label) = find::<Label>(id) else { return false };
    label.spots(asks, out, find::<Label>);
    true
}

pub fn character(id: u64, line: LineName, x: f64, fallback: isize) -> Hit {
    let refused = Hit { character: fallback, ..Default::default() };
    find::<Label>(id).map_or(refused, |label| label.hit(line, x, fallback, find::<Label>))
}
