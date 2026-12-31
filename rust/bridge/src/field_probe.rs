use super::{super::{NO_RANGE, ShownRange}, code_text, field_rules, guard, lend};
use loom_runtime::controls::{caret::location, characters::WordMap, field::TextEdit};

fn with_text<T: Copy>(id: u64, text: *const u8, size: usize, missing: T, action: impl FnOnce(&TextEdit) -> Option<T>) -> T {
    if id == 0 {
        return code_text(text, size, missing, |text| action(&TextEdit::new(text, 0, false)).unwrap_or(missing));
    }
    super::saved(id).and_then(|editor| action(&editor.edit)).unwrap_or(missing)
}

fn unit(edit: &TextEdit, cuts: &[usize], offset: usize, action: u32, forward: bool, windows: bool) -> Option<ShownRange> {
    let rules = field_rules(None);
    let mut words = WordMap::default();
    let at = edit.snapped(offset);
    if action <= 2 {
        words.update(&rules, edit.text()).ok()?;
    } else if action <= 5 {
        words.update_with_breaks(&rules, edit.text(), |start, run| {
            let lo = cuts.partition_point(|&cut| cut <= start);
            let end = start + run.encode_utf16().count();
            std::borrow::Cow::Owned(cuts[lo..].iter().take_while(|&&cut| cut < end).map(|&cut| cut - start).collect())
        }).ok()?;
    }
    let point = |at| at..at;
    let range = match action {
        1 => words.word_at(at),
        2 => point(words.move_word(at, forward)),
        3 => words.dictionary_word(at),
        4 => point(words.dictionary_step(edit, at, forward, windows)),
        5 => words.double_click(at)?,
        6 => point(edit.before(&rules, at).ok()?),
        7 => point(edit.after(&rules, at).ok()?),
        8 => point(edit.erased_before(&rules, at).ok()?),
        9 => point(edit.grapheme_boundary(&rules, at, false).ok()?),
        _ => return None,
    };
    Some(ShownRange { start: range.start as isize, end: range.end as isize })
}

control_calls! {
    fn loom_field_location(text:*const u8, length:usize, old:*const u8, size:usize, start:usize, end:usize) -> usize = 0,
        code_text(text, length, 0, |text| code_text(old, size, 0, |old| location(&field_rules(None), text, old, start..end).unwrap_or(0)));
    fn loom_field_unit(id:u64, text:*const u8, size:usize, cuts:*const usize, count:usize, offset:usize, action:u32, forward:bool, windows:bool) -> ShownRange = NO_RANGE,
        lend(cuts, count, |cuts| with_text(id, text, size, NO_RANGE, |edit| unit(edit, cuts.unwrap_or_default(), offset, action, forward, windows)));
}

#[test]
fn field_measurement_can_read_the_same_editor_again() {
    let id = super::open(0, "first", 1, u64::MAX).id;
    let read = with_text(id, b"".as_ptr(), 0, false, |edit| {
        let object = crate::find::<super::Editor>(id)?;
        let mut state = object.try_lock().ok()?;
        std::sync::Arc::make_mut(&mut state).edit.reset("next");
        Some(edit.text() == "first")
    });
    assert!(read);
    assert_eq!(super::saved(id).unwrap().edit.text(), "next");
    assert!(crate::free(id));
}
