use crate::{
    compounds::{CheckedCache, MOST_PARTS, Miss},
    dictionary::Dictionary,
    flags::{self, PLAIN_FORBIDDEN, PLAIN_HIDDEN, PLAIN_KNOWN},
    hash::Hash,
    stems::SearchMode,
};

pub(crate) const EFFORT: usize = 200_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Alone,
    First,
    Opening,
    Middle,
    Last,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Unknown,
    Forbidden,
    Known,
}

#[derive(Clone, Copy)]
pub(crate) struct Reading {
    pub(crate) word: u32,
    pub(crate) prefix: Option<u32>,
    pub(crate) suffix: Option<u32>,
    pub(crate) inner: Option<u32>,
}

pub(crate) struct Reader<'a> {
    pub(crate) dictionary: &'a Dictionary,
    pub(crate) left: usize,
    pub(crate) checked: CheckedCache,
    pub(crate) misses: Vec<Miss>,
    pub(crate) is_open: bool,
    pub(crate) exact_effort: bool,
    pub(crate) skipped_bound: usize,
    pub(crate) most_parts: usize,
    pub(crate) parts: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(dictionary: &'a Dictionary) -> Self {
        Self {
            dictionary,
            left: EFFORT,
            checked: CheckedCache::new(),
            misses: Vec::new(),
            is_open: false,
            exact_effort: true,
            skipped_bound: 0,
            most_parts: MOST_PARTS,
            parts: 0,
        }
    }

    pub(crate) fn fast(dictionary: &'a Dictionary) -> Self {
        Self {
            exact_effort: false,
            ..Self::new(dictionary)
        }
    }

    pub(crate) fn is_tired(&self) -> bool {
        self.left == 0
    }

    pub(crate) fn spend(&mut self, steps: usize) -> bool {
        self.left = self.left.saturating_sub(steps);
        self.left > 0
    }

    pub(crate) fn rest(&mut self) {
        self.left = EFFORT;
        self.skipped_bound = 0;
    }

    pub(crate) fn has(&self, set: u32, flag: u16) -> bool {
        self.dictionary.has(set, flag)
    }

    pub(crate) fn stem(&self, reading: Reading) -> u32 {
        self.dictionary.words.flags(reading.word)
    }

    pub(crate) fn keeps_case(&self, reading: Option<Reading>) -> bool {
        reading.is_some_and(|reading| {
            self.dictionary
                .marks(reading, self.dictionary.rules.keeps_case)
        })
    }

    pub(crate) fn look_word(&mut self, word: &[u16], capitals: bool) -> (Answer, Option<Reading>) {
        self.look(word, Hash::of(word), capitals)
    }

    pub(crate) fn look(
        &mut self,
        word: &[u16],
        hash: Hash,
        capitals: bool,
    ) -> (Answer, Option<Reading>) {
        let dictionary = self.dictionary;
        let mut found = None;
        let mut is_forbidden = false;
        let allow_suffix = self.exact_effort
            || dictionary.rules.strips_fully
            || word.is_empty()
            || dictionary.hints.profile.has_suffix_first(word[0]);
        dictionary.each_mode(
            word,
            hash,
            &mut self.left,
            SearchMode {
                suffix: allow_suffix,
                prefix: true,
                prefixed_suffix: true,
            },
            &mut self.skipped_bound,
            &mut |reading| {
                let set = dictionary.words.flags(reading.word);
                if reading.prefix.is_none() && reading.suffix.is_none() {
                    match dictionary.flags.plain_state(set) {
                        PLAIN_KNOWN => {
                            found = Some(reading);
                            return true;
                        }
                        PLAIN_HIDDEN => {
                            if capitals {
                                found = Some(reading);
                                return true;
                            }
                            return false;
                        }
                        PLAIN_FORBIDDEN => {
                            is_forbidden = true;
                            return true;
                        }
                        _ => return false,
                    }
                }
                if dictionary.has(set, dictionary.rules.forbidden) {
                    if dictionary.fits(reading, Place::Alone) {
                        is_forbidden = true;
                    }
                    return false;
                }
                if (!capitals && dictionary.has(set, flags::HIDDEN))
                    || !dictionary.fits(reading, Place::Alone)
                {
                    return false;
                }
                if dictionary.rules.forbids_warned && dictionary.has(set, dictionary.rules.warned) {
                    return false;
                }
                found = Some(reading);
                true
            },
        );
        match found {
            Some(reading) => (Answer::Known, Some(reading)),
            None if is_forbidden => (Answer::Forbidden, None),
            None => (Answer::Unknown, None),
        }
    }
}

pub(crate) enum SmallList<T, const N: usize> {
    Inline { items: [T; N], len: usize },
    Heap(Vec<T>),
}

impl<T: Copy + Default, const N: usize> SmallList<T, N> {
    pub(crate) fn new() -> Self {
        Self::Inline {
            items: [T::default(); N],
            len: 0,
        }
    }

    pub(crate) fn push(&mut self, value: T) {
        match self {
            Self::Inline { items, len } if *len < N => {
                items[*len] = value;
                *len += 1;
            }
            Self::Inline { items, len } => {
                let mut heap = Vec::with_capacity(N * 2);
                heap.extend_from_slice(&items[..*len]);
                heap.push(value);
                *self = Self::Heap(heap);
            }
            Self::Heap(heap) => heap.push(value),
        }
    }

    pub(crate) fn clear(&mut self) {
        match self {
            Self::Inline { len, .. } => *len = 0,
            Self::Heap(heap) => heap.clear(),
        }
    }

    pub(crate) fn pop(&mut self) {
        match self {
            Self::Inline { len, .. } if *len > 0 => *len -= 1,
            Self::Inline { .. } => {}
            Self::Heap(heap) => {
                heap.pop();
            }
        }
    }

    pub(crate) fn truncate(&mut self, new_len: usize) {
        match self {
            Self::Inline { len, .. } => *len = (*len).min(new_len),
            Self::Heap(heap) => heap.truncate(new_len),
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } => *len,
            Self::Heap(heap) => heap.len(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::Inline { items, len } => &items[..*len],
            Self::Heap(heap) => heap.as_slice(),
        }
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            Self::Inline { items, len } => &mut items[..*len],
            Self::Heap(heap) => heap.as_mut_slice(),
        }
    }
}
