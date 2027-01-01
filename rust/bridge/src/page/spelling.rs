use super::{LivePage, PageHandle, find, frame::Writer, interaction};
use loom_runtime::{controls::field::TextEdit, identity::InstanceId};
use loom_spelling::{Edited, FieldSpelling, Speller, Turn, widened};
use std::{ops::Range, sync::Arc};

#[derive(Default)]
pub(super) struct Field {
    pub identity: InstanceId,
    text: Arc<str>,
    spelling: FieldSpelling,
    seen: Range<usize>,
    left: bool,
    queries: usize,
    asked: Option<u64>,
}

pub(super) enum Checker<'a> {
    Own { speller: &'a Arc<Speller>, waits: bool, lookup: Option<usize> },
    Host { answer: Option<(u64, &'a [Range<usize>])>, asked: Option<Asked> },
}

pub(super) struct Asked {
    pub stamp: u64,
    pub start: usize,
    pub text: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Progress {
    revision: usize,
    start: usize,
    end: usize,
    pub(super) changed: bool,
    pending: bool,
    tracked: bool,
    settled: bool,
    pub(crate) word: crate::LoomBridgeAnswer,
}

impl Progress {
    pub(super) fn write(&self, out: &mut Writer) -> Option<()> {
        out.u64(self.revision as u64)?;
        out.u64(self.start as u64)?;
        out.u64(self.end as u64)?;
        let flags = u8::from(self.changed)
            | (u8::from(self.pending) << 1)
            | (u8::from(self.tracked) << 2)
            | (u8::from(self.settled) << 3);
        out.byte(flags)?;
        let word = if self.word.state == 0 { self.word.id } else { 0 };
        out.u64(word)
    }
}

impl Field {
    fn update(&mut self, edit: Option<&TextEdit>, checker: &mut Checker, stamps: &mut u64, result: &mut Progress) -> bool {
        let moved = self.left != edit.is_none();
        self.left = edit.is_none();
        let letters = edit.and_then(|edit| {
            let text = edit.shared_text();
            if Arc::ptr_eq(&self.text, &text) || self.text == text {
                return None;
            }
            self.text = text;
            Some(self.text.encode_utf16().collect())
        });
        let mut changed = letters.is_some() && !self.spelling.marks().is_empty();
        let edit = Edited {
            letters,
            selection: edit.map_or(0..0, TextEdit::selection),
            is_typing: edit.is_some_and(TextEdit::is_typing),
            is_composing: edit.map_or_else(|| self.spelling.composing(), |edit| edit.marked().is_some()),
            is_left: self.left,
        };
        if moved || edit.letters.is_some() || edit.is_composing {
            self.asked = None;
        }
        let lookup = match checker { Checker::Own { lookup, .. } => *lookup, Checker::Host { .. } => None };
        let seen = if lookup.is_some() { 0..usize::MAX } else { self.seen.clone() };
        if let Some(turn) = self.spelling.prepare(edit, result.revision, seen) {
            match checker {
                Checker::Own { speller, waits, .. } => {
                    let letters = self.spelling.letters();
                    let found = if *waits { crate::spelling::inspect(speller, letters, &turn, true) } else { crate::spelling::checked(speller, letters, &turn) };
                    if *waits { result.revision = found.revision }
                    changed |= self.spelling.finish(found.checked, found.typed, found.misspellings);
                }
                Checker::Host { answer, asked } => changed |= self.hear(turn, answer, asked, stamps),
            }
        }
        if let Checker::Own { speller, .. } = checker && !self.spelling.composing() {
            result.pending |= self.spelling.waits_in(self.seen.clone());
            if let Some(word) = lookup.and_then(|offset| self.spelling.mark_at(offset)) {
                (result.start, result.end) = (word.start, word.end);
                result.word = crate::text_editor::proposal(None, Some(speller.clone()), self.spelling.letters()[word].to_vec());
            }
        }
        changed
    }

    fn hear(&mut self, turn: Turn, answer: &mut Option<(u64, &[Range<usize>])>, asked: &mut Option<Asked>, stamps: &mut u64) -> bool {
        let letters = self.spelling.letters();
        let range = widened(letters, turn.range, turn.most);
        if let Some((_, found)) = answer.take_if(|(stamp, _)| self.asked == Some(*stamp)) {
            let mut typed = None;
            let found = found.iter().map(|word| range.start + word.start..range.end.min(range.start + word.end))
                .filter(|word| {
                    let is_typed = word.start <= turn.caret && turn.caret <= word.end;
                    if is_typed { typed = Some(word.clone()) }
                    !is_typed && word.start < word.end
                })
                .collect();
            self.asked = None;
            return self.spelling.finish(range, typed, found);
        }
        if answer.is_none() && asked.is_none() {
            *stamps += 1;
            self.asked = Some(*stamps);
            *asked = Some(Asked { stamp: *stamps, start: range.start, text: String::from_utf16_lossy(&letters[range]) });
        }
        false
    }

    pub(super) fn describe(&self, out: &mut Writer) -> Option<()> {
        out.count(self.seen.start)?;
        out.count(self.seen.end)?;
        out.count(self.queries)?;
        out.byte(self.left.into())?;
        out.byte(self.spelling.is_pending().into())?;
        out.byte(self.spelling.waits_in(self.seen.clone()).into())?;
        for word in self.spelling.marks() {
            out.count(word.start)?;
            out.count(word.end)?;
        }
        Some(())
    }
}

impl LivePage {
    pub(super) fn spell(&mut self, speller: &Arc<Speller>, revision: usize, waits: bool, focused: bool, lookup: Option<usize>) -> Option<Progress> {
        let revision = if waits { revision } else { speller.news().0 };
        let mut result = self.turn_spelling(revision, focused, &mut Checker::Own { speller, waits, lookup })?;
        if !waits {
            let (latest, is_busy) = speller.news();
            result.pending |= is_busy || latest != revision;
            result.revision = latest;
        }
        Some(result)
    }

    pub(super) fn turn_spelling(&mut self, revision: usize, focused: bool, checker: &mut Checker) -> Option<Progress> {
        let mut result = Progress { revision, settled: true, ..Progress::default() };
        let active = if focused && !self.page.types_private() { self.page.focused_identity() } else { None };
        if let Some(identity) = active
            && !self.spelling.iter().any(|field| field.identity == identity)
        {
            self.spelling.push(Field { identity, ..Field::default() });
        }
        let mut at = 0;
        while at < self.spelling.len() {
            let identity = self.spelling[at].identity;
            let snapshot = self.page.snapshot().ok()?;
            let Some(element) = snapshot.layout.spelling_element(snapshot.session, identity).ok()? else {
                self.spelling.swap_remove(at);
                continue;
            };
            at += 1;
            if snapshot.layout.is_hidden(element) { continue }
            let focused = active == Some(identity);
            let seen = if focused { Some(interaction::seen_units(self)?) } else { None };
            let field = &mut self.spelling[at - 1];
            let edit = if let Some(seen) = seen {
                result.settled = !field.left && field.queries != 0 && field.seen == seen;
                field.queries += 1;
                field.seen = seen;
                Some(self.page.field_edit()?)
            } else {
                if field.left && !field.spelling.needs_update(revision, field.seen.clone()) {
                    continue;
                }
                None
            };
            if field.update(edit, checker, &mut self.spelling_stamps, &mut result) {
                self.page.mark_misspelled(field.identity, &field.text, field.spelling.marks()).ok()?;
                result.changed = true;
            }
        }
        result.tracked = !self.spelling.is_empty();
        Some(result)
    }
}

pub(crate) fn check(page: u64, speller: u64, revision: usize, waits: bool, focused: bool, lookup: Option<usize>) -> Option<Progress> {
    let handle = find::<PageHandle>(page)?;
    let speller = find::<Speller>(speller)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    let _fonts = live.library.lend_fonts();
    live.spell(&speller, revision, waits, focused, lookup)
}

pub struct Spelled {
    pub revision: usize,
    pub is_pending: bool,
    pub is_changed: bool,
}

pub fn spell_page(page: u64, speller: u64, revision: usize, waits: bool) -> Option<Spelled> {
    let is_typing = super::program::with_page(page, |page| page.field_edit().is_some_and(|edit| edit.multiline))?;
    let found = check(page, speller, revision, waits, is_typing, None)?;
    Some(Spelled { revision: found.revision, is_pending: found.pending, is_changed: found.changed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_runtime::controls::field::EditKind;
    use loom_spelling::{Dictionary, Script, Turn};

    fn checker() -> Arc<Speller> {
        let words = Dictionary::read(b"SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n", b"3\nhello\nworld/S\nthe\n").unwrap();
        Arc::new(Speller::of(Script::Latin, words))
    }

    fn own(speller: &Arc<Speller>) -> Checker<'_> {
        Checker::Own { speller, waits: true, lookup: None }
    }

    #[test]
    fn marks_match_the_whole_text_after_edits_undo_and_redo() {
        let checker = checker();
        let rules = interaction::field_rules(None);
        let long = "hello wrold ".repeat(90);
        let run = "wrold,".repeat(30);
        let pieces = [&long, &format!("{long}teh"), &run, &run.repeat(2), "wrold", " ", "hello", ",", "-", "teh", "@", "\n", "the", "'", ".", "é", "👍", "s"];
        let mut state = 0x5EEDu64;
        let mut random = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % limit.max(1) as u64) as usize
        };
        let mut result = Progress::default();
        for _ in 0..40 {
            let mut edit = TextEdit::new("", 0, true);
            let mut field = Field::default();
            for _ in 0..60 {
                let start = random(edit.length() + 1);
                let length = if random(3) == 0 { random(8) } else { 0 };
                match random(8) {
                    0 => edit.select(start, start),
                    1 => edit.undo(),
                    2 => edit.redo(),
                    _ => {
                        let piece = pieces[random(pieces.len())];
                        let kind = if random(2) == 0 { EditKind::Typing } else { EditKind::Other };
                        edit.replace_range(&rules, Some(start..edit.length().min(start + length)), piece, kind).unwrap();
                    }
                }
                if random(3) > 0 {
                    let from = random(edit.length() + 1);
                    field.seen = if random(2) == 0 { 0..usize::MAX } else { from..from + random(400) };
                    field.update(Some(&edit), &mut own(&checker), &mut 0, &mut result);
                }
                if edit.length() > 6000 {
                    edit.replace_range(&rules, Some(0..random(edit.length())), "", EditKind::Other).unwrap();
                }
            }
            field.seen = 0..usize::MAX;
            field.update(Some(&edit), &mut own(&checker), &mut 0, &mut result);
            loop {
                field.update(None, &mut own(&checker), &mut 0, &mut result);
                if !field.spelling.is_pending() { break }
            }
            let text = edit.text().encode_utf16().collect::<Vec<_>>();
            let full = checker.settled(&text, &Turn::whole(&text)).0;
            assert_eq!(field.spelling.marks(), full.misspellings, "{:?}", edit.text());
        }
    }

    #[test]
    fn marks_stay_while_a_long_text_is_checked_again() {
        let checker = checker();
        let text = "hello wrold teh ".repeat(800);
        let edit = TextEdit::new(&text, 0, true);
        let mut field = Field { seen: 0..usize::MAX, ..Field::default() };
        let mut result = Progress::default();
        field.update(Some(&edit), &mut own(&checker), &mut 0, &mut result);
        while field.spelling.is_pending() {
            field.update(None, &mut own(&checker), &mut 0, &mut result);
        }
        assert_eq!(field.spelling.marks().len(), 1600);
        result.revision = checker.ignore(&"teh".encode_utf16().collect::<Vec<_>>()).revision;
        field.update(None, &mut own(&checker), &mut 0, &mut result);
        assert!(field.spelling.is_pending());
        assert!(field.spelling.marks().len() > 1200);
        while field.spelling.is_pending() {
            field.update(None, &mut own(&checker), &mut 0, &mut result);
        }
        let letters = field.spelling.letters();
        assert_eq!(field.spelling.marks(), checker.settled(letters, &Turn::whole(letters)).0.misspellings);
        assert_eq!(field.spelling.marks().len(), 800);
    }
}
