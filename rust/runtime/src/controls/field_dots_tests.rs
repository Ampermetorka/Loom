use super::*;
use crate::controls::field::TextEdit;

struct Monospace<'a>(&'a [Line]);

impl ShapedField for Monospace<'_> {
    fn glyph_x(&self, line: usize, byte: usize) -> f64 {
        (byte - self.0[line].start) as f64 * 8.
    }
    fn byte_at(&self, _: usize, _: f64) -> usize {
        unreachable!()
    }
    fn extents(&self, line: usize, bytes: Range<usize>, mut emit: impl FnMut(RangeInclusive<f64>)) {
        emit(self.glyph_x(line, bytes.start)..=self.glyph_x(line, bytes.end));
    }
}

fn field<'a>(
    edit: &'a TextEdit,
    shape: &'a Monospace<'a>,
    scroll: f64,
) -> FieldLayout<'a, Monospace<'a>> {
    let area = Frame {
        x: 4.,
        y: 0.,
        width: 400.,
        height: 90.,
    };
    FieldLayout {
        edit,
        bytes: FieldBytes::Plain { prefix: 0 },
        shape,
        lines: shape.0,
        placement: Placement {
            area,
            clip: area,
            left: area.x,
            top: -scroll,
            hang: 0.,
            text_width: 400.,
            overflow: 0.,
        },
        ascent: 12.,
        descent: 4.,
        hint_at_end: false,
        wraps: true,
        spot: None,
    }
}

fn lines(part: usize, count: usize) -> Vec<Line> {
    (0..count)
        .map(|i| Line {
            start: i * part,
            end: (i + 1) * part,
            lead: 0.,
            baseline: 12. + 18. * i as f64,
        })
        .collect()
}

fn dots<S: ShapedField>(layout: &FieldLayout<'_, S>, mark: Range<usize>) -> Vec<Frame> {
    let mut found = Vec::new();
    layout.dots(&[mark], |dot| found.push(dot));
    found
}

#[test]
fn dots_lie_under_the_word() {
    let text = "hello wrold hello";
    let edit = TextEdit::new(text, 0, true);
    let lines = lines(text.len(), 1);
    let shape = Monospace(&lines);
    let layout = field(&edit, &shape, 0.);
    let mut word = Vec::new();
    layout.rects(6..11, |frame| word.push(frame));
    let word = word[0];
    let found = dots(&layout, 6..11);
    assert!(found.len() > 3);
    for dot in found {
        assert!(dot.x >= word.x && dot.x + dot.width <= word.x + word.width + 0.01);
        assert!(dot.y > word.y + 12. - 1. && dot.y + dot.height <= word.y + word.height + 0.01);
    }
}

#[test]
fn every_mark_on_a_visible_line_has_dots_and_no_other() {
    for part in ["hello wrold teh ", "שלום wrold עולם ", "hello שלום עולם "] {
        let text = part.repeat(40);
        let edit = TextEdit::new(&text, 0, true);
        let lines = lines(part.len(), 40);
        let shape = Monospace(&lines);
        let mut words = Vec::new();
        let mut start = 0;
        for word in text.split_terminator(' ') {
            let end = start + word.encode_utf16().count();
            words.push(start..end);
            start = end + 1;
        }
        assert!(words.len() > 70);
        let mut shown = 0;
        for step in 0..=((40. * 18. - 90.) / 7.) as usize {
            let layout = field(&edit, &shape, step as f64 * 7.);
            for word in &words {
                let mut visible = false;
                layout.rects(word.clone(), |frame| {
                    visible |= frame.y + frame.height > 0. && frame.y < 90.
                });
                assert_eq!(
                    !dots(&layout, word.clone()).is_empty(),
                    visible,
                    "{word:?} at {step}"
                );
                shown += usize::from(visible);
            }
        }
        assert!(shown > 100);
    }
}

#[test]
fn an_empty_field_has_no_words_in_sight() {
    let edit = TextEdit::new("", 0, true);
    let lines = lines(20, 12);
    let shape = Monospace(&lines);
    assert_eq!(field(&edit, &shape, 0.).visible(), 0..0);
}
