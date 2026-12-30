//! Undo and redo of the skins that are being edited: for each draft a history in memory over the text as it was opened.

use super::{
    history::{History, MAX_BYTES, Move},
    record::Date,
    signing::OverrideError,
};
use std::sync::{Mutex, PoisonError};

const MAX_DRAFTS: usize = 32;
const MAX_KEPT: usize = 32 << 20;

/// Who edits, and the file.
pub type Key = (String, String);

static KEPT: Mutex<Vec<(Key, Draft)>> = Mutex::new(Vec::new());

#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub history: History,
    initial: String,
}

/// An edit of a draft: the request, the title of the change and when it was made.
#[derive(Clone, Copy)]
pub struct Edit<'a> {
    pub request: &'a str,
    pub title: &'a str,
    pub date: Date,
}

impl Draft {
    pub fn new(id: &str, initial: &str, created: Date) -> Self {
        Self { history: History::new(id, created), initial: initial.into() }
    }

    fn at(&self, number: i64) -> &str {
        self.history.version(number).map_or(&self.initial, |version| &version.source)
    }

    pub fn source(&self) -> &str {
        self.at(self.history.current)
    }

    fn bytes(&self) -> usize {
        self.initial.len() + self.history.versions.iter().map(|version| version.source.len()).sum::<usize>()
    }

    /// The text a move lands on, and the request and the title of the change that it takes back or repeats.
    pub fn moved(&self, step: Move) -> Result<(&str, Option<(&str, &str)>), OverrideError> {
        let target = self.history.target(step)?;
        let change = self.history.version(target.max(self.history.current));
        Ok((self.at(target), change.map(|change| (change.request.as_str(), change.summary.as_str()))))
    }

    /// The draft after a move, or after an edit that made `source`.
    pub fn saved(mut self, step: Option<Move>, source: &str, edit: Edit<'_>) -> Result<Self, OverrideError> {
        if let Some(step) = step {
            self.history.current = self.history.target(step)?;
            if self.source() != source {
                return Err(OverrideError::new("Draft history changed during validation"));
            }
        } else if self.source() != source {
            self.history.append(edit.request, edit.title, source, edit.date, None, "", "");
            while self.history.versions.len() > 1 && self.bytes() > MAX_BYTES {
                self.history.versions.remove(0);
            }
        }
        Ok(self)
    }
}

fn kept<T>(work: impl FnOnce(&mut Vec<(Key, Draft)>) -> T) -> T {
    work(&mut KEPT.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The draft of a file, when its text is still the one that was saved last.
pub fn find(key: &Key, source: &str) -> Option<Draft> {
    kept(|drafts| {
        drafts.iter().find(|(other, draft)| other == key && draft.source() == source).map(|(_, draft)| draft.clone())
    })
}

/// Keeps a draft as the newest one; the oldest go when there are more than 32 or more than 32 MiB.
pub fn keep(key: Key, draft: Draft) {
    kept(|drafts| {
        drafts.retain(|(other, _)| *other != key);
        drafts.push((key, draft));
        while drafts.len() > 1
            && (drafts.len() > MAX_DRAFTS || drafts.iter().map(|(_, draft)| draft.bytes()).sum::<usize>() > MAX_KEPT)
        {
            drafts.remove(0);
        }
    });
}

/// Forgets the draft of a file, or every draft of an owner.
pub fn forget(owner: &str, file: Option<&str>) {
    kept(|drafts| drafts.retain(|((by, of), _)| by != owner || file.is_some_and(|file| file != of)));
}
