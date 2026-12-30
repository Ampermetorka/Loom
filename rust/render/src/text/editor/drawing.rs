use super::{layout::Layout, lines::common, source::Font};
use crate::text::line_geometry::Placed;
use loom_runtime::{controls::Point, model::Frame};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Underline {
    Marked,
    Clause,
}

impl Underline {
    fn band(self, font: &Font, scale: f64) -> (f64, f64) {
        let (lift, lines) = if self == Self::Clause {
            (1.75, 2.)
        } else {
            (1.5, 1.)
        };
        let top = -font.underline - font.thickness * lift;
        (
            (top * scale + 1. / 3.).floor() / scale,
            (font.thickness * lines * scale).ceil() / scale,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub range: Range<usize>,
    pub origin: Point,
    pub kept: usize,
    pub glyphs: Vec<Placed>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub character: usize,
    pub frame: Frame,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub pieces: Vec<Piece>,
    pub fills: Vec<Fill>,
    pub line_height: f64,
}

impl Layout {
    pub fn drawing(
        &mut self,
        area: Frame,
        scale: f64,
        underlines: &[(Range<usize>, Underline)],
    ) -> Option<Drawing> {
        let mut drawing = Drawing::default();
        self.drawn(area, |text, line, start, top| {
            let baseline = line.rect.y + top + line.baseline;
            drawing.line_height = drawing.line_height.max(line.used.height);
            let moved = start as isize - line.offset as isize;
            for part in line.pieces() {
                let glyphs = part.shown.glyphs.iter();
                let glyphs = glyphs
                    .map(|glyph| Placed {
                        location: glyph.location + moved,
                        ..*glyph
                    })
                    .collect();
                drawing.pieces.push(Piece {
                    range: start + part.range.start..start + part.range.end,
                    origin: Point {
                        x: part.x,
                        y: baseline,
                    },
                    kept: part.shown.kept,
                    glyphs,
                });
            }
            let visible = start + line.visible.start..start + line.visible.end;
            for (range, underline) in underlines {
                for (part, style) in text.runs(common(range, &visible)) {
                    let Some((_, min, max)) = line.extent(&(part.start - start..part.end - start))
                    else {
                        continue;
                    };
                    let (offset, height) = underline.band(&style.font, scale);
                    drawing.fills.push(Fill {
                        character: part.start,
                        frame: Frame {
                            x: min,
                            y: baseline + offset,
                            width: max - min,
                            height,
                        },
                    });
                }
            }
        });
        (!drawing.pieces.is_empty()).then_some(drawing)
    }
}
