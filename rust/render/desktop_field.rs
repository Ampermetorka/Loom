use super::super::resources::{LineGrid, Row};
use crate::desktop::text;
use loom_render::{
    Frame,
    drawing::Ink,
    list::TextLine,
    page_text::{
        TextOutput,
        caret_places::FieldText,
        field_display::{ActiveField, FieldInks, FieldPaint},
        field_geometry::{FieldBytes, FieldLayout, Line, Placement, ShapedField},
    },
    runtime::{Align, DisplayLayer, Op, PageLayout, Size},
};
use std::ops::{Range, RangeInclusive};

pub(in crate::desktop) struct Shape<'a> {
    rows: &'a [TextLine],
    text: FieldText<'a>,
}

impl<'a> Shape<'a> {
    pub(in crate::desktop) fn new(rows: &'a [TextLine], lines: &'a [Line], active: &'a ActiveField) -> Self {
        Self { rows, text: FieldText { prefix: &active.prefix, edit: &active.edit, lines } }
    }
}

impl ShapedField for Shape<'_> {
    fn glyph_x(&self, line: usize, byte: usize) -> f64 {
        let row = self.rows[line];
        text::loom_text_x(row.block, row.line, byte as u32).into()
    }

    fn caret_x(&self, line: usize, unit: usize) -> Option<f64> {
        if !self.rows.iter().any(|row| text::loom_text_right_to_left(row.block, row.line)) {
            return None;
        }
        let glyph = |byte| text::batch::glyph_edges(self.rows[line], byte);
        let places = self.text.caret_places(line, |byte| self.glyph_x(line, byte), glyph)?;
        places.place(unit).map(|place| place.x)
    }

    fn extents(&self, line: usize, bytes: Range<usize>, mut emit: impl FnMut(RangeInclusive<f64>)) {
        let row = self.rows[line];
        let (start, end) = (bytes.start as u32, bytes.end as u32);
        for i in 0..text::loom_text_extents(row.block, row.line, start, end) {
            let edge = |right| {
                f64::from(text::loom_text_extent_edge(
                    row.block, row.line, start, end, i, right,
                ))
            };
            emit(edge(false)..=edge(true));
        }
    }
}

pub(in crate::desktop) fn shift(
    output: &mut TextOutput<'_>,
    area: Frame,
    size: Size,
    block: u32,
    rows: &[Row],
    grid: &LineGrid,
    has_suffix: bool,
) -> [f64; 2] {
    let Some(active) = output.active_field() else {
        return [0.; 2];
    };
    let (mut lines, mut drawn) = (Vec::with_capacity(rows.len()), Vec::with_capacity(rows.len()));
    for (index, row) in rows.iter().enumerate() {
        let (start, baseline) = (row.bytes.start as usize, grid.baseline(index));
        lines.push(Line { start, end: start + row.bytes.count as usize, lead: 0., baseline });
        drawn.push(TextLine { block, line: index as u32, x: 0., baseline: baseline as f32, scale: 1., opacity: 1., tint: None });
    }
    let height = [text::loom_text_ascent(block), text::loom_text_descent(block)].map(f64::from);
    output.field_shift(area, size, &Shape::new(&drawn, &lines, active), &lines, height, has_suffix)
}

pub(super) fn paint(
    layout: &PageLayout,
    layer: &DisplayLayer,
    area: Frame,
    glyphs: Op,
    rows: &[TextLine],
) -> Option<Vec<Op>> {
    let active = layout.active_field(layer.instance)?;
    let rows = if layout.layout.tree.n(layer.element).kind == loom_render::Kind::TokenField {
        &rows[rows.partition_point(|row| row.tint.is_some())..]
    } else {
        rows
    };
    let first = rows.first()?;
    let Op::Text { color, align, .. } = glyphs else {
        return None;
    };
    let lines: Vec<_> = rows
        .iter()
        .map(|row| {
            let left = text::loom_text_byte(row.block, row.line, -f32::MAX) as usize;
            let right = text::loom_text_byte(row.block, row.line, f32::MAX) as usize;
            Line {
                start: left.min(right),
                end: left.max(right),
                lead: f64::from(row.x) - area.x,
                baseline: row.baseline.into(),
            }
        })
        .collect();
    let hint = active.prefix.is_empty() && active.edit.text().is_empty();
    let field = FieldLayout {
        edit: &active.edit,
        bytes: FieldBytes::Plain {
            prefix: active.prefix.len(),
        },
        shape: &Shape::new(rows, &lines, active),
        lines: &lines,
        placement: Placement {
            area,
            clip: area,
            left: area.x,
            top: 0.,
            hang: 0.,
            text_width: area.width,
            overflow: 0.,
        },
        ascent: text::loom_text_ascent(first.block).into(),
        descent: text::loom_text_descent(first.block).into(),
        hint_at_end: hint && align == Align::End,
        wraps: active.edit.multiline,
        spot: None,
    };
    let mut inks = FieldInks::from_theme(&layout.theme, Ink::NONE, Ink::NONE);
    inks.foreground = color;
    if let Some(caret) = active.caret {
        inks.caret = caret;
    }
    let mut ops = Vec::new();
    let mut blink = active.blink;
    FieldPaint {
        active: Some((&active.edit, &mut blink)),
        drop: None,
        key_window: active.key_window,
        time: layout.field_time().unwrap_or(0.),
        inks: &inks,
    }
    .paint(&field, &[glyphs], &mut ops);
    Some(ops)
}
