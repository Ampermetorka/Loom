use crate::{LoomBridgeAnswer, keep, with};
use loom_runtime::controls::{
    field::{EditKind, EditRun, EditStep},
    history::{History, Phase},
};
use std::sync::{Arc, Mutex};

pub fn edit(run: EditRun, kind: u8, start: usize, length: usize, inserted: usize) -> EditStep {
    let kind = match kind {
        1 => EditKind::Typing,
        2 => EditKind::Deleting,
        _ => EditKind::Other,
    };
    let run = if kind == EditKind::Deleting && inserted != 0 { EditRun::default() } else { run };
    run.record(kind, start..start.saturating_add(length), start.saturating_add(inserted))
}

#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Edit {
    pub start: usize,
    pub inserted: usize,
    pub anchor: usize,
    pub selected: usize,
}

struct Action {
    id: u64,
    last: u64,
    edit: Edit,
    text: Vec<u8>,
    discarded: Arc<Mutex<Vec<u64>>>,
}

impl Drop for Action {
    fn drop(&mut self) {
        if self.id != 0 && (!self.text.is_empty() || self.edit.inserted == 0)
            && let Ok(mut queue) = self.discarded.lock()
        {
            queue.extend(self.id..=self.last)
        }
    }
}

pub struct Stack {
    history: History<Action>,
    discarded: Arc<Mutex<Vec<u64>>>,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct State {
    stack: u64,
    action: u64,
    discarded: u64,
    released: usize,
    level: usize,
    applying: bool,
    undo: bool,
    redo: bool,
    edit: Edit,
    text: u64,
    bytes: usize,
}

pub fn opened(id: u64, limit: usize) -> u64 {
    if id != 0 { return id }
    let stack = Stack {
        history: History::new(limit),
        discarded: Arc::default(),
    };
    keep(|_| 0, || Some(Mutex::new(stack))).id
}

pub fn update(id: u64, change: impl FnOnce(&mut Stack) -> State) -> State {
    with(id, |stack: &Mutex<Stack>| {
        let mut stack = stack.lock().ok()?;
        let action = change(&mut stack);
        let mut queue = stack.discarded.lock().ok()?;
        let (discarded, released) = if queue.len() <= 1 {
            (queue.pop().unwrap_or_default(), 0)
        } else {
            let batch = crate::bytes(|| Some(queue.drain(..).flat_map(u64::to_le_bytes).collect()));
            (batch.id, batch.length)
        };
        Some(State {
            stack: id,
            discarded,
            released,
            level: stack.history.level(),
            applying: stack.history.phase() != Phase::Editing,
            undo: stack.history.can_undo(true, false),
            redo: stack.history.can_redo(true),
            ..action
        })
    })
    .flatten()
    .unwrap_or_default()
}

impl Stack {
    pub fn group(&mut self, begin: bool) -> State {
        if begin {
            self.history.begin()
        } else {
            self.history.end()
        }
        State::default()
    }

    pub fn add(&mut self, owner: u64, id: u64, edit: Edit, text: &[u8], runs: &[usize]) -> State {
        let Some(last) = id.checked_add(runs.len().saturating_sub(1) as u64) else { return State::default() };
        if id == 0 || text.is_empty() != runs.is_empty() {
            return State::default();
        }
        let mut saved = Vec::new();
        if !text.is_empty() {
            let Ok(length) = u32::try_from(text.len()) else { return State::default() };
            let Ok(string) = str::from_utf8(text) else { return State::default() };
            let count = runs.iter().try_fold(0usize, |total, &n| total.checked_add(n));
            if count != Some(string.encode_utf16().count()) || runs.contains(&0) {
                return State::default();
            }
            saved.reserve_exact(4 + text.len() + runs.len() * 16);
            saved.extend(length.to_le_bytes());
            saved.extend(text);
            let mut end = 0u32;
            for (key, &length) in (id..=last).zip(runs) {
                saved.extend(end.to_le_bytes());
                end += length as u32;
                saved.extend(end.to_le_bytes());
                saved.extend(key.to_le_bytes());
            }
        }
        let action = Action { id, last, edit, text: saved, discarded: self.discarded.clone() };
        self.history.add((owner != 0).then_some(owner), action);
        State::default()
    }

    pub fn remove(&mut self, owner: u64) -> State {
        if owner == 0 {
            self.history.clear()
        } else {
            self.history.remove(owner)
        }
        State::default()
    }

