use super::Rgba;
use crate::{hashing::Map, layout::page::PageLayout, model::Frame};

#[derive(Clone, Debug, PartialEq)]
pub struct FoundMark {
    pub instance: u32,
    pub frames: Vec<Frame>,
    pub color: Rgba,
}

struct Marked {
    content: u64,
    marks: Vec<(Frame, Rgba)>,
}

#[derive(Default)]
pub(crate) struct FoundMarks(Map<u32, Marked>);

impl FoundMarks {
    pub(crate) fn forget(&mut self, element: u32) {
        if !self.0.is_empty() {
            self.0.remove(&element);
        }
    }
}

impl PageLayout {
    pub(crate) fn mark_found(&mut self, marks: &[FoundMark]) -> bool {
        if marks.is_empty() && self.found_marks.0.is_empty() {
            return false;
        }
        for element in std::mem::take(&mut self.found_marks.0).into_keys() {
            self.repaint(element);
        }
        for mark in marks {
            let Some(element) = self.element(mark.instance as usize) else { continue };
            let content = self.content_print(element);
            let marked = self.found_marks.0.entry(element).or_insert_with(|| Marked { content, marks: Vec::new() });
            marked.marks.extend(mark.frames.iter().map(|&frame| (frame, mark.color)));
            self.repaint(element);
        }
        self.redraw();
        true
    }

    pub fn found_marks(&self, element: u32) -> &[(Frame, Rgba)] {
        match self.found_marks.0.get(&element) {
            Some(marked) if marked.content == self.content_print(element) => &marked.marks,
            _ => &[],
        }
    }
}
