use super::{
    characters::{Characters, Clusters},
    field::{FieldEditor, FieldError, FieldInput, Grapheme},
};
use std::ops::Range;

pub fn same_content(a: (&str, Grapheme), b: (&str, Grapheme)) -> bool {
    if a.0 == b.0 {
        return true;
    }
    if let (Some(x), Some(y)) = (a.1.decimal, b.1.decimal) {
        return x == y;
    }
    if a.0.is_ascii() && b.0.is_ascii() {
        return a.0.eq_ignore_ascii_case(b.0);
    }
    loom_strings::canonical(a.0)
        .chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .eq(loom_strings::canonical(b.0)
            .chars()
            .flat_map(char::to_uppercase)
            .flat_map(char::to_lowercase))
}

pub fn location(
    rules: &impl Characters,
    text: &str,
    previous: &str,
    caret: Range<usize>,
) -> Result<usize, FieldError> {
    let end = text.encode_utf16().count();
    if !caret.is_empty() || caret.start >= previous.encode_utf16().count() {
        return Ok(end);
    }
    let mut old = Clusters::new(rules, previous)?.filter(|(_, g)| g.letter || g.number);
    let mut pos = 0;
    let mut count = 0;
    let mut typed = 0;
    let mut bytes = 0;
    for ch in previous.chars() {
        if pos >= caret.start {
            break;
        }
        pos += ch.len_utf16();
        bytes += ch.len_utf8();
    }
    if pos == caret.start {
        typed = Clusters::new(rules, &previous[..bytes])?
            .filter(|(_, g)| g.letter || g.number)
            .count();
    }
    let mut selected = if typed == 0 { 0 } else { end };
    let mut offset = 0;
    for (s, g) in Clusters::new(rules, text)? {
        offset += s.encode_utf16().count();
        if g.letter || g.number {
            if !old.next().is_some_and(|o| rules.equal_content(o, (s, g))) {
                return Ok(end);
            }
            count += 1;
            if count == typed {
                selected = offset;
            }
        }
    }
    Ok(if old.next().is_none() { selected } else { end })
}

#[derive(Default)]
pub struct SyncedText {
    pub text: String,
}

impl SyncedText {
    pub fn receive(
        &mut self,
        rules: &impl Characters,
        editor: &mut FieldEditor,
        text: &str,
    ) -> Result<bool, FieldError> {
        if self.text == text {
            return Ok(false);
        }
        let caret = location(rules, text, editor.edit.text(), editor.edit.selection())?;
        let changed = editor
            .event(rules, None, FieldInput::Reset(text))?
            .changed();
        self.text.clear();
        self.text.push_str(text);
        if changed {
            editor.edit.select(caret, caret);
        }
        Ok(changed)
    }

    pub fn unsaved<'a>(
        &mut self,
        rules: &impl Characters,
        editor: &'a FieldEditor,
        search: bool,
    ) -> Result<Option<&'a str>, FieldError> {
        let edit = &editor.edit;
        if edit.marked().is_some()
            && (!edit.allow.is_empty()
                || edit.limit > 0 && Clusters::new(rules, edit.text())?.count() > edit.limit)
        {
            return Ok(None);
        }
        let text = if search {
            super::search::query(edit.text())
        } else {
            edit.text()
        };
        if text == self.text {
            return Ok(None);
        }
        self.text.clear();
        self.text.push_str(text);
        Ok(Some(text))
    }
}
