use super::*;
use crate::controls::{
    Point,
    caret_places::{CaretPlaces, Letter},
    characters::Characters,
    field::{Grapheme, TextEdit},
    field_style::FieldMode,
    field_viewport::FieldViewport,
};
use crate::layout::{style::Align, tree::Kind};
use std::borrow::Cow;

struct Rules;

impl Characters for Rules {
    fn non_ascii(&self, text: &str) -> Option<Cow<'_, [Grapheme]>> {
        let graphemes = loom_strings::characters(text).map(|cluster| Grapheme {
            bytes: cluster.len(),
            ..Grapheme::default()
        });
        Some(graphemes.collect())
    }
}

struct Monospace<'a>(&'a [Line]);

impl ShapedField for Monospace<'_> {
    fn glyph_x(&self, line: usize, byte: usize) -> f64 {
        (byte - self.0[line].start) as f64 * 10.
    }
    fn byte_at(&self, line: usize, x: f64) -> usize {
        let line = self.0[line];
        (line.start + (x / 10.).round().max(0.) as usize).min(line.end)
    }
    fn extents(&self, line: usize, bytes: Range<usize>, mut emit: impl FnMut(RangeInclusive<f64>)) {
        emit(self.glyph_x(line, bytes.start)..=self.glyph_x(line, bytes.end));
    }
}

fn line(start: usize, end: usize, index: usize) -> Line {
    Line {
        start,
        end,
        lead: 0.,
        baseline: 8. + 10. * index as f64,
    }
}

fn field<'a>(
    edit: &'a TextEdit,
    shape: &'a Monospace<'a>,
    prefix: usize,
    width: f64,
    shift: f64,
) -> FieldLayout<'a, Monospace<'a>> {
    let area = Frame {
        x: 10.,
        y: 0.,
        width,
        height: 60.,
    };
    let text_width = shape
        .0
        .iter()
        .map(|line| (line.end - line.start) as f64 * 10.)
        .fold(0., f64::max);
    FieldLayout {
        edit,
        bytes: FieldBytes::Plain { prefix },
        shape,
        lines: shape.0,
        placement: Placement {
            area,
            clip: area,
            left: area.x - shift,
            top: 0.,
            hang: 0.,
            text_width,
            overflow: 0.,
        },
        ascent: 8.,
        descent: 2.,
        hint_at_end: false,
        wraps: edit.multiline,
        spot: None,
    }
}

fn mode() -> FieldMode {
    FieldMode {
        kind: Kind::TextField,
        multiline: false,
        wraps: false,
        mirrored: false,
        hint: false,
        align: Align::Start,
    }
}

#[test]
fn the_caret_and_the_selection_stand_between_the_prefix_and_the_suffix() {
    let edit = TextEdit::new("news", 0, false);
    let lines = [line(0, "@newsbot".len(), 0)];
    let shape = Monospace(&lines);
    let layout = field(&edit, &shape, "@".len(), 200., 0.);
    assert_eq!(layout.caret(0, None).x, 10. + 10. * "@".len() as f64);
    assert_eq!(layout.caret(4, None).x, 10. + 10. * "@news".len() as f64);
    let mut selected = Vec::new();
    layout.rects(0..4, |mark| selected.push((mark.x, mark.x + mark.width)));
    assert_eq!(
        selected,
        [(layout.caret(0, None).x, layout.caret(4, None).x)]
    );
}

#[test]
fn a_press_on_an_affix_puts_the_caret_at_that_end_of_the_text() {
    let edit = TextEdit::new("news", 0, false);
    let lines = [line(0, "@newsbot".len(), 0)];
    let shape = Monospace(&lines);
    let layout = field(&edit, &shape, 1, 200., 0.);
    let at = |x| layout.spot_at(&Rules, Point { x, y: 5. }).unwrap().offset;
    assert_eq!(at(11.), 0);
    assert_eq!(at(10. + 80. + 20.), 4);
}

