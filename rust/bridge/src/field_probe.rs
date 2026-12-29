use super::{Editor, FAILED_ANSWER, LoomBridgeAnswer, code_text, field_rules, find, guard, lend};
use loom_runtime::{
    controls::{
        Point, caret_places::{CaretPlaces, FieldText, GlyphEdges}, field::TextEdit, field_display::{FieldGeometry, FieldSpot},
        field_geometry::{FieldBytes, FieldLayout, Line, Placement, ShapedField},
    },
    model::Frame,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Row {
    start: usize,
    end: usize,
    lead: f64,
    baseline: f64,
    width: f64,
    rtl: bool,
}

impl super::super::Number for Row {}

#[repr(C)]
#[derive(Clone, Copy)]
struct Glyph {
    byte: u32,
    left: f32,
    right: f32,
    count: u32,
    rtl: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Shape {
    x: extern "C" fn(u32, u32, u32) -> f32,
    byte: extern "C" fn(u32, u32, f32) -> u32,
    glyph: extern "C" fn(u32, u32, u32) -> Glyph,
    extents: extern "C" fn(u32, u32, u32, u32) -> u32,
    edge: extern "C" fn(u32, u32, u32, u32, u32, bool) -> f32,
    block: u32,
    mixed: bool,
    secure: bool,
    wraps: bool,
    hint: bool,
    trailing: bool,
    suffix: bool,
    multiline: bool,
    scroll: f64,
    shift: f64,
    overflow: f64,
    text_width: f64,
    left: f64,
    hang: f64,
    top: f64,
    ascent: f64,
    descent: f64,
    area_x: f64,
    area_y: f64,
    width: f64,
    height: f64,
    held: usize,
    row: usize,
    at_glyph: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Hit {
    offset: usize,
    line: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    column: f64,
    at_glyph: bool,
    available: bool,
    parts: LoomBridgeAnswer,
}

const EMPTY: Hit = Hit {
    offset: 0, line: 0, x: 0., y: 0., width: 0., height: 0., column: f64::NAN,
    at_glyph: false, available: false, parts: FAILED_ANSWER,
};

struct Block<'a> {
    shape: Shape,
    rows: &'a [Row],
    text: FieldText<'a>,
}

impl ShapedField for Block<'_> {
    fn glyph_x(&self, line: usize, byte: usize) -> f64 {
        (self.shape.x)(self.shape.block, line as u32, byte as u32).into()
    }

    fn byte_at(&self, line: usize, x: f64) -> usize {
        (self.shape.byte)(self.shape.block, line as u32, x as f32) as usize
    }

    fn width(&self, line: usize, _: usize) -> f64 { self.rows[line].width }

    fn caret_places(&self, line: usize) -> Option<CaretPlaces> {
        if !self.shape.mixed { return None; }
        self.text.caret_places(line, |byte| self.glyph_x(line, byte), |byte| {
            let g = (self.shape.glyph)(self.shape.block, line as u32, byte as u32);
            GlyphEdges { byte: g.byte as usize, left: g.left.into(), right: g.right.into(), count: g.count as usize, rtl: g.rtl }
        })
    }

    fn is_right_to_left(&self, line: usize) -> bool {
        self.rows.get(line).is_some_and(|row| row.rtl)
            || self.shape.mixed && self.rows.len() == 1 && self.text.is_right_to_left(line)
    }

    fn extents(&self, line: usize, bytes: std::ops::Range<usize>, mut emit: impl FnMut(std::ops::RangeInclusive<f64>)) {
        let (id, line, a, b) = (self.shape.block, line as u32, bytes.start as u32, bytes.end as u32);
        for i in 0..(self.shape.extents)(id, line, a, b) {
            let edge = |end| f64::from((self.shape.edge)(id, line, a, b, i, end));
            let left = edge(false);
            emit(left..=edge(true).max(left));
        }
    }
}

struct Query {
    shape: Shape,
    kind: u32,
    offset: usize,
    step: i64,
    point: Point,
}

impl Query {
    fn perform(self, edit: &TextEdit, prefix: &str, rows: &[Row]) -> Option<Hit> {
        let Query { shape: s, kind, offset, step, point } = self;
        let lines = rows.iter().map(|r| Line { start: r.start, end: r.end, lead: r.lead, baseline: r.baseline }).collect::<Vec<_>>();
        let block = Block { rows, shape: s, text: FieldText { edit, prefix, lines: &lines } };
        let rules = field_rules(None);
        let ends;
        let bytes = if s.secure {
            let mut units = 0;
            ends = loom_strings::characters(edit.text()).map(|ch| { units += ch.encode_utf16().count(); units }).collect::<Vec<_>>();
            FieldBytes::Secure { grapheme_ends: &ends }
        } else {
            FieldBytes::Plain { prefix: prefix.len() }
        };
        let area = Frame { x: s.area_x, y: s.area_y, width: s.width, height: s.height };
        let layout = FieldLayout {
            edit, bytes, shape: &block, lines: &lines,
            placement: Placement { area, clip: area, left: s.left, top: s.top, hang: s.hang, text_width: s.text_width, overflow: s.overflow },
            ascent: s.ascent, descent: s.descent, wraps: s.wraps, hint_at_end: s.hint && s.trailing,
            spot: (s.held != usize::MAX).then_some(FieldSpot { offset: s.held, line: s.row, at_glyph: s.at_glyph }),
        };
        let mut hit = Hit { available: true, ..EMPTY };
        let spot = match kind {
            1 => layout.spot_at(&rules, point).ok()?,
            2 if s.mixed => layout.beside(&rules, offset, step != 0).ok()??,
            3 => layout.edge(offset, step != 0),
            4 => {
                let (spot, column) = layout.vertical(&rules, offset, step, point.x.is_finite().then_some(point.x)).ok()?;
                hit.column = column.unwrap_or(f64::NAN);
                spot
            }
            5 => {
                hit.offset = layout.character_under(&rules, point, s.mixed).ok()?;
                return Some(hit);
            }
            6 => {
                let rect = layout.caret(offset, None);
                (hit.x, hit.y, hit.width, hit.height) = (rect.x, rect.y, rect.width, rect.height);
                return Some(hit);
            }
            7 | 10 => {
                let mut view = loom_runtime::controls::field_viewport::FieldViewport::default();
                (view.scroll, view.shift) = (s.scroll, s.shift);
                hit.available = if kind == 7 {
                    view.reveal_caret(&layout, s.multiline, s.hint, s.suffix)
                } else {
                    view.pull(&mut layout.placement.clone(), s.multiline, point)
                };
                (hit.x, hit.y) = (view.scroll, view.shift);
                return Some(hit);
            }
            11 => {
                hit.available = layout.holds_selection(point);
                return Some(hit);
            }
            8 => {
                hit.available = layout.direction_at(offset);
                return Some(hit);
            }
            9 => {
                hit.parts = crate::bytes(|| {
                    let mut parts = Vec::new();
                    layout.rects(offset..usize::try_from(step).ok()?, |r| {
                        for x in [r.x, r.y, r.width, r.height] { parts.extend_from_slice(&x.to_le_bytes()); }
                    });
                    Some(parts)
                });
                return Some(hit);
            }
            _ => return None,
        };
        (hit.offset, hit.line, hit.at_glyph) = (spot.offset, spot.line, spot.at_glyph);
        Some(hit)
    }
}

control_calls! {
    fn loom_field_hit(id:u64, shape:Shape, rows:*const Row, count:usize, text:*const u8, size:usize, prefix:*const u8, head:usize, kind:u32, offset:usize, step:i64, x:f64, y:f64) -> Hit = EMPTY,
        code_text(prefix, head, EMPTY, |prefix| lend(rows, count, |rows| {
            let Some(rows) = rows else { return EMPTY };
            let query = Query { shape, kind, offset, step, point: Point { x, y } };
            if id == 0 {
                return code_text(text, size, EMPTY, |text| query.perform(&TextEdit::new(text, 0, false), prefix, rows).unwrap_or(EMPTY));
            }
            find::<Editor>(id).and_then(|editor| query.perform(&editor.lock().ok()?.edit, prefix, rows)).unwrap_or(EMPTY)
        }));
}
