use crate::letters::{Letters, composed};
use std::{borrow::Cow, cell::OnceCell, collections::HashSet};

pub struct WordList<'a> {
    given: Vec<&'a [u16]>,
    known: OnceCell<HashSet<Cow<'a, [u16]>>>,
}

impl<'a> WordList<'a> {
    pub fn new(given: Vec<&'a [u16]>) -> Self {
        Self {
            given,
            known: OnceCell::new(),
        }
    }

    pub fn contains(&self, word: &[u16]) -> bool {
        !self.given.is_empty()
            && self
                .known
                .get_or_init(|| self.given.iter().map(|&given| whole(given)).collect())
                .contains(word)
    }
}

pub struct Listed<'a> {
    pub ignored: WordList<'a>,
    pub learned: WordList<'a>,
}

impl Listed<'_> {
    pub fn contains(&self, word: &[u16]) -> bool {
        self.ignored.contains(word)
            || self.learned.contains(word)
            || !self.learned.given.is_empty()
                && lowered_start(word).is_some_and(|lowered| self.learned.contains(&lowered))
    }
}

fn whole(word: &[u16]) -> Cow<'_, [u16]> {
    if word.iter().any(|letter| (0x300..=0x36F).contains(letter)) {
        Cow::Owned(composed(word.iter().copied()))
    } else {
        Cow::Borrowed(word)
    }
}

fn lowered_start(word: &[u16]) -> Option<Vec<u16>> {
    let (&first, rest) = word.split_first()?;
    let letters = Letters::usual();
    let low = letters.lower(first);
    if low == first || rest.iter().any(|&letter| letters.lower(letter) != letter) {
        return None;
    }
    let mut lowered = word.to_vec();
    lowered[0] = low;
    Some(lowered)
}
