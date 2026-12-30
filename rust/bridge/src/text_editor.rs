#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes, keep, with};
use loom_render::text::editor::{
    Attachment, Cell, Edge, Editor, Font, Given, Layout, ParagraphStyle, Rules, Selection,
    Settings, Style, Styled, Typing, Underline, Words,
};
use loom_runtime::{controls::Point, model::Frame};
use std::{
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*head)
    }

    fn flag(&mut self) -> Option<bool> {
        self.take::<1>().map(|byte| byte != [0])
    }

    fn count(&mut self) -> Option<usize> {
        self.take().map(|bytes| u32::from_le_bytes(bytes) as usize)
    }

    fn number(&mut self) -> Option<f64> {
        self.take()
            .map(f64::from_le_bytes)
            .filter(|number| number.is_finite())
    }

    fn text(&mut self) -> Option<String> {
        let count = self.count()?;
        let (text, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }

    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.count()?;
        (0..count).map(|_| item(self)).collect()
    }

    fn some<T>(&mut self, item: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        if self.flag()? {
            item(self).map(Some)
        } else {
            Some(None)
        }
    }

    fn range(&mut self) -> Option<Range<usize>> {
        let range = self.count()?..self.count()?;
        (range.start <= range.end).then_some(range)
    }

    fn point(&mut self) -> Option<Point> {
        Some(Point {
            x: self.number()?,
            y: self.number()?,
        })
    }

    fn frame(&mut self) -> Option<Frame> {
        Some(Frame {
            x: self.number()?,
            y: self.number()?,
            width: self.number()?,
            height: self.number()?,
        })
    }

    fn font(&mut self) -> Option<Arc<Font>> {
        Some(Arc::new(Font {
            face: self.text()?,
            family: self.text()?,
            features: self.text()?,
            size: self.number()?,
            weight: self.number()?,
            flags: self.count()? as u32,
            monospaced: self.flag()?,
            ascender: self.number()?,
            descender: self.number()?,
            leading: self.number()?,
            underline: self.number()?,
            thickness: self.number()?,
        }))
    }

    fn paragraph(&mut self) -> Option<ParagraphStyle> {
        Some(ParagraphStyle {
            alignment: match self.take()? {
                [0] => Edge::Natural,
                [1] => Edge::Left,
                [2] => Edge::Right,
                [3] => Edge::Center,
                _ => return None,
            },
            justified: self.flag()?,
            base: self.some(Self::flag)?,
            first_indent: self.number()?,
            indent: self.number()?,
            tail_indent: self.number()?,
            line_spacing: self.number()?,
            before: self.number()?,
            after: self.number()?,
            multiple: self.number()?,
            minimum: self.number()?,
            maximum: self.number()?,
        })
    }

    fn style(&mut self, fonts: &[Arc<Font>]) -> Option<Arc<Style>> {
        Some(Arc::new(Style {
            font: fonts.get(self.count()?)?.clone(),
            kern: self.number()?,
            paragraph: self.paragraph()?,
            attachment: self.some(|input| {
                Some(Attachment {
                    width: input.number()?,
                    height: input.number()?,
                    offset: input.number()?,
                })
            })?,
        }))
    }

    fn rules(&mut self) -> Option<Rules> {
        let value = |input: &mut Self| Some((input.count()?, input.number()?));
        Some(Rules {
            lines: self.list(|input| Some((input.count()?, input.number()?, input.number()?)))?,
            tall: self.list(|input| {
                Some((
                    input.count()?,
                    input.number()?,
                    input.number()?,
                    input.number()?,
                ))
            })?,
            before: self.list(value)?,
            after: self.list(value)?,
        })
    }

    fn line(&mut self) -> Option<Given> {
        Some(Given {
            range: self.range()?,
            rect: self.frame()?,
            used: self.frame()?,
            baseline: self.number()?,
            cells: self.list(|input| {
                let range = input.range()?;
                Some(Cell {
                    start: range.start,
                    length: range.len(),
                    min: input.number()?,
                    max: input.number()?,
                    rtl: input.flag()?,
                })
            })?,
            carets: self.list(|input| Some((input.count()?, input.number()?)))?,
            turned: self.list(Self::range)?,
        })
    }

    fn selection(&mut self, editor: &mut Editor) -> Option<Selection> {
        let length = editor.layout.text().len();
        let selection = Selection {
            anchor: self.count().filter(|&at| at <= length)?,
            head: self.count().filter(|&at| at <= length)?,
            upstream: self.flag()?,
            goal: None,
        };
        editor.editing.windows = self.flag()?;
        editor.editing.mac = self.flag()?;
        Some(selection)
    }

    fn words(&mut self) -> Option<Words> {
        Some(if self.flag()? {
            Words::Edges(self.range()?)
        } else {
            Words::Cuts(self.list(Self::count)?)
        })
    }

    fn end<T>(&self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

#[derive(Default)]
struct Output(Vec<u8>);

impl Output {
    fn flag(&mut self, flag: bool) { self.0.push(flag.into()); }

    fn count(&mut self, count: usize) { self.0.extend((count as u32).to_le_bytes()); }

    fn number(&mut self, number: f64) { self.0.extend(number.to_le_bytes()); }

    fn list<T>(&mut self, items: impl ExactSizeIterator<Item = T>, mut item: impl FnMut(&mut Self, T)) {
        self.count(items.len());
        for value in items {
            item(self, value);
        }
    }

    fn some<T>(&mut self, value: Option<T>, item: impl FnOnce(&mut Self, T)) {
        self.flag(value.is_some());
        if let Some(value) = value {
            item(self, value);
        }
    }

    fn range(&mut self, range: &Range<usize>) {
        self.count(range.start);
        self.count(range.end);
    }

    fn point(&mut self, point: Point) {
        self.number(point.x);
        self.number(point.y);
    }

    fn frame(&mut self, frame: Frame) {
        for number in [frame.x, frame.y, frame.width, frame.height] {
            self.number(number);
        }
    }
}

struct State {
    range: Range<usize>,
    units: Vec<u16>,
    runs: Vec<Styled>,
    settings: Settings,
    typing: Typing,
    given: Option<(Frame, Frame, Vec<Given>)>,
}

impl State {
    fn read(input: &mut Input) -> Option<Self> {
        let range = input.range()?;
        let units = input.list(|input| input.take().map(u16::from_le_bytes))?;
        let fonts = input.list(Input::font)?;
        let styles = input.list(|input| input.style(&fonts))?;
        let runs = input.list(|input| Some((input.count()?, styles.get(input.count()?)?.clone())))?;
        let settings = Settings {
            width: input.number()?,
            padding: input.number()?,
            one_line: input.flag()?,
            plain: fonts.get(input.count()?)?.clone(),
            rules: input.some(Input::rules)?,
        };
        let style = styles.get(input.count()?)?.clone();
        let plain = fonts.get(input.count()?)?;
        let caret_width = input.number()?;
        let heights = input.some(Input::point)?;
        let given = input.some(|input| Some((input.frame()?, input.frame()?, input.list(Input::line)?)))?;
        let typing = Typing {
            height: heights.map_or_else(|| Layout::typed_height(&style.font), |heights| heights.x),
            line_height: heights.map_or_else(|| Layout::typed_height(plain), |heights| heights.y),
            style,
            caret_width,
        };
        input.end(Self { range, units, runs, settings, typing, given })
    }

    fn apply(self, layout: &mut Layout) -> Option<()> {
        let length = self.runs.iter().try_fold(0, |all: usize, run| all.checked_add(run.0))?;
        if self.range.end > layout.text().len() || length != self.units.len() {
            return None;
        }
        if !self.range.is_empty() || !self.units.is_empty() {
            layout.replace(self.range, &self.units, self.runs);
        }
        layout.set(self.settings);
        layout.typing = self.typing;
        if let Some((used, extra, lines)) = self.given {
            layout.give(used, extra, &lines);
        }
        Some(())
    }
}

type Kept = Mutex<Editor>;

fn answer(id: u64, work: impl FnOnce(&mut Editor, &mut Output) -> Option<()>) -> LoomBridgeAnswer {
    bytes(|| {
        with::<Kept, _>(id, |editor| {
            let mut output = Output::default();
            work(&mut editor.lock().unwrap_or_else(PoisonError::into_inner), &mut output)?;
            Some(output.0)
        })?
    })
}

pub fn open(_: u64, _: &[u8]) -> LoomBridgeAnswer {
    keep(|_: &Kept| 0, || Some(Mutex::new(Editor::new(Layout::new(Settings::default())))))
}

pub fn lay(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let layout = &mut editor.layout;
        State::read(&mut Input(input))?.apply(layout)?;
        output.some(layout.used(), Output::frame);
        output.frame(layout.last_empty_line());
        output.number(layout.typing.height);
        output.list(layout.attachments().into_iter(), |output, (at, line, glyph)| {
            output.count(at);
            output.frame(line);
            output.point(glyph);
        });
        output.list(layout.ruled().into_iter(), |output, (at, low, tall)| {
            output.count(at);
            for number in [low.x, low.width, tall.height, tall.x, tall.width] {
                output.number(number);
            }
        });
        Some(())
    })
}

