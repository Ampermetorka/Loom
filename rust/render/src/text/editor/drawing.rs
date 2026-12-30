use super::{
    layout::Layout,
    lines::common,
    source::{Font, Style, Text},
};
use loom_runtime::{controls::Point, display::Rgba, model::Frame};
use loom_runtime::{
    controls::tooltip::starts_right_to_left,
    layout::host_text::{HostTextFont, HostTextPiece, HostTextStep, MAX_STEPS},
};
use std::{ops::Range, sync::Arc};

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

struct Run<'a> {
    range: Range<usize>,
    style: &'a Style,
    color: Option<Rgba>,
    rtl: bool,
    token: bool,
    x: f64,
}

impl Run<'_> {
    fn joins(&self, next: &Self) -> bool {
        self.token == next.token
            && self.rtl == next.rtl
            && (if self.rtl {
                next.range.end == self.range.start
            } else {
                self.range.end == next.range.start
            })
            && self.color == next.color
            && self.style.decorations == next.style.decorations
            && self.style.kern == next.style.kern
            && (Arc::ptr_eq(&self.style.font, &next.style.font)
                || self.style.font == next.style.font)
    }

    fn is_blank(&self, source: &Text) -> bool {
        !self.token
            && source.units()[self.range.clone()]
                .iter()
                .all(|&u| char::from_u32(u.into()).is_some_and(char::is_whitespace))
    }

    fn letters(self, source: &Text, origin: Point) -> HostTextStep {
        let mut text = if self.token {
            "…".into()
        } else {
            source.string(self.range)
        };
        if self.rtl && !starts_right_to_left(&text) {
            text.insert(0, '\u{200f}');
        }
        let font = &self.style.font;
        HostTextStep::Letters(HostTextPiece {
            text,
            font: HostTextFont {
                family: font.face.clone(),
                size: font.size,
                weight: font.weight,
                features: font.features.clone(),
            },
            kern: self.style.kern,
            flags: font.flags & 9 | self.style.decorations,
            color: self.color,
            x: origin.x + self.x,
            baseline: origin.y,
        })
    }
}

impl Layout {
    pub fn draw(
        &mut self,
        area: Frame,
        scale: f64,
        origin: Point,
        underlines: &[(Range<usize>, Underline)],
        inks: &[(Range<usize>, Rgba)],
        steps: &mut Vec<HostTextStep>,
    ) -> Option<(u32, Option<f64>)> {
        let (lines, first, fills) = self.record(
            area,
            scale,
            origin,
            underlines,
            inks,
            steps,
            |run, text, pen| run.letters(text, pen),
        )?;
        steps.extend(
            fills
                .into_iter()
                .map(|(_, rect, color)| HostTextStep::Fill {
                    rect,
                    color: Some(color),
                }),
        );
        Some((lines, first))
    }

    pub fn picture_frames(
        &mut self,
        area: Frame,
        scale: f64,
        underlines: &[(Range<usize>, Underline)],
    ) -> Option<(Vec<(Range<usize>, Point, bool)>, Vec<(usize, Frame, Rgba)>)> {
        let mut parts = Vec::new();
        let (_, _, fills) = self.record(
            area,
            scale,
            Point::default(),
            underlines,
            &[],
            &mut parts,
            |run, _, mut pen| {
                pen.x += run.x;
                (run.range, pen, run.token)
            },
        )?;
        Some((parts, fills))
    }

    fn record<T>(
        &mut self,
        area: Frame,
        scale: f64,
        origin: Point,
        underlines: &[(Range<usize>, Underline)],
        inks: &[(Range<usize>, Rgba)],
        steps: &mut Vec<T>,
        letters: impl Fn(Run<'_>, &Text, Point) -> T,
    ) -> Option<(u32, Option<f64>, Vec<(usize, Frame, Rgba)>)> {
        let mut lines = 0;
        let mut first = None;
        let mut fills = Vec::new();
        self.drawn(area, |text, line, start, top| {
            let baseline = line.rect.y + top + line.baseline;
            let moved = start as isize - line.offset as isize;
            for part in line.pieces() {
                first.get_or_insert(baseline);
                lines += 1;
                let pen = Point {
                    x: origin.x + part.x,
                    y: origin.y + baseline,
                };
                let mut run: Option<Run<'_>> = None;
                for glyph in &part.shown.glyphs {
                    if steps.len() + fills.len() > MAX_STEPS {
                        return;
                    }
                    let at = if glyph.token {
                        start + part.range.start
                    } else {
                        (glyph.location + moved) as usize
                    };
                    let Some(style) = text.style(at) else {
                        continue;
                    };
                    if !glyph.token && style.attachment.is_some() {
                        continue;
                    }
                    let color = inks
                        .get(inks.partition_point(|(range, _)| range.end <= at))
                        .filter(|(range, _)| range.contains(&at))
                        .map(|(_, color)| *color)
                        .or(style.color);
                    let range = at..at + glyph.length as usize;
                    let next = Run {
                        range,
                        style,
                        color,
                        rtl: glyph.rtl,
                        token: glyph.token,
                        x: glyph.x,
                    };
                    if let Some(last) = run.as_mut().filter(|last| last.joins(&next)) {
                        last.range.start = last.range.start.min(next.range.start);
                        last.range.end = last.range.end.max(next.range.end);
                        last.x = last.x.min(next.x);
                    } else if !glyph.rtl || !next.is_blank(text) {
                        if let Some(last) = run.replace(next) {
                            steps.push(letters(last, text, pen));
                        }
                    }
                }
                if let Some(last) = run {
                    steps.push(letters(last, text, pen));
                }
            }
            let visible = start + line.visible.start..start + line.visible.end;
            let start_mark = underlines.partition_point(|(range, _)| range.end <= visible.start);
            for (range, underline) in underlines[start_mark..]
                .iter()
                .take_while(|(range, _)| range.start < visible.end)
            {
                for (part, style) in text.runs(common(range, &visible)) {
                    if steps.len() + fills.len() > MAX_STEPS {
                        return;
                    }
                    let Some((_, min, max)) = line.extent(&(part.start - start..part.end - start))
                    else {
                        continue;
                    };
                    let (offset, height) = underline.band(&style.font, scale);
                    fills.push((
                        part.start,
                        Frame {
                            x: origin.x + min,
                            y: origin.y + baseline + offset,
                            width: max - min,
                            height,
                        },
                        style.color.unwrap_or([0., 0., 0., 1.]),
                    ));
                }
            }
        });
        if steps.len() + fills.len() > MAX_STEPS {
            return None;
        }
        Some((lines, first, fills))
    }
}
