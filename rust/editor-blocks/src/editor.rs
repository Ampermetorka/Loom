//! The editor: one document, one selection and the steps that undo takes back. Undo keeps the blocks a step
//! replaced, in a `History` of the runtime.

use loom_runtime::controls::history::{History, Phase};

use crate::{Block, BlockId, Document, Marker, Numbers, Style, Target};

const STEPS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Select { anchor: usize, head: usize },
    InsertText(String),
    InsertNewline,
    Return { leaving_block: bool },
    DeleteBackward,
    DeleteForward,
    Restyle(Vec<Target>),
    TypeAs(u32),
    SetParagraphStyle(Style),
    SetList(Option<Marker>),
    ToggleChecklist(BlockId),
    Indent,
    Outdent,
    ToggleCollapsed(BlockId),
    Quote,
    PullQuote,
    CodeBlock,
    SetCodeLanguage(String),
    Undo,
    Redo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Joins {
    Nothing,
    Typing,
    Deleting,
}

struct Before {
    blocks: Vec<Block>,
    anchor: usize,
    head: usize,
}

struct Change {
    kept_before: usize,
    kept_after: usize,
    blocks: Vec<Block>,
    anchor: usize,
    head: usize,
}

pub struct Editor {
    pub(crate) numbers: Numbers,
    pub(crate) document: Document,
    pub(crate) anchor: usize,
    pub(crate) head: usize,
    history: History<Change>,
    pending: Option<Before>,
    run: Option<(Joins, usize)>,
    made: u64,
    pub(crate) typed_as: Option<u32>,
}

fn change(before: Before, after: &[Block]) -> Change {
    let old = before.blocks;
    let kept_before = old.iter().zip(after).take_while(|(a, b)| a == b).count();
    let rest = old.len().min(after.len()) - kept_before;
    let kept_after = old.iter().rev().zip(after.iter().rev()).take(rest).take_while(|(a, b)| a == b).count();
    let mut blocks = old;
    blocks.truncate(blocks.len() - kept_after);
    blocks.drain(..kept_before);
    Change { kept_before, kept_after, blocks, anchor: before.anchor, head: before.head }
}

impl Editor {
    pub fn new(numbers: Numbers, document: Document) -> Self {
        let made = document.highest_made_id();
        Self {
            numbers,
            document,
            anchor: 0,
            head: 0,
            history: History::new(STEPS),
            pending: None,
            run: None,
            made,
            typed_as: None,
        }
    }

    pub fn numbers_mut(&mut self) -> &mut Numbers {
        &mut self.numbers
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.anchor, self.head)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo(true, self.pending.is_some())
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo(self.pending.is_none())
    }

    pub fn execute(&mut self, command: Command) {
        match command {
            Command::Select { anchor, head } => {
                let end = self.document.size();
                (self.anchor, self.head) = (anchor.min(end), head.min(end));
                self.typed_as = None;
            }
            Command::InsertText(text) => self.insert_text(&text),
            Command::InsertNewline => self.insert_newline(),
            Command::Return { leaving_block } => self.insert_return(leaving_block),
            Command::DeleteBackward => self.delete_backward(),
            Command::DeleteForward => self.delete_forward(),
            Command::Restyle(targets) => self.restyle(targets),
            Command::TypeAs(number) => self.type_as(number),
            Command::SetParagraphStyle(style) => self.set_style(style),
            Command::SetList(marker) => self.set_list(marker),
            Command::ToggleChecklist(id) => self.toggle_checklist(id),
            Command::Indent => self.change_indent(true),
            Command::Outdent => self.change_indent(false),
            Command::ToggleCollapsed(id) => self.toggle_collapsed(id),
            Command::Quote => self.wrap_in_quote(),
            Command::PullQuote => self.make_pull_quote(),
            Command::CodeBlock => self.make_code_block(),
            Command::SetCodeLanguage(language) => self.set_code_language(&language),
            Command::Undo => self.step(Phase::Undoing),
            Command::Redo => self.step(Phase::Redoing),
        }
    }

    pub(crate) fn new_id(&mut self) -> BlockId {
        self.made += 1;
        BlockId(format!("new{}", self.made))
    }

    pub(crate) fn has_selection(&self) -> bool {
        self.anchor != self.head
    }

    pub(crate) fn from(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub(crate) fn to(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub(crate) fn place(&mut self, position: usize) {
        (self.anchor, self.head) = (position, position);
    }

    pub(crate) fn set_caret(&mut self, position: usize) {
        self.place(position);
        self.typed_as = None;
    }

    pub(crate) fn editing(&mut self, joins: Joins, replacing_selection: bool, body: impl FnOnce(&mut Self)) {
        let caret = self.head;
        let continues = joins != Joins::Nothing && self.anchor == caret && self.run == Some((joins, caret));
        if !continues {
            self.close();
            let blocks = self.document.blocks.clone();
            self.pending = Some(Before { blocks, anchor: self.anchor, head: self.head });
        }
        if replacing_selection && self.has_selection() {
            self.replace_selection("");
        }
        body(self);
        self.run = (joins != Joins::Nothing && self.anchor == self.head).then_some((joins, self.head));
    }

    fn close(&mut self) {
        if let Some(before) = self.pending.take() {
            self.history.add(None, change(before, &self.document.blocks));
        }
    }

    fn step(&mut self, phase: Phase) {
        let possible = match phase {
            Phase::Redoing => self.can_redo(),
            _ => self.can_undo(),
        };
        if !possible {
            return;
        }
        self.close();
        self.run = None;
        let Self { history, document, anchor, head, .. } = self;
        history.apply(
            phase,
            true,
            |_| {},
            |history, step| {
                let mut change = step.value;
                let end = document.blocks.len() - change.kept_after;
                let blocks = std::mem::take(&mut change.blocks);
                let replaced = document.blocks.splice(change.kept_before..end, blocks).collect();
                let back = Change { blocks: replaced, anchor: *anchor, head: *head, ..change };
                let size = document.size();
                (*anchor, *head) = (change.anchor.min(size), change.head.min(size));
                history.add(None, back);
            },
        );
    }
}
