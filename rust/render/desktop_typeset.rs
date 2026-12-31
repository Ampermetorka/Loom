use super::{Error, TableRange, desktop_rows, resources};
use crate::desktop::text::{self, Typed};
use loom_render::{
    page_text::{FieldLines, LINE_BREAKS},
    text::{FirstLineIndent, LineGrid},
};
use safer_ffi::prelude::*;
use std::cell::RefCell;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomLayAsk {
    pub width: f64,
    pub indent: f64,
    pub line_height: f64,
    pub limit: u32,
    pub cut: u8,
    pub indents_from_right: bool,
    pub editing: bool,
    pub in_field: bool,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomLaidLine {
    pub start: u32,
    pub end: u32,
    pub head: u32,
    pub tail: u32,
    pub cut: bool,
    pub right_to_left: bool,
    pub flows_right_to_left: bool,
    pub x: f64,
    pub baseline: f64,
    pub advance: f64,
    pub trailing: f64,
    pub ascent: f64,
    pub descent: f64,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomLaidText {
    pub lines: u32,
    pub width: f64,
    pub height: f64,
    pub line_height: f64,
    pub advance: f64,
    pub ascent: f64,
    pub descent: f64,
    pub lower: f64,
    pub upper: f64,
    pub ellipsis: u32,
    pub truncated: bool,
}

thread_local! {
    static SHAPES: RefCell<resources::Paragraphs> = RefCell::default();
}

fn face(typed: &Typed) -> resources::Face<'_> {
    resources::Face { family: &typed.family, size: typed.size, weight: typed.weight, flags: typed.flags, color: 255 }
}

#[ffi_export]
pub fn loom_text_lay(ask: LoomLayAsk, mut lines: c_slice::Mut<'_, LoomLaidLine>) -> LoomLaidText {
    let (text, typed, base) = text::typed();
    SHAPES.with_borrow_mut(|cache| {
        let Some(base) = base.as_ref().or_else(|| typed.first().map(|(_, style)| style)) else { return LoomLaidText::default() };
        let spans = typed
            .iter()
            .map(|(range, style)| {
                let bytes = TableRange { start: range.start as u32, count: range.len() as u32 };
                resources::Span { bytes, face: face(style), gap: style.gap, kern: style.kern, attachment: style.attachment }
            })
            .collect();
        lay(cache, &text, spans, face(base), ask, &mut lines).unwrap_or_else(|_| {
            if let Some(line) = lines.first_mut() {
                *line = LoomLaidLine::default();
            }
            LoomLaidText { lines: 1, lower: 1., ellipsis: u32::MAX, ..Default::default() }
        })
    })
}

fn lay<'a>(
    cache: &mut resources::Paragraphs,
    text: &str,
    spans: Vec<resources::Span<'a>>,
    base: resources::Face<'a>,
    ask: LoomLayAsk,
    lines: &mut [LoomLaidLine],
) -> Result<LoomLaidText, Error> {
    use desktop_rows::{Cut, Flow};
    let cut = [Cut::End, Cut::Middle, Cut::Start, Cut::Balance, Cut::Clip].get(usize::from(ask.cut)).copied().unwrap_or(Cut::End);
    let limit = match ask.limit {
        0 if matches!(cut, Cut::Middle | Cut::Start) => 1,
        0 => usize::MAX,
        limit => limit as usize,
    };
    let width = ask.width.max(0.);
    let indent = FirstLineIndent::new(ask.indent, width, ask.indents_from_right);
    let mut laid = desktop_rows::faces(cache, text, spans, base, width, indent, limit, cut, Flow::Page(None))?;
    let metrics = base.metrics()?;
    let (ascent, descent) = (f64::from(metrics.ascent), f64::from(metrics.descent));
    let line_height = if ask.in_field {
        laid.grid = FieldLines::grid(ascent, descent);
        laid.grid.advance()
    } else if ask.line_height >= 0. {
        laid.grid = LineGrid::fixed_height(ascent, descent, ask.line_height);
        ask.line_height
    } else {
        (ascent + descent).floor()
    };
    let rows = if text.is_empty() { 0 } else { laid.rows.len() };
    let opens_line = ask.editing && text.ends_with(LINE_BREAKS) && !laid.truncated(text) && rows < limit;
    let count = rows + usize::from(opens_line);
    let mut answer = LoomLaidText {
        lines: count as u32,
        line_height,
        advance: laid.grid.advance(),
        ascent,
        descent,
        lower: 1.,
        ellipsis: u32::MAX,
        truncated: laid.truncated(text),
        ..Default::default()
    };
    let Some(lines) = lines.get_mut(..count) else { return Ok(answer) };
    let room = desktop_rows::Room { width, indent: indent.width(), limit, cut };
    let reach = desktop_rows::reach(cache, text, &laid, room)?;
    answer.width = reach.width;
    answer.ellipsis = reach.ellipsis.unwrap_or(u32::MAX);
    answer.height = answer.advance * count.max(1) as f64;
    if let Some([lower, upper]) = reach.served.filter(|_| ask.indent == 0. && !ask.editing) {
        (answer.lower, answer.upper) = (lower, upper);
    }
    let heights = laid.line_metrics()?;
    for (index, (line, row)) in lines.iter_mut().zip(&laid.rows).enumerate() {
        let cut = row.cut.unwrap_or(TableRange { start: 0, count: 0 });
        *line = LoomLaidLine {
            start: row.bytes.start,
            end: loom_render::text::line_end(text, row.bytes.start as usize, (row.bytes.start + row.bytes.count) as usize) as u32,
            head: cut.start,
            tail: cut.start + cut.count,
            cut: row.cut.is_some(),
            right_to_left: text::loom_text_right_to_left(laid.block.handle(), index as u32),
            flows_right_to_left: text::loom_text_right_to_left(laid.block.handle(), index as u32),
            x: if index == 0 && !ask.indents_from_right { indent.width() } else { 0. },
            baseline: laid.grid.baseline(index),
            advance: reach.advances[index][0],
            trailing: reach.advances[index][1],
            ascent: heights[index].0,
            descent: heights[index].1,
        };
    }
    if opens_line && let Some(line) = lines.last_mut() {
        let (start, end) = (text.len() as u32, text.len() as u32);
        *line = LoomLaidLine { start, end, baseline: laid.grid.baseline(rows), ascent, descent, ..Default::default() };
    }
    if ask.editing {
        let starts: Vec<_> = lines.iter().map(|line| line.start).collect();
        for (line, rtl) in lines.iter_mut().zip(FieldLines::paragraph_directions(text, starts.into_iter())) {
            line.right_to_left = rtl;
        }
    }
    Ok(answer)
}
