use super::editor::{Layout, Settings, Style};
use loom_editor_blocks::{
    Answer, Block, BlockId, BlockPlacement, Command, Document, Editor, Kind, Paragraph,
};
pub use loom_editor_blocks::{ButtonAlignment, button_row};
use loom_runtime::{
    controls::{Point, pointer::PressTravel},
    model::Frame,
};
use loom_text_tools::composed_sequence;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub struct FittedLabel {
    pub width: f64,
    pub padding: f64,
    pub truncated: bool,
    pub visible: usize,
}

impl FittedLabel {
    pub fn frame(&self, button: Frame, height: f64) -> Frame {
        Frame {
            x: button.x + self.padding.max((button.width - self.width) / 2.),
            y: button.y + ((button.height - height) / 2.).max(0.),
            width: self.width,
            height,
        }
    }
}

pub fn fit_buttons(
    row: &button_row::ButtonRow,
    labels: &mut [Layout],
    alignment: ButtonAlignment,
    width: f64,
    is_rtl: bool,
    style: impl FnMut(usize) -> button_row::Style,
) -> button_row::Packed<FittedLabel> {
    row.pack(
        labels.len(),
        alignment,
        width,
        is_rtl,
        style,
        |index, available, padding| {
            let label = &mut labels[index];
            let room = (available - padding * 2.).max(0.);
            let (width, visible) = label.fit_label(room);
            let truncated =
                visible < label.text().len() || (room == 0. && !label.text().is_empty());
            button_row::Fit {
                attachment: FittedLabel {
                    width,
                    padding,
                    truncated,
                    visible,
                },
                width: width + padding * 2.,
                truncated,
            }
        },
    )
}

#[derive(Default)]
pub struct Paragraphs {
    texts: HashMap<BlockId, Layout>,
    placed: Vec<BlockPlacement>,
}

impl Paragraphs {
    pub fn layout(
        &mut self,
        editor: &mut Editor,
        settings: &Settings,
        origin: Point,
        spacing: &[[f64; 7]; 7],
        mut style: impl FnMut(&Paragraph, u32) -> Arc<Style>,
        mut other_height: impl FnMut(&Block) -> f64,
    ) -> Answer {
        let answer = editor.answer();
        let empty = editor.numbers_mut().empty.paragraph;
        let blocks = &editor.document().blocks;
        let mut changes = answer.changed.iter().peekable();
        let mut count = 0;
        let mut units = Vec::new();
        let mut styles = Vec::new();
        let heights = blocks.iter().map(|block| {
            let changed = changes.next_if(|next| next.id == block.id).is_some();
            let Kind::Paragraph(paragraph) = &block.kind else {
                return other_height(block);
            };
            count += 1;
            let previous = self.texts.get_mut(&block.id);
            let refresh = changed
                || previous
                    .as_ref()
                    .is_none_or(|layout| layout.settings().plain != settings.plain);
            let layout = match previous {
                Some(layout) => layout,
                None => self
                    .texts
                    .entry(block.id.clone())
                    .or_insert_with(|| Layout::new(settings.clone())),
            };
            if layout.settings() != settings {
                layout.set(settings.clone());
            }
            if refresh {
                units.clear();
                for run in paragraph.runs.iter().filter(|run| !run.text.is_empty()) {
                    let start = units.len();
                    units.extend(run.text.encode_utf16());
                    styles.push((units.len() - start, style(paragraph, run.number)));
                }
                if units.is_empty() {
                    layout.clear_paragraph(style(paragraph, empty));
                } else {
                    layout.replace(0..layout.text().len(), &units, styles.drain(..));
                }
            }
            layout.used().map_or(0., |frame| frame.y + frame.height)
        });
        self.placed.clear();
        self.placed.extend(
            BlockPlacement::stack(blocks, 0, origin, settings.width, spacing, heights)
                .expect("one height per block"),
        );
        if count < self.texts.len() {
            let present: HashSet<_> = blocks
                .iter()
                .filter(|block| matches!(block.kind, Kind::Paragraph(_)))
                .map(|block| &block.id)
                .collect();
            self.texts.retain(|id, _| present.contains(id));
        }
        answer
    }

    pub fn placements(&self) -> &[BlockPlacement] {
        &self.placed
    }

    fn at(
        &mut self,
        document: &Document,
        position: usize,
    ) -> Option<(BlockPlacement, &mut Layout, usize)> {
        let index = self
            .placed
            .partition_point(|block| block.start <= position)
            .checked_sub(1)?;
        let place = self.placed[index];
        let layout = self.texts.get_mut(&document.blocks.get(index)?.id)?;
        let local = position - place.start;
        (local <= layout.text().len()).then_some((place, layout, local))
    }