#[test]
fn a_prefix_wider_than_the_field_leaves_the_caret_in_view() {
    let prefix = "https://t.me/addemoji/";
    let mut edit = TextEdit::new("news", 0, false);
    let lines = [line(0, prefix.len() + 4, 0)];
    let shape = Monospace(&lines);
    let mut view = FieldViewport::default();
    for offset in [0, edit.length()] {
        edit.select(offset, offset);
        let layout = field(&edit, &shape, prefix.len(), 70., view.shift);
        view.reveal_caret(&layout, mode().multiline, false, false);
        let layout = field(&edit, &shape, prefix.len(), 70., view.shift);
        let caret = layout.caret(offset, None);
        assert!(caret.x >= 9., "{offset}");
        assert!(caret.x + caret.width <= 10. + 70. + 1., "{offset}");
    }
}

#[test]
fn the_arrows_step_back_through_the_lines_of_a_wrapped_prefix() {
    let prefix = "https://example.com/";
    let edit = TextEdit::new("one two three four five six", 0, true);
    let label = prefix.len() + edit.text().len();
    let lines: Vec<_> = (0..label.div_ceil(12))
        .map(|i| line(i * 12, (i * 12 + 12).min(label), i))
        .collect();
    assert!(lines.len() > 2);
    let shape = Monospace(&lines);
    let layout = field(&edit, &shape, prefix.len(), 120., 0.);
    let mut caret = edit.length();
    assert_eq!(layout.edge(caret, true).offset, caret);
    for _ in 0..lines.len() {
        caret = layout.vertical(&Rules, caret, -1, None).unwrap().0.offset;
    }
    assert_eq!(caret, 0);
    assert_eq!(layout.edge(0, false).offset, 0);
}

#[test]
fn the_caret_of_an_empty_field_stands_after_its_prefix() {
    let edit = TextEdit::new("", 0, false);
    let lines = [line(0, "t.me/".len(), 0)];
    let shape = Monospace(&lines);
    let layout = field(&edit, &shape, "t.me/".len(), 200., 0.);
    assert_eq!(layout.caret(0, None).x, 10. + 10. * "t.me/".len() as f64);
}

struct Hebrew(CaretPlaces);

impl ShapedField for Hebrew {
    fn glyph_x(&self, _: usize, byte: usize) -> f64 {
        byte as f64
    }
    fn byte_at(&self, _: usize, _: f64) -> usize {
        "@".len()
    }
    fn caret_places(&self, _: usize) -> Option<CaretPlaces> {
        Some(self.0.clone())
    }
    fn is_right_to_left(&self, _: usize) -> bool {
        true
    }
    fn extents(&self, _: usize, _: Range<usize>, _: impl FnMut(RangeInclusive<f64>)) {}
}

#[test]
fn the_caret_of_a_right_to_left_text_runs_leftwards_between_its_affixes() {
    let edit = TextEdit::new("שלום", 0, false);
    let letters: Vec<_> = (0..4)
        .map(|unit| {
            let right = 50. - 10. * unit as f64;
            Letter {
                start: unit,
                end: unit + 1,
                leading: right,
                trailing: right - 10.,
                rtl: true,
            }
        })
        .collect();
    let shape = Hebrew(CaretPlaces::new(&letters, true, false));
    let lines = [line(0, "@שלום!".len(), 0)];
    let area = Frame {
        x: 10.,
        y: 0.,
        width: 70.,
        height: 20.,
    };
    let layout = FieldLayout {
        edit: &edit,
        bytes: FieldBytes::Plain { prefix: 1 },
        shape: &shape,
        lines: &lines,
        placement: Placement {
            area,
            clip: area,
            left: area.x,
            top: 0.,
            hang: 0.,
            text_width: 60.,
            overflow: 0.,
        },
        ascent: 8.,
        descent: 2.,
        hint_at_end: false,
        wraps: false,
        spot: None,
    };
    assert!(layout.caret(0, None).x > layout.caret(4, None).x);
    assert!(layout.caret(0, None).x < area.x + area.width - 10. + 2.);
    assert_eq!(
        layout
            .spot_at(
                &Rules,
                Point {
                    x: area.x + area.width - 1.,
                    y: 5.
                }
            )
            .unwrap()
            .offset,
        0
    );
}