    pub fn next(&mut self, undo: bool) -> State {
        let phase = if undo { Phase::Undoing } else { Phase::Redoing };
        if self.history.phase() != phase && !self.history.start(phase) {
            return State::default();
        }
        let Some(mut change) = self.history.next_action() else { return State::default() };
        let action = &mut change.value;
        let mut state = State { action: std::mem::take(&mut action.id), edit: action.edit, ..State::default() };
        if !action.text.is_empty() {
            let LoomBridgeAnswer { id, length, .. } = crate::bytes(|| Some(std::mem::take(&mut action.text)));
            (state.text, state.bytes) = (id, length);
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_follow_utf16_carets_and_only_join_adjacent_edits() {
        let typed = edit(EditRun::default(), 1, 3, 0, 2);
        assert!(typed.begin && typed.run.typing && !typed.finish);
        assert_eq!(typed.run.end, 5);
        assert!(!edit(typed.run, 1, 5, 0, 1).begin);
        assert!(edit(typed.run, 1, 4, 0, 1).begin);
        assert!(edit(typed.run, 1, 5, 1, 1).begin);
        let deleted = edit(typed.run, 2, 3, 2, 0);
        assert!(deleted.begin && deleted.run.deleting && !deleted.run.typing);
        assert!(!edit(deleted.run, 2, 1, 2, 0).begin);
        assert!(!edit(deleted.run, 2, 3, 1, 0).begin);
        assert!(edit(deleted.run, 2, 0, 2, 0).begin);
        assert!(edit(deleted.run, 2, 3, 1, 1).begin);
        let paste = edit(deleted.run, 3, 3, 0, 2);
        assert!(paste.begin && paste.finish);
        assert_eq!(paste.run, EditRun::default());
        assert!(edit(paste.run, 1, 5, 0, 1).begin);
    }

    #[test]
    fn edits_keep_selection_and_exact_utf16_runs() {
        let id = opened(0, 100);
        let edit = Edit { start: 3, inserted: 1, anchor: 3, selected: 4 };
        let text = "🦆\0中".as_bytes();
        for runs in [&[1, 2][..], &[2, 0, 2], &[usize::MAX, 1]] {
            assert!(!update(id, |s| s.add(1, 5, edit, text, runs)).undo);
        }
        assert!(update(id, |s| s.add(1, 6, edit, text, &[2, 1, 1])).undo);
        let action = update(id, |s| s.next(true));
        assert_eq!((action.edit, action.action), (edit, 6));
        let data = crate::find::<Vec<u8>>(action.text).unwrap();
        assert_eq!(action.bytes, 4 + text.len() + 48);
        assert_eq!(&data[4..4 + text.len()], text);
        let runs = data[4 + text.len()..].as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect::<Vec<_>>();
        assert_eq!(runs, [0, 2, 6, 0, 2, 3, 7, 0, 3, 4, 8, 0]);
        assert!(crate::free(action.text));
        assert!(crate::free(id));
    }

    #[test]
    fn deleting_an_edit_releases_each_native_run_once() {
        let id = opened(0, 1);
        update(id, |s| s.add(4, 10, Edit::default(), b"abc", &[1, 2]));
        let inserted = Edit { inserted: 2, ..Edit::default() };
        let batch = update(id, |s| s.add(4, 12, inserted, &[], &[]));
        assert_eq!(batch.released, 16);
        let keys = crate::find::<Vec<u8>>(batch.discarded).unwrap();
        assert_eq!(*keys, [10u64, 11].into_iter().flat_map(u64::to_le_bytes).collect::<Vec<_>>());
        assert!(crate::free(batch.discarded));
        let done = update(id, |s| s.remove(4));
        assert_eq!(done.discarded, 0);
        assert!(!done.undo && !done.redo);
        assert!(crate::free(id));
    }

    #[test]
    fn host_callbacks_can_add_inverse_steps() {
        let id = opened(0, 100);
        let (first, second) = (0x6000_0000_1000, 0x6000_0000_2000);
        update(id, |s| s.group(true));
        update(id, |s| s.add(first, 1, Edit::default(), &[], &[]));
        update(id, |s| s.add(second, 2, Edit::default(), &[], &[]));
        update(id, |s| s.add(0, 3, Edit::default(), &[], &[]));
        assert!(update(id, |s| s.group(false)).undo);
        assert_eq!(update(id, |s| s.remove(first)).discarded, 1);
        let step = update(id, |s| s.next(true));
        assert!(step.applying);
        assert_eq!((step.action, step.level), (3, 1));
        assert_eq!(update(id, |s| s.next(false)).action, 0);
        update(id, |s| s.add(0, 4, Edit::default(), &[], &[]));
        assert_eq!(update(id, |s| s.next(true)).action, 2);
        update(id, |s| s.add(second, 5, Edit::default(), &[], &[]));
        let done = update(id, |s| s.next(true));
        assert!(done.redo && !done.undo && !done.applying);
        assert_eq!(update(id, |s| s.next(false)).action, 5);
        assert_eq!(update(id, |s| s.next(false)).action, 4);
        assert_eq!(update(id, |s| s.next(false)).action, 0);
        assert!(crate::free(id));
    }

    #[test]
    fn expired_callbacks_are_returned_once() {
        let id = opened(0, 100);
        for n in 1..=100 {
            assert_eq!(update(id, |s| s.add(0, n, Edit::default(), &[], &[])).discarded, 0);
        }
        assert_eq!(update(id, |s| s.add(0, 101, Edit::default(), &[], &[])).discarded, 1);
        assert_eq!(update(id, |s| s.next(true)).action, 101);
        update(id, |s| s.add(0, 102, Edit::default(), &[], &[]));
        assert!(update(id, |s| s.next(true)).redo);
        assert_eq!(update(id, |s| s.add(0, 103, Edit::default(), &[], &[])).discarded, 102);
        let batch = update(id, |s| s.remove(0));
        assert_eq!(batch.released, 800);
        let mut removed = with(batch.discarded, |data: &Vec<u8>| {
            data.as_chunks::<8>().0.iter().copied().map(u64::from_le_bytes).collect::<Vec<_>>()
        }).unwrap();
        assert!(crate::free(batch.discarded));
        assert_eq!(update(id, |s| s.remove(0)).discarded, 0);
        removed.sort_unstable();
        assert_eq!(removed, (2..=100).chain([103]).collect::<Vec<_>>());
        assert!(crate::free(id));
    }
}