pub fn draw(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let mut input = Input(input);
        let (area, scale) = (input.frame()?, input.number()?);
        let underlines = input.list(|input| {
            let range = input.range()?;
            let line = if input.flag()? { Underline::Clause } else { Underline::Marked };
            Some((range, line))
        })?;
        let drawing = input.end(editor.layout.drawing(area, scale, &underlines))?.unwrap_or_default();
        output.number(drawing.line_height);
        output.list(drawing.pieces.iter(), |output, piece| {
            output.range(&piece.range);
            output.point(piece.origin);
            output.list(piece.glyphs.iter(), |output, glyph| {
                output.count(glyph.location as usize);
                output.count(glyph.length as usize);
                output.number(glyph.x);
                output.number(glyph.advance);
                output.flag(glyph.rtl);
                output.flag(glyph.token);
                output.flag(glyph.color);
            });
        });
        output.list(drawing.fills.iter(), |output, fill| {
            output.count(fill.character);
            output.frame(fill.frame);
        });
        Some(())
    })
}

pub fn moved(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let mut input = Input(input);
        let name = input.text()?;
        let mut selection = input.selection(editor)?;
        selection.goal = input.some(Input::point)?;
        let height = input.number()?;
        let words = input.words()?;
        input.end(())?;
        output.some(editor.moved(&selection, &name, height, &words), |output, selection| {
            output.count(selection.anchor);
            output.count(selection.head);
            output.flag(selection.upstream);
            output.some(selection.goal, Output::point);
        });
        Some(())
    })
}

