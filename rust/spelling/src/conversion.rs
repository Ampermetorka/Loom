use crate::tables::Replacement;
use std::collections::HashMap;

const LONGEST: usize = 16;
const MOST_ALIKE: usize = 4;

#[derive(Default)]
pub(crate) struct Conversion {
    table: HashMap<Vec<u16>, Vec<Replacement>>,
    lengths: HashMap<u16, usize>,
    first_mask: u64,
}

impl Conversion {
    pub(crate) fn push(&mut self, entry: Replacement) {
        let Some(&first) = entry.from.first() else {
            return;
        };
        if entry.from.len() > LONGEST || entry.to.len() > LONGEST {
            return;
        }
        let alike = self.table.entry(entry.from.clone()).or_default();
        if alike.len() >= MOST_ALIKE {
            return;
        }
        let length = self.lengths.entry(first).or_default();
        *length = entry.from.len().max(*length);
        self.first_mask |= 1u64 << (first & 63);
        alike.push(entry);
        alike.sort_by_key(|rule| (!rule.at_end, !rule.at_start));
    }

    #[inline(always)]
    pub(crate) fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    #[inline(always)]
    pub(crate) fn may_change(&self, word: &[u16]) -> bool {
        !self.table.is_empty()
            && word
                .iter()
                .any(|&letter| (self.first_mask >> (letter & 63)) & 1 != 0)
    }

    pub(crate) fn apply_for_suggest(&self, word: &[u16], limit: usize) -> Option<Vec<u16>> {
        if !self.may_change(word) {
            let mut end = word.len();
            while end > 0 && word[end - 1] == 0x2E {
                end -= 1;
            }
            return (end <= limit).then(|| word[..end].to_vec());
        }
        let mut result = Vec::with_capacity(word.len().min(limit));
        let mut pending_dots = 0usize;
        let mut at = 0;
        while at < word.len() {
            if let Some(found) = self.longest(word, at) {
                for &unit in &found.to {
                    if unit == 0x2E {
                        pending_dots = pending_dots.saturating_add(1);
                    } else {
                        if result.len().saturating_add(pending_dots).saturating_add(1) > limit {
                            return None;
                        }
                        result.resize(result.len() + pending_dots, 0x2E);
                        pending_dots = 0;
                        result.push(unit);
                    }
                }
                at += found.from.len();
            } else {
                let unit = word[at];
                if unit == 0x2E {
                    pending_dots = pending_dots.saturating_add(1);
                } else {
                    if result.len().saturating_add(pending_dots).saturating_add(1) > limit {
                        return None;
                    }
                    result.resize(result.len() + pending_dots, 0x2E);
                    pending_dots = 0;
                    result.push(unit);
                }
                at += 1;
            }
        }
        Some(result)
    }

    pub(crate) fn apply(&self, word: &[u16]) -> Vec<u16> {
        if !self.may_change(word) {
            return word.to_vec();
        }
        let mut result = Vec::with_capacity(word.len());
        let mut at = 0;
        while at < word.len() {
            if let Some(found) = self.longest(word, at) {
                result.extend_from_slice(&found.to);
                at += found.from.len();
            } else {
                result.push(word[at]);
                at += 1;
            }
        }
        result
    }

    fn longest(&self, word: &[u16], start: usize) -> Option<&Replacement> {
        let most = *self.lengths.get(&word[start])?;
        (1..=most.min(word.len() - start)).rev().find_map(|length| {
            let end = start + length;
            self.table.get(&word[start..end])?.iter().find(|entry| {
                (!entry.at_start || start == 0) && (!entry.at_end || end == word.len())
            })
        })
    }
}