    pub fn caret(&mut self, document: &Document, position: usize) -> Option<Frame> {
        let (place, layout, local) = self.at(document, position)?;
        Some(place.caret(layout.stem(local)))
    }

    pub fn selection_rects(&mut self, editor: &Editor) -> Vec<Frame> {
        let (anchor, head) = editor.selection();
        let (from, to) = (anchor.min(head), anchor.max(head));
        let mut boxes = Vec::new();
        if from == to {
            return boxes;
        }
        let first = self
            .placed
            .partition_point(|place| place.start <= from)
            .saturating_sub(1);
        for (place, block) in self
            .placed
            .iter()
            .zip(&editor.document().blocks)
            .skip(first)
        {
            if place.start >= to {
                break;
            }
            let Some(layout) = self.texts.get_mut(&block.id) else {
                continue;
            };
            let range =
                from.saturating_sub(place.start)..(to - place.start).min(layout.text().len());
            if !range.is_empty() {
                boxes.extend(layout.segments(&range).into_iter().map(|segment| Frame {
                    x: place.frame.x + segment.bounds.x,
                    y: place.content_y + segment.bounds.y,
                    ..segment.bounds
                }));
            }
        }
        boxes
    }

    pub fn select(
        &mut self,
        editor: &mut Editor,
        point: Point,
        extending: bool,
        drag: Option<&mut PressTravel>,
    ) -> bool {
        let extending = extending || drag.is_some();
        let Some((index, local)) = BlockPlacement::hit(&self.placed, point, drag) else {
            return false;
        };
        let Some(layout) = editor
            .document()
            .blocks
            .get(index)
            .and_then(|block| self.texts.get_mut(&block.id))
        else {
            return false;
        };
        let place = self.placed[index];
        let head = place.start + closest(layout, place, local);
        let anchor = if extending {
            editor.selection().0
        } else {
            head
        };
        editor.execute(Command::Select { anchor, head });
        true
    }

    pub fn line_key(&mut self, editor: &mut Editor, forward: bool, extending: bool) -> bool {
        let head = editor.selection().1;
        let Some((_, layout, at)) = self.at(editor.document(), head) else {
            return false;
        };
        let length = layout.text().len();
        let empty_end = layout.last_empty_line().height > 0.;
        let mut starts = Vec::with_capacity(2);
        if at == length && empty_end {
            starts.push(length);
        } else {
            let range = layout.line(at.min(length.saturating_sub(1))).range;
            starts.push(range.start);
            if range.end < length || empty_end {
                starts.push(range.end);
            }
        }
        editor.execute(Command::LineKey {
            forward,
            extending,
            starts,
        });
        true
    }
}

fn closest(layout: &mut Layout, place: BlockPlacement, point: Point) -> usize {
    let length = layout.text().len();
    if length == 0 {
        return 0;
    }
    let x = place.frame.x + point.x;
    let y = place.content_y + point.y;
    let distance = |caret: Frame| (caret.y - y).max(y - caret.y - caret.height).max(0.);
    let (letter, _) = layout.hit(point);
    let mut row = layout.line(letter);
    let mut nearest = distance(place.caret(row.used));
    while row.range.start > 0 {
        let previous = layout.line(row.range.start - 1);
        let dy = distance(place.caret(previous.used));
        if dy > nearest + 1. {
            break;
        }
        nearest = nearest.min(dy);
        row = previous;
    }
    let mut best = 0;
    let mut best_y = f64::INFINITY;
    let mut best_x = f64::INFINITY;
    let mut previous_end = None;
    loop {
        let dy = distance(place.caret(row.used));
        if dy > nearest + 1. || row.range.is_empty() {
            break;
        }
        nearest = nearest.min(dy);
        let (start, end) = (row.range.start, row.range.end);
        let center = layout
            .pick(Point {
                x: point.x,
                y: row.used.y + row.used.height / 2.,
            })
            .nearest
            .clamp(start, end);
        let mut consider = |offset: usize| {
            if offset < length && composed_sequence(layout.text().units(), offset).start != offset {
                return;
            }
            let caret = place.caret(layout.stem(offset));
            let dy = distance(caret);
            let dx = (caret.x + caret.width / 2. - x).abs();
            if dy < best_y - 0.5 || (dy <= best_y + 0.5 && (dx, offset) < (best_x, best)) {
                best = offset;
                best_y = dy;
                best_x = dx;
            }
        };
        if previous_end != Some(start) {
            consider(start);
        }
        if end - 1 > start {
            consider(end - 1);
        }
        consider(end);
        for at in center.saturating_sub(4).max(start + 1)..(center + 5).min(end - 1) {
            consider(at);
        }
        if end >= length {
            break;
        }
        previous_end = Some(end);
        row = layout.line(end);
    }
    best
}
