//! Formats, paragraph styles, lists, indents, quotes and code. A format of letters takes two steps: the
//! editor names the runs of the selection, the app answers with their new numbers.

use loom_text_tools::composed_sequence;

use crate::editor::Joins;
use crate::positions::length;
use crate::runs::{join, replace, slice};
use crate::tree::{Stack, Step, Text};
use crate::{Block, BlockId, Editor, Field, Kind, List, Marker, Paragraph, Run, Style};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub id: BlockId,
    pub field: Field,
    pub from: usize,
    pub to: usize,
    pub number: u32,
    /// The place shows these whatever the number says: bold in a table's first row, italic in a pull quote.
    pub shown_bold: bool,
    pub shown_italic: bool,
}

impl Editor {
    /// The runs a format of the selection changes; code has none.
    pub fn selection_targets(&self) -> Vec<Target> {
        let mut targets = Vec::new();
        for (region, low, high) in self.selected_texts() {
            let mut at = 0;
            let block = self.document.block(&region.id);
            let runs = block.and_then(|block| block.runs(region.field));
            let shown_italic =
                region.field == Field::Text && block.is_some_and(|block| matches!(block.kind, Kind::PullQuote { .. }));
            let shown_bold = self
                .document
                .place_of(&region.id)
                .is_some_and(|(stack, _)| matches!(stack.last(), Some(Step::Cell(_, 0, _))));
            for run in runs.into_iter().flatten() {
                let end = at + loom_strings::utf16_count(&run.text);
                let (from, to) = (at.max(low), end.min(high));
                if from < to {
                    let (id, field) = (region.id.clone(), region.field);
                    targets.push(Target { id, field, from, to, number: run.number, shown_bold, shown_italic });
                }
                at = end;
            }
        }
        targets
    }

    /// The number the next typed letter takes, for a format switched on at a bare caret. `None` in code.
    pub fn typing_number(&self) -> Option<u32> {
        let found = self.document.text(self.head).or_else(|| self.document.text(self.snap(self.head, true)));
        let (region, local) = found?;
        (!self.is_code(&region)).then(|| self.typing(&region, local))
    }

    fn selected_texts(&self) -> Vec<(Text, usize, usize)> {
        let (low, high) = (self.from(), self.to());
        let texts = self.document.all_texts().into_iter();
        texts
            .filter(|region| !self.is_code(region))
            .filter_map(|region| {
                let (from, to) = (region.start.max(low), (region.start + region.length).min(high));
                let (start, to) = (region.start, to);
                (from < to).then(|| (region, from - start, to - start))
            })
            .collect()
    }

    pub(crate) fn is_code(&self, region: &Text) -> bool {
        region.field == Field::Language
            || self.document.block(&region.id).is_some_and(|block| matches!(block.kind, Kind::Code { .. }))
    }

    pub(crate) fn type_as(&mut self, number: u32) {
        if !self.has_selection() && self.typing_number().is_some() {
            self.typed_as = Some(number);
        }
    }

    pub(crate) fn restyle(&mut self, targets: Vec<Target>) {
        if targets.is_empty() {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| {
            for target in targets {
                let Some((stack, index)) = editor.document.place_of(&target.id) else { continue };
                let block = &mut editor.document.stack_mut(&stack)[index];
                let Some(runs) = block.runs_mut(target.field) else { continue };
                let text: String = slice(runs, target.from, target.to).iter().map(|run| run.text.as_str()).collect();
                replace(runs, target.from, target.to, &text, target.number);
            }
        });
    }

    fn touches(&self, low: usize, high: usize) -> bool {
        self.from() <= high && if self.has_selection() { self.to() > low } else { self.from() >= low }
    }

    /// The paragraphs the selection touches: at the top level, or also in quotes and tables.
    pub(crate) fn selected_paragraphs(&self, everywhere: bool) -> Vec<BlockId> {
        let mut found = Vec::new();
        for text in self.document.all_texts() {
            let Some(block) = self.document.block(&text.id) else { continue };
            let top = || self.document.blocks.iter().any(|one| one.id == text.id);
            if matches!(block.kind, Kind::Paragraph(_))
                && (everywhere || top())
                && self.touches(text.start, text.start + text.length)
            {
                found.push(text.id);
            }
        }
        found
    }

    fn change_paragraphs(&mut self, ids: Vec<BlockId>, change: impl Fn(&mut Paragraph)) {
        for id in ids {
            let Some((stack, index)) = self.document.place_of(&id) else { continue };
            if let Kind::Paragraph(paragraph) = &mut self.document.stack_mut(&stack)[index].kind {
                change(paragraph);
            }
        }
    }

    pub(crate) fn set_style(&mut self, style: Style) {
        if self.document.blocks.is_empty() {
            return;
        }
        let targets = self.selected_paragraphs(false);
        self.editing(Joins::Nothing, false, |editor| {
            editor.change_paragraphs(targets, |paragraph| paragraph.style = style);
        });
    }