pub fn erased(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let mut input = Input(input);
        let name = input.text()?;
        let selection = input.selection(editor)?;
        let words = input.words()?;
        input.end(())?;
        output.some(editor.erased(&selection, &name, &words), |output, range| output.range(&range));
        Some(())
    })
}

pub fn hit(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let mut input = Input(input);
        let point = input.point()?;
        input.end(())?;
        let layout = &mut editor.layout;
        let index = layout.index_at(point);
        output.count(index);
        output.count(layout.character_at(point));
        output.count(layout.hit(point).0);
        output.count(layout.nearest(point));
        output.flag(layout.is_upstream(point, index));
        Some(())
    })
}

pub fn frames(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let mut input = Input(input);
        let (range, upstream) = (input.range()?, input.flag()?);
        input.end(())?;
        let layout = &mut editor.layout;
        if range.end > layout.text().len() {
            return None;
        }
        output.frame(layout.caret_frame(range.start, upstream));
        output.flag(layout.is_soft_start(range.start));
        output.frame(layout.stem(range.start));
        output.list(layout.segments(&range).into_iter(), |output, part| {
            output.range(&part.row.range);
            output.frame(part.row.rect);
            output.frame(part.row.used);
            output.number(part.baseline);
            output.range(&part.range);
            output.number(part.bounds.x);
            output.number(part.bounds.width);
            output.list(layout.turned(&part.row).iter(), Output::range);
        });
        output.list(layout.bands(&range).into_iter(), Output::frame);
        Some(())
    })
}

#[cfg(test)]
mod tests;
