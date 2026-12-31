use super::walk::LineSource;
use crate::text::{
    block_layout::{Backdrop, Block, Flow, Options},
    line_geometry::{self, Caret, Extent, Run},
};

const END: u8 = 0;

pub trait FlowSource: LineSource {
    fn direction(&self, line: &Self::Line) -> [bool; 2];
    fn heights(&self, line: &Self::Line) -> [f64; 3];
    fn caret(&mut self, line: &Self::Line, index: isize) -> Caret;
    fn extent(&mut self, line: &Self::Line, location: isize, length: isize) -> Extent;
    fn runs(&mut self, line: &Self::Line) -> Vec<Run>;
    fn character(&mut self, line: &Self::Line, x: f64) -> isize;

    fn refuses(&self, _mark: f64, _room: f64) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
pub struct Wrap {
    pub width: f64,
    pub indent: f64,
    pub limit: isize,
    pub start: isize,
    pub done: isize,
    pub truncation: u8,
    pub clips: bool,
}

pub struct Wrapped<L> {
    pub lines: Vec<L>,
    pub truncated: bool,
    pub source: Option<L>,
}

impl<L> Default for Wrapped<L> {
    fn default() -> Self {
        Self { lines: Vec::new(), truncated: false, source: None }
    }
}

pub struct Quoted<L> {
    pub lines: Vec<L>,
    pub origins: Vec<[f64; 2]>,
    pub boxes: Vec<Backdrop>,
    pub source: Option<L>,
    pub flow: Option<Flow>,
}

impl<L> Default for Quoted<L> {
    fn default() -> Self {
        Self { lines: Vec::new(), origins: Vec::new(), boxes: Vec::new(), source: None, flow: None }
    }
}

pub struct Row<L> {
    pub line: L,
    pub start: isize,
    pub length: isize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub flush: f64,
    pub last: bool,
    pub rtl: bool,
    pub quoted: bool,
}

pub struct Paragraph<L> {
    pub rows: Vec<Row<L>>,
    pub boxes: Vec<Backdrop>,
    pub truncated: bool,
    pub flow: Option<Flow>,
}

impl<L> Default for Paragraph<L> {
    fn default() -> Self {
        Self { rows: Vec::new(), boxes: Vec::new(), truncated: false, flow: None }
    }
}

fn count<S: LineSource>(source: &mut S, start: isize, width: f64) -> Result<isize, S::Stop> {
    let suggested = source.suggested(start, width)?;
    if suggested > 0 {
        return Ok(suggested);
    }
    Ok(source.cluster_end(start, width)? - start + 1)
}

fn end<S: LineSource>(source: &S, line: &S::Line) -> isize {
    let measure = source.measure(line);
    measure.start + measure.length
}

fn mark<S: LineSource>(source: &mut S, start: isize, width: f64) -> Result<f64, S::Stop> {
    let at = if width > 0. { source.cluster_end(start, width)? } else { start };
    source.mark(at.min(source.len() - 1), false)
}

fn paragraph_end<S: LineSource>(
    source: &mut S,
    start: isize,
    width: f64,
    mark_width: f64,
    truncation: u8,
) -> Result<Option<S::Line>, S::Stop> {
    if truncation != END {
        return Ok(None);
    }
    let (contents_end, end) = source.paragraph(start)?;
    if contents_end >= end || end >= source.len() {
        return Ok(None);
    }
    let mark = mark(source, start, mark_width)?;
    Ok(Some(source.broken(start, contents_end, width, mark)?))
}

pub fn balanced<S: LineSource>(source: &mut S, width: f64) -> Result<f64, S::Stop> {
    let length = source.len();
    let mut lines = |width: f64, most: isize| -> Result<isize, S::Stop> {
        let (mut start, mut found) = (0, 0);
        while start < length && found <= most {
            start += count(source, start, width)?;
            found += 1;
        }
        Ok(found)
    };
    let target = lines(width, isize::MAX)?;
    if target <= 1 || width >= f64::MAX {
        return Ok(width);
    }
    let (mut low, mut high) = (1., width);
    while high - low > 1. {
        let middle = f64::floor((low + high) / 2.);
        if middle <= low {
            break;
        }
        if lines(middle, target)? > target {
            low = middle;
        } else {
            high = middle;
        }
    }
    Ok(high)
}

pub fn wrap<S: FlowSource>(
    source: &mut S,
    wrap: Wrap,
    out: &mut Wrapped<S::Line>,
) -> Result<(), S::Stop> {
    let Wrap { width, indent, limit, truncation, clips, .. } = wrap;
    let length = source.len();
    let mut start = out.lines.last().map_or(wrap.start, |line| end(source, line));
    while start < length {
        let number = wrap.done + out.lines.len() as isize;
        let room = if number == 0 { width - indent } else { width };
        let count = count(source, start, room)?;
        let is_last = number + 1 == limit && start + count < length;
        let line = if is_last && !clips {
            let rest = source.line(start, length - start)?;
            let line = if let Some(line) = paragraph_end(source, start, room, room, truncation)? {
                line
            } else if source.measure(&rest).ink() > room {
                let mark = mark(source, start, room)?;
                let cut = if source.refuses(mark, room) {
                    None
                } else {
                    source.cut(&rest, room, truncation)?
                };
                match cut {
                    Some(cut) => cut,
                    None => source.line(start, count)?,
                }
            } else {
                rest.clone()
            };
            out.source = Some(rest);
            line
        } else {
            source.line(start, count)?
        };
        out.truncated |= is_last;
        out.lines.push(line);
        start += count;
        if number + 1 >= limit {
            break;
        }
    }
    Ok(())
}

fn advance(
    flow: &mut Flow,
    options: &Options,
    blocks: &[Block],
    boxes: &mut Vec<Backdrop>,
    count: isize,
    width: f64,
    rtl: bool,
) {
    flow.advance(options, blocks, count, width, rtl);
    if flow.merged {
        boxes.pop();
    }
    if flow.changed {
        boxes.push(flow.backdrop);
    }
}

pub fn quoted<S: FlowSource>(
    source: &mut S,
    options: &Options,
    blocks: &[Block],
    truncation: u8,
    out: &mut Quoted<S::Line>,
) -> Result<(), S::Stop> {
    let length = source.len();
    let mut flow = *out.flow.get_or_insert_with(|| Flow::new(options, blocks));
    while !flow.done {
        let slot = flow.slot;
        let count = if slot.skip_break { 1 } else { source.suggested(slot.start, slot.room)? };
        if count <= 0 {
            advance(&mut flow, options, blocks, &mut out.boxes, count, 0., false);
            out.flow = Some(flow);
            break;
        }
        let line = if slot.fit {
            let rest = source.line(slot.start, length - slot.start)?;
            let room = if slot.room > 0. { slot.room } else { options.width };
            let fitted =
                if let Some(line) = paragraph_end(source, slot.start, room, room, truncation)? {
                    Some(line)
                } else if source.measure(&rest).ink() > room {
                    let mark = mark(source, slot.start, room)?;
                    Some(if source.refuses(mark, room) {
                        source.marked()?
                    } else {
                        source.shortened(&rest, room, truncation)?
                    })
                } else {
                    None
                };
            match fitted {
                Some(line) => {
                    out.source = Some(rest);
                    line
                }
                None => rest,
            }
        } else {
            source.line(slot.start, count)?
        };
        let width = source.measure(&line).ink();
        out.lines.push(line);
        out.origins.push([slot.leading, slot.baseline]);
        advance(&mut flow, options, blocks, &mut out.boxes, count, width, false);
        out.flow = Some(flow);
    }
    Ok(())
}

pub fn paragraph<S: FlowSource>(
    source: &mut S,
    options: &Options,
    blocks: &[Block],
    reserve: f64,
    truncation: u8,
    out: &mut Paragraph<S::Line>,
) -> Result<(), S::Stop> {
    let length = source.len();
    let mut flow = *out.flow.get_or_insert_with(|| Flow::new(options, blocks));
    while !flow.done {
        let slot = flow.slot;
        let count = if slot.skip_break { 1 } else { source.suggested(slot.start, slot.room)? };
        if count <= 0 {
            advance(&mut flow, options, blocks, &mut out.boxes, count, 0., false);
            out.flow = Some(flow);
            continue;
        }
        let (line, start, taken) = if slot.fit {
            let room = options.width - reserve;
            let (line, truncated) = if let Some(line) =
                paragraph_end(source, slot.start, room, slot.room, truncation)?
            {
                (line, true)
            } else {
                let rest = source.closing(slot.start, length - slot.start)?;
                if source.measure(&rest).ink() > options.width {
                    mark(source, slot.start, slot.room)?;
                    (source.shortened(&rest, room, truncation)?, true)
                } else {
                    (rest, false)
                }
            };
            out.truncated |= truncated;
            let measure = source.measure(&line);
            let start = measure.start.max(0);
            let taken = (measure.start + measure.length).min(length) - start;
            (line, if taken > 0 { start } else { 0 }, taken.max(0))
        } else {
            (source.line(slot.start, count)?, slot.start, count)
        };
        let [starts, contains] = source.direction(&line);
        let rtl = if options.limit == out.rows.len() as isize + 1 { contains } else { starts };
        let width = source.measure(&line).ink();
        advance(&mut flow, options, blocks, &mut out.boxes, count, width, rtl);
        out.flow = Some(flow);
        out.rows.push(Row {
            line,
            start,
            length: taken,
            x: slot.leading,
            y: slot.baseline,
            width: flow.line_width,
            flush: flow.flush,
            last: slot.fit,
            rtl,
            quoted: slot.index >= 0,
        });
    }
    Ok(())
}

impl<'a, F> FlowSource for super::Clusters<'_, 'a, F>
where
    F: FnMut(isize, bool) -> Result<super::Mark<'a>, super::Missing>,
{
    fn direction(&self, line: &super::Line) -> [bool; 2] {
        [line.row.starts_rtl, line.row.contains_rtl]
    }

    fn heights(&self, line: &super::Line) -> [f64; 3] {
        [line.row.ascent, line.row.descent, line.row.leading]
    }

    fn caret(&mut self, line: &super::Line, index: isize) -> Caret {
        let row = &line.row;
        let logical = row.logical.max(0) as usize;
        line_geometry::caret(&line.placed, logical, row.location, row.length, index)
    }

    fn extent(&mut self, line: &super::Line, location: isize, length: isize) -> Extent {
        line_geometry::extent(&line.placed, location, length)
    }

    fn runs(&mut self, line: &super::Line) -> Vec<Run> {
        let mut runs = vec![Run::default(); line.placed.len()];
        let found = line_geometry::runs(&line.placed, &mut runs).unwrap_or(0);
        runs.truncate(found);
        runs
    }

    fn character(&mut self, line: &super::Line, x: f64) -> isize {
        line_geometry::hit(&line.placed, x, line.row.location).character
    }

    fn refuses(&self, mark: f64, room: f64) -> bool {
        mark > room
    }
}

#[cfg(test)]
pub(super) mod tests;