    pub(crate) fn set_list(&mut self, marker: Option<Marker>) {
        if self.document.blocks.is_empty() {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| {
            let mut blocks = Vec::new();
            let mut last_listed = None;
            let starts: Vec<usize> = editor.document.node_starts().map(|(start, _)| start).collect();
            for (block, start) in std::mem::take(&mut editor.document.blocks).into_iter().zip(starts) {
                let Kind::Paragraph(paragraph) = &block.kind else {
                    blocks.push(block);
                    continue;
                };
                if !editor.touches(start, start + length(&paragraph.runs)) {
                    blocks.push(block);
                    continue;
                }
                let mut paragraph = paragraph.clone();
                let Some(marker) = marker else {
                    paragraph.list = None;
                    blocks.push(Block { id: block.id, kind: Kind::Paragraph(paragraph) });
                    continue;
                };
                let old = paragraph.list;
                let checked = (marker == Marker::Checklist).then(|| old.and_then(|list| list.checked) == Some(true));
                let list = List { marker, level: old.map_or(0, |list| list.level), checked };
                let mut at = start;
                let mut lines = Vec::new();
                for line in split_lines(&paragraph.runs) {
                    let size = length(&line);
                    if size > 0 {
                        let listed = editor.touches(at, at + size);
                        lines.push((line, listed));
                    }
                    at += size + 1;
                }
                if lines.len() <= 1 {
                    paragraph.list = Some(list);
                    blocks.push(Block { id: block.id, kind: Kind::Paragraph(paragraph) });
                    continue;
                }
                let all = !lines.iter().any(|(_, listed)| *listed);
                for (runs, listed) in lines {
                    let list = if listed || all { Some(list) } else { old };
                    let id = editor.new_id();
                    if listed || all {
                        last_listed = Some(id.clone());
                    }
                    let item = Paragraph { list, runs, ..paragraph.clone() };
                    blocks.push(Block { id, kind: Kind::Paragraph(item) });
                }
            }
            editor.document.blocks = blocks;
            let last = last_listed.and_then(|id| editor.document.all_texts().into_iter().find(|text| text.id == id));
            if let Some(last) = last {
                editor.place(last.start + last.length);
            }
        });
    }

    pub(crate) fn toggle_checklist(&mut self, id: BlockId) {
        let Some(Kind::Paragraph(paragraph)) = self.document.block(&id).map(|block| &block.kind) else { return };
        if paragraph.list.is_none_or(|list| list.marker != Marker::Checklist) {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| {
            editor.change_paragraphs(vec![id], |paragraph| {
                if let Some(list) = &mut paragraph.list {
                    list.checked = Some(list.checked != Some(true));
                }
            });
        });
    }

    pub(crate) fn change_indent(&mut self, deeper: bool) {
        let targets = self.selected_paragraphs(true);
        if targets.is_empty() {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| {
            editor.change_paragraphs(targets, |paragraph| match &mut paragraph.list {
                Some(list) => {
                    let level = if deeper { list.level + 1 } else { list.level.saturating_sub(1) };
                    list.level = level.min(DEEPEST_LIST);
                }
                None => {
                    let step = if deeper { INDENT } else { -INDENT };
                    let indent = (paragraph.format.head_indent + step).max(0.);
                    (paragraph.format.head_indent, paragraph.format.first_line_indent) = (indent, indent);
                }
            });
        });
    }

    pub(crate) fn toggle_collapsed(&mut self, id: BlockId) {
        let Some((stack, index)) = self.document.place_of(&id) else { return };
        let block = &self.document.stack(&stack).0[index];
        let Kind::Quote { collapsed: was_collapsed, .. } = block.kind else { return };
        let old_size = block.node_size();
        let Some((start, _)) = self.document.starts_of(&stack, index) else { return };
        let (anchor, head) = (self.anchor, self.head);
        let inside = |position: usize| position >= start && position < start + old_size;
        let touched = inside(anchor) || inside(head);
        self.editing(Joins::Nothing, false, |editor| {
            let block = &mut editor.document.stack_mut(&stack)[index];
            if let Kind::Quote { collapsed, .. } = &mut block.kind {
                *collapsed = !was_collapsed;
            }
            let size = block.node_size();
            if !touched {
                let moved = |position: usize| {
                    if position < start { position } else { (position + size).saturating_sub(old_size) }
                };
                (editor.anchor, editor.head) = (moved(anchor), moved(head));
            } else if was_collapsed {
                let mut texts = Vec::new();
                editor.document.stack(&stack).0[index].texts(start, &mut texts);
                editor.place(texts.first().map_or(start + 1, |text| text.start));
            } else if editor
                .document
                .stack(&stack)
                .0
                .get(index + 1)
                .is_some_and(|next| matches!(next.kind, Kind::Paragraph(_)))
            {
                editor.place_in(&stack, index + 1, 0);
            } else {
                editor.insert_body(&stack, index + 1, "");
            }
        });
    }

