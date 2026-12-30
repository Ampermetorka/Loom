use super::{layout::Layout, selection::Shown};
use loom_runtime::controls::{
    Point,
    characters::Characters,
    editing::{Caret, Editing, Motion, MotionKind, TextGeometry, direction},
    field::{Grapheme, TextEdit},
    typing::Segmented,
};
use std::{borrow::Cow, cell::RefCell, ops::Range};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
    pub upstream: bool,
    pub goal: Option<Point>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Words {
    Cuts(Vec<usize>),
    Edges(Range<usize>),
}

impl Words {
    fn edges(&self) -> Option<&Range<usize>> {
        match self {
            Self::Edges(edges) => Some(edges),
            Self::Cuts(_) => None,
        }
    }

    fn letters(&self) -> Letters<'_> {
        match self {
            Self::Cuts(cuts) => Letters(cuts),
            Self::Edges(_) => Letters(&[]),
        }
    }
}

struct Letters<'a>(&'a [usize]);

impl Characters for Letters<'_> {
    fn breaks_at(&self, start: usize, run: &str) -> Cow<'_, [usize]> {
        let end = start + run.encode_utf16().count();
        let first = self.0.partition_point(|&cut| cut <= start);
        let inside = self.0[first..].iter().take_while(|&&cut| cut < end);
        Cow::Owned(inside.map(|cut| cut - start).collect())
    }

    fn non_ascii(&self, text: &str) -> Option<Cow<'_, [Grapheme]>> {
        let rules = Segmented {
            clusters: letters,
            words: |_| Vec::new(),
        };
        let found = rules.non_ascii(text)?.into_owned();
        Some(Cow::Owned(found))
    }
}

pub struct Editor {
    pub layout: Layout,
    pub editing: Editing,
}

fn letters(text: &str) -> Vec<usize> {
    let mut end = 0;
    loom_strings::characters(text)
        .map(|letter| {
            end += letter.len();
            end
        })
        .collect()
}

impl Editor {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            editing: Editing::default(),
        }
    }

    fn begin(&mut self, selection: &Selection, height: f64) -> (TextEdit, Shown<'_>, &mut Editing) {
        let text = self.layout.text();
        let mut edit = TextEdit::new(&text.string(0..text.len()), 0, true);
        edit.select(selection.anchor, selection.head);
        self.editing.upstream = selection.upstream.then_some(edit.caret());
        self.editing.goal = selection.goal;
        (
            edit,
            Shown {
                layout: RefCell::new(&mut self.layout),
                height,
            },
            &mut self.editing,
        )
    }

    pub fn moved(
        &mut self,
        selection: &Selection,
        name: &str,
        height: f64,
        words: &Words,
    ) -> Option<Selection> {
        let motion = Motion::selector(name)?;
        let (mut edit, shown, editing) = self.begin(selection, height);
        let edges = words.edges().filter(|_| motion.kind == MotionKind::Word);
        if let Some(words) = edges {
            let rtl = motion.visual && shown.right_to_left(selection.head);
            let forward = direction(
                selection.anchor,
                selection.head,
                motion.forward,
                rtl,
                motion.extending,
            )
            .forward;
            let head = if forward { words.end } else { words.start };
            return Some(Selection {
                anchor: if motion.extending {
                    selection.anchor
                } else {
                    head
                },
                head,
                ..Selection::default()
            });
        }
        editing
            .moved(&mut edit, &words.letters(), &shown, motion)
            .ok()?;
        let Caret { index, upstream } = editing.caret(&edit);
        Some(Selection {
            anchor: edit.anchor(),
            head: index,
            upstream,
            goal: editing.goal,
        })
    }

    pub fn erased(
        &mut self,
        selection: &Selection,
        name: &str,
        words: &Words,
    ) -> Option<Range<usize>> {
        let (edit, shown, editing) = self.begin(selection, 0.);
        let range = editing
            .erased(&edit, &words.letters(), &shown, name)
            .ok()??;
        let Some(words) = words
            .edges()
            .filter(|_| edit.selection().is_empty() && name.starts_with("deleteWord"))
        else {
            return Some(range);
        };
        Some(if name == "deleteWordForward:" {
            edit.caret()..words.end
        } else {
            words.start..edit.caret()
        })
    }
}