    /// The first and the last block of a stack that the selection touches.
    fn selected_blocks(&self, stack: &Stack) -> Option<(usize, usize)> {
        let (blocks, base) = self.document.stack(stack);
        let touched: Vec<usize> = crate::tree::starts(blocks, base)
            .enumerate()
            .filter(|(_, (node, block))| {
                let start = block.text_start(*node);
                self.touches(start, start + block.text_length())
            })
            .map(|(index, _)| index)
            .collect();
        Some((*touched.first()?, *touched.last()?))
    }

    /// A selection with media stays as it is: Swift would turn the media block into an empty paragraph.
    pub(crate) fn wrap_in_quote(&mut self) {
        let (low, high) = (self.from(), self.to());
        if self.document.inside_table(low) || self.document.inside_table(high) {
            return;
        }
        let together = matches!(
            (self.document.owning_stack(low), self.document.owning_stack(high)),
            (Some(one), Some(two)) if one == two
        );
        let stack = together.then(|| self.document.active(low)).flatten().map_or_else(Stack::new, |spot| spot.stack);
        let Some((first, last)) = self.selected_blocks(&stack) else { return };
        let children = self.document.stack(&stack).0[first..=last].to_vec();
        if children.iter().any(|block| matches!(block.kind, Kind::Media(_) | Kind::Group(_))) {
            return;
        }
        let quote = Block { id: self.new_id(), kind: Kind::Quote { children, collapsed: false } };
        self.editing(Joins::Nothing, false, |editor| {
            editor.replace_keeping_places(&stack, first..last + 1, vec![quote]);
        });
    }

    pub(crate) fn make_code_block(&mut self) {
        let root = Stack::new();
        let Some((first, last)) = self.selected_blocks(&root) else { return };
        let mut lines = Vec::new();
        for block in &self.document.blocks[first..=last] {
            match &block.kind {
                Kind::Paragraph(Paragraph { runs, .. }) | Kind::Code { runs, .. } => {
                    lines.push(runs.iter().map(|run| run.text.as_str()).collect::<String>());
                }
                _ => return,
            }
        }
        if first == last && matches!(self.document.blocks[first].kind, Kind::Code { .. }) {
            return self.code_to_paragraphs(first);
        }
        let run = Run { text: lines.join("\n"), number: self.numbers.empty.code };
        let code = Block { id: self.new_id(), kind: Kind::Code { language: None, runs: vec![run] } };
        self.editing(Joins::Nothing, false, |editor| {
            editor.replace_keeping_places(&Stack::new(), first..last + 1, vec![code]);
        });
    }

    pub(crate) fn make_pull_quote(&mut self) {
        let root = Stack::new();
        let Some((first, last)) = self.selected_blocks(&root) else { return };
        let selected = &self.document.blocks[first..=last];
        if !selected.iter().all(|block| matches!(block.kind, Kind::Paragraph(_) | Kind::PullQuote { .. })) {
            return;
        }
        if first == last && matches!(selected[0].kind, Kind::PullQuote { .. }) {
            return self.pull_quote_to_paragraphs(first);
        }
        let newline = Run { text: "\n".into(), number: self.numbers.empty.paragraph };
        let mut runs = Vec::new();
        for (at, block) in selected.iter().enumerate() {
            if at > 0 {
                runs.push(newline.clone());
            }
            match &block.kind {
                Kind::Paragraph(paragraph) => runs.extend(paragraph.runs.iter().cloned()),
                Kind::PullQuote { runs: quoted, author } => {
                    runs.extend(with_author(quoted, author, &newline));
                }
                _ => {}
            }
        }
        let kind = Kind::PullQuote { runs: join(runs), author: Vec::new() };
        let quote = Block { id: self.new_id(), kind };
        self.editing(Joins::Nothing, false, |editor| {
            editor.replace_keeping_places(&Stack::new(), first..last + 1, vec![quote]);
        });
    }

    pub(crate) fn set_code_language(&mut self, language: &str) {
        let Some(id) = self.code_at_caret() else { return };
        let Some((stack, index)) = self.document.place_of(&id) else { return };
        let Some((node, _)) = self.document.starts_of(&stack, index) else { return };
        let typed = language.trim().to_string();
        self.editing(Joins::Nothing, false, |editor| {
            let Kind::Code { language, .. } = &mut editor.document.stack_mut(&stack)[index].kind else { return };
            let start = node + 1;
            let old_end = start + language.as_deref().map_or(0, loom_strings::utf16_count);
            let new_end = start + loom_strings::utf16_count(&typed);
            let letters: Vec<u16> = typed.encode_utf16().collect();
            *language = (!typed.is_empty()).then_some(typed);
            let size = editor.document.size();
            let moved = |position: usize| {
                if position > old_end {
                    (position + new_end - old_end).min(size)
                } else if position <= start {
                    position
                } else if position >= new_end {
                    new_end
                } else {
                    start + composed_sequence(&letters, position - start).start
                }
            };
            (editor.anchor, editor.head) = (moved(editor.anchor), moved(editor.head));
        });
    }

    fn code_at_caret(&self) -> Option<BlockId> {
        let position = self.from();
        let active = self.document.active(position).map(|spot| self.document.at(&spot));
        if let Some(block) = active.filter(|block| matches!(block.kind, Kind::Code { .. })) {
            return Some(block.id.clone());
        }
        let (region, _) = self.document.text(position)?;
        (region.field == Field::Language).then_some(region.id)
    }

    pub(crate) fn code_to_paragraphs(&mut self, index: usize) {
        let Some(Kind::Code { runs, .. }) = self.document.blocks.get(index).map(|block| &block.kind) else { return };
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        self.editing(Joins::Nothing, false, |editor| {
            let paragraphs = text.split('\n').map(|line| editor.body_paragraph(line)).collect();
            editor.replace_keeping_places(&Stack::new(), index..index + 1, paragraphs);
        });
    }

    pub(crate) fn pull_quote_to_paragraphs(&mut self, index: usize) {
        let Some(Kind::PullQuote { runs, author }) = self.document.blocks.get(index).map(|block| &block.kind) else {
            return;
        };
        let newline = Run { text: "\n".into(), number: self.numbers.empty.paragraph };
        let lines = split_lines(&with_author(runs, author, &newline));
        self.editing(Joins::Nothing, false, |editor| {
            let mut paragraphs: Vec<Block> = lines
                .into_iter()
                .map(|line| Block {
                    id: editor.new_id(),
                    kind: Kind::Paragraph(Paragraph { runs: join(line), ..Paragraph::default() }),
                })
                .collect();
            if paragraphs.is_empty() {
                paragraphs.push(editor.body_paragraph(""));
            }
            editor.replace_keeping_places(&Stack::new(), index..index + 1, paragraphs);
        });
    }

    pub(crate) fn unwrap_quote(&mut self) {
        let Some((stack, index)) = self.document.enclosing_quote(self.from()) else { return };
        let Kind::Quote { children, .. } = &self.document.stack(&stack).0[index].kind else { return };
        let children = children.clone();
        self.editing(Joins::Nothing, false, |editor| {
            editor.replace_keeping_places(&stack, index..index + 1, children);
        });
    }

    pub(crate) fn replace_keeping_places(
        &mut self,
        stack: &Stack,
        replaced: std::ops::Range<usize>,
        replacement: Vec<Block>,
    ) {
        let places = |editor: &Self| {
            let (blocks, base) = editor.document.stack(stack);
            let mut texts = Vec::new();
            for (start, block) in crate::tree::starts(blocks, base).skip(replaced.start) {
                block.texts(start, &mut texts);
            }
            let mut places = Vec::new();
            for text in texts.iter().filter(|text| text.field != Field::Language) {
                places.extend(text.start..=text.start + text.length);
            }
            places
        };
        let old = places(self);
        let offsets =
            [self.anchor, self.head].map(|position| old.iter().position(|place| *place >= position).unwrap_or(0));
        self.document.stack_mut(stack).splice(replaced.clone(), replacement);
        let new = places(self);
        match new.len().checked_sub(1) {
            Some(last) => {
                (self.anchor, self.head) = (new[offsets[0].min(last)], new[offsets[1].min(last)]);
            }
            None => {
                let caret = self.snap(self.head, false);
                self.set_caret(caret);
            }
        }
    }
}

const DEEPEST_LIST: u32 = 8;
const INDENT: f64 = 24.;

fn with_author(runs: &[Run], author: &[Run], newline: &Run) -> Vec<Run> {
    let mut all = runs.to_vec();
    if !author.is_empty() {
        all.push(newline.clone());
        all.extend(author.iter().cloned());
    }
    all
}

/// The runs of each line. A single empty line is no line.
fn split_lines(runs: &[Run]) -> Vec<Vec<Run>> {
    let mut lines: Vec<Vec<Run>> = vec![Vec::new()];
    for run in runs {
        for (at, part) in run.text.split('\n').enumerate() {
            if at > 0 {
                lines.push(Vec::new());
            }
            if let (Some(line), false) = (lines.last_mut(), part.is_empty()) {
                line.push(Run { text: part.into(), number: run.number });
            }
        }
    }
    if lines.len() == 1 && lines[0].is_empty() {
        lines.clear();
    }
    lines
}
