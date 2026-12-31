use std::ops::Range;

use crate::{
    dictionary::{Dictionary, LONGEST_WORD},
    flags,
    hash::Hash,
    letters::is_digit,
    reader::{Answer, Place, Reader, Reading},
    rules::{Rules, Step},
    stems::SearchMode,
    suggestions::nears_word,
};

pub(crate) const MOST_PARTS: usize = 32;
const BEFORE_HYPHEN: [u16; 3] = [0x46, 0x47, 0x48];

#[derive(Clone, Copy, Default)]
pub(crate) struct Part {
    set: u32,
    edges: u32,
    start: u8,
    end: u8,
    stem: u8,
    words: u8,
    ending_syllables: u8,
    is_plain: bool,
    forces_capital: bool,
}

const INLINE_SLOTS: usize = 32;
const INLINE_ITEMS: usize = 8;

struct PartCache {
    inline_table: [u64; INLINE_SLOTS],
    inline_items: [Part; INLINE_ITEMS],
    table: Vec<u64>,
    items: Vec<Part>,
    item_count: usize,
    count: usize,
    spilled_table: bool,
    spilled_items: bool,
}

impl PartCache {
    fn new() -> Self {
        Self {
            inline_table: [0; INLINE_SLOTS],
            inline_items: [Part::default(); INLINE_ITEMS],
            table: Vec::new(),
            items: Vec::new(),
            item_count: 0,
            count: 0,
            spilled_table: false,
            spilled_items: false,
        }
    }

    fn slot(key: u32, mask: usize) -> usize {
        (key.wrapping_mul(0x9E37_79B9) >> 16) as usize & mask
    }

    fn item(&self, index: usize) -> Part {
        if self.spilled_items {
            self.items[index]
        } else {
            self.inline_items[index]
        }
    }

    fn push_item(&mut self, part: Part) {
        if self.spilled_items {
            self.items.push(part);
        } else if self.item_count < INLINE_ITEMS {
            self.inline_items[self.item_count] = part;
        } else {
            self.items = Vec::with_capacity(INLINE_ITEMS * 2);
            self.items.extend_from_slice(&self.inline_items);
            self.items.push(part);
            self.spilled_items = true;
        }
        self.item_count += 1;
    }

    fn get(&self, key: u32) -> Option<(usize, usize)> {
        if self.count == 0 {
            return None;
        }
        let table: &[u64] = if self.spilled_table {
            &self.table
        } else {
            &self.inline_table
        };
        let mask = table.len() - 1;
        let mut at = Self::slot(key, mask);
        loop {
            let entry = table[at];
            if entry == 0 {
                return None;
            }
            if (entry >> 32) as u32 == key {
                let span = entry as u32;
                return Some(((span >> 4) as usize, (span & 0xF) as usize));
            }
            at = (at + 1) & mask;
        }
    }

    fn insert(&mut self, key: u32, base: usize, len: usize) {
        let entry = (u64::from(key) << 32) | u64::from(((base as u32) << 4) | (len as u32));
        if !self.spilled_table {
            if self.count * 2 < INLINE_SLOTS {
                let mask = INLINE_SLOTS - 1;
                let mut at = Self::slot(key, mask);
                while self.inline_table[at] != 0 {
                    at = (at + 1) & mask;
                }
                self.inline_table[at] = entry;
                self.count += 1;
                return;
            }
            self.spill_table();
        } else if self.count * 2 >= self.table.len() {
            self.grow();
        }
        let mask = self.table.len() - 1;
        let mut at = Self::slot(key, mask);
        while self.table[at] != 0 {
            at = (at + 1) & mask;
        }
        self.table[at] = entry;
        self.count += 1;
    }

    fn spill_table(&mut self) {
        let size = INLINE_SLOTS * 2;
        self.table = vec![0; size];
        let mask = size - 1;
        for &entry in &self.inline_table {
            if entry != 0 {
                let mut at = Self::slot((entry >> 32) as u32, mask);
                while self.table[at] != 0 {
                    at = (at + 1) & mask;
                }
                self.table[at] = entry;
            }
        }
        self.spilled_table = true;
    }

    fn grow(&mut self) {
        let size = self.table.len() * 2;
        let mask = size - 1;
        let old = std::mem::replace(&mut self.table, vec![0; size]);
        for entry in old {
            if entry != 0 {
                let mut at = Self::slot((entry >> 32) as u32, mask);
                while self.table[at] != 0 {
                    at = (at + 1) & mask;
                }
                self.table[at] = entry;
            }
        }
    }
}

pub(crate) struct CheckedCache {
    entries: Vec<u32>,
    count: usize,
}

impl CheckedCache {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            count: 0,
        }
    }

    fn clear(&mut self) {
        if self.count > 0 {
            if self.entries.len() > 1024 {
                self.entries.truncate(64);
            }
            self.entries.fill(0);
            self.count = 0;
        }
    }

    fn key(range: &Range<usize>) -> u32 {
        (((range.start as u32) << 9) | (range.end as u32)) + 1
    }

    fn slot(key: u32, mask: usize) -> usize {
        (key.wrapping_mul(0x9E37_79B9) >> 16) as usize & mask
    }

    fn get(&self, range: &Range<usize>) -> Option<bool> {
        if self.entries.is_empty() {
            return None;
        }
        let key = Self::key(range);
        let mask = self.entries.len() - 1;
        let mut at = Self::slot(key, mask);
        loop {
            let entry = self.entries[at];
            if entry == 0 {
                return None;
            }
            if entry >> 1 == key {
                return Some(entry & 1 != 0);
            }
            at = (at + 1) & mask;
        }
    }

    fn insert(&mut self, range: &Range<usize>, value: bool) {
        if self.entries.is_empty() {
            self.entries = vec![0; 64];
        } else if self.count * 2 >= self.entries.len() {
            self.grow();
        }
        let key = Self::key(range);
        let mask = self.entries.len() - 1;
        let mut at = Self::slot(key, mask);
        while self.entries[at] != 0 {
            at = (at + 1) & mask;
        }
        self.entries[at] = (key << 1) | u32::from(value);
        self.count += 1;
    }

    fn grow(&mut self) {
        let size = self.entries.len() * 2;
        let mask = size - 1;
        let old = std::mem::replace(&mut self.entries, vec![0; size]);
        for entry in old {
            if entry != 0 {
                let mut at = Self::slot(entry >> 1, mask);
                while self.entries[at] != 0 {
                    at = (at + 1) & mask;
                }
                self.entries[at] = entry;
            }
        }
    }
}

const MISS_SLOTS: usize = 64;

#[derive(Clone)]
pub(crate) struct Miss {
    word: [u16; LONGEST_WORD],
    len: usize,
    cost: usize,
}

impl Reader<'_> {
    fn each_part(
        &mut self,
        word: &[u16],
        hash: Hash,
        mode: SearchMode,
        take: &mut impl FnMut(Reading) -> bool,
    ) {
        let slot = self.misses.get_mut(hash.slot() & (MISS_SLOTS - 1));
        if let Some(miss) = &slot
            && &miss.word[..miss.len] == word
        {
            self.left = self.left.saturating_sub(miss.cost);
            return;
        }
        let before = self.left;
        let mut found = false;
        self.dictionary.each_mode(
            word,
            hash,
            &mut self.left,
            mode,
            &mut self.skipped_bound,
            &mut |reading| {
                found = true;
                take(reading)
            },
        );
        if let Some(miss) = slot
            && !found
            && self.left > 0
        {
            miss.word[..word.len()].copy_from_slice(word);
            miss.len = word.len();
            miss.cost = before - self.left;
        }
    }

    pub(crate) fn joins(&mut self, word: &[u16], capital: bool) -> bool {
        let dictionary = self.dictionary;
        let rules = &dictionary.rules;
        if !rules.joins()
            || (rules.opens_at_hyphen && word.last() == Some(&0x2D))
            || word.len() < rules.compound_least.saturating_mul(2)
            || word.len() > LONGEST_WORD
        {
            return false;
        }
        if self.exact_effort && self.misses.is_empty() {
            let empty = Miss {
                word: [0; LONGEST_WORD],
                len: 0,
                cost: 0,
            };
            self.misses.resize(MISS_SLOTS, empty);
        }
        self.checked.clear();
        if rules.compound != 0 || rules.compound_first != 0 || rules.compound_last != 0 {
            if self.joined_root(word, capital)
                && !self.is_replaceable(word, 0..word.len())
                && !self.is_mistyped(word, capital)
            {
                return true;
            }
        }
        for pattern in &rules.patterns {
            if !self.spend(1) {
                return false;
            }
            if self.follows(word, pattern, 0, 0, closure(pattern, 1)) {
                return true;
            }
        }
        false
    }

    fn is_mistyped(&mut self, word: &[u16], capital: bool) -> bool {
        if self.parts <= 2 || self.is_open || is_digit(word[0]) {
            return false;
        }
        self.most_parts = 2;
        let is_pair = self.joined_root(word, capital);
        self.most_parts = MOST_PARTS;
        if is_pair || self.is_tired() {
            return false;
        }
        let (nears, left) = nears_word(self.dictionary, word, self.left);
        self.left = left;
        nears
    }

    fn joined_root(&mut self, word: &[u16], capital: bool) -> bool {
        if !self.spend(1) {
            return false;
        }
        let rules = &self.dictionary.rules;
        let place = if self.is_open {
            Place::Opening
        } else {
            Place::First
        };
        let extra = usize::from(rules.simplifies_triple);
        let mut end = rules.compound_least;
        let limit = (word.len() + extra)
            .saturating_sub(rules.compound_least)
            .min(word.len());
        if end > limit {
            return false;
        }
        let hints = &self.dictionary.hints;
        if !self.exact_effort
            && !self.is_open
            && !hints.compound_suffix_inner
            && !hints.compound_prefix_first
            && !word.is_empty()
            && !hints.profile.has_compound_first(word[0])
        {
            for cut in end..=limit {
                let slice = &word[..cut];
                let sfx = rules.suffixes.suffix_effort_of(slice);
                let pfx = rules
                    .prefixes
                    .prefix_effort_of(slice, &rules.suffixes, hints.max_suffix_effort);
                self.skipped_bound = self
                    .skipped_bound
                    .saturating_add(1 + cut / 8)
                    .saturating_add(sfx)
                    .saturating_add(pfx);
            }
            return false;
        }
        let mut hash = Hash::of(&word[..end]);
        let mut first_parts: Vec<Part> = Vec::new();
        let mut state: Option<(PartCache, [Part; MOST_PARTS])> = None;
        loop {
            first_parts.clear();
            self.collect_parts(word, 0, end, hash, place, &mut |part| {
                first_parts.push(part);
                first_parts.len() >= 8
            });
            if !first_parts.is_empty() {
                let (known, earlier) = state
                    .get_or_insert_with(|| (PartCache::new(), [Part::default(); MOST_PARTS]));
                for &part in &first_parts {
                    earlier[0] = part;
                    if end < word.len() && self.joined(word, end, earlier, 1, capital, known) {
                        return true;
                    }
                    if rules.simplifies_triple
                        && end > 1
                        && word[end - 1] == word[end - 2]
                        && self.joined(word, end - 1, earlier, 1, capital, known)
                    {
                        return true;
                    }
                    if self.is_tired() {
                        return false;
                    }
                }
            }
            if self.is_tired() || end >= limit {
                return false;
            }
            hash.add(word[end]);
            end += 1;
        }
    }

    fn collect_parts(
        &mut self,
        word: &[u16],
        start: usize,
        end: usize,
        hash: Hash,
        place: Place,
        push: &mut impl FnMut(Part) -> bool,
    ) {
        let dictionary = self.dictionary;
        let rules = &dictionary.rules;
        let wanted = match place {
            Place::First | Place::Opening => rules.compound_first,
            Place::Middle => rules.compound_middle,
            _ => rules.compound_last,
        };
        let hints = &dictionary.hints;
        let (allow_suffix, allow_prefix) = if self.exact_effort || place == Place::Opening {
            (true, true)
        } else {
            match place {
                Place::First => (hints.compound_suffix_inner, hints.compound_prefix_first),
                Place::Middle => (hints.compound_suffix_inner, hints.compound_prefix_inner),
                Place::Last => (hints.compound_suffix_last, hints.compound_prefix_inner),
                Place::Alone | Place::Opening => (true, true),
            }
        };
        let mode = SearchMode {
            suffix: allow_suffix,
            prefix: allow_prefix,
            prefixed_suffix: allow_suffix,
        };
        self.each_part(&word[start..end], hash, mode, &mut |reading| {
            let set = dictionary.words.flags(reading.word);
            let is_plain = reading.prefix.is_none() && reading.suffix.is_none();
            let entry = Reading {
                word: reading.word,
                prefix: reading.prefix,
                suffix: reading.inner.or(reading.suffix),
                inner: None,
            };
            if dictionary.has(set, rules.forbidden)
                || dictionary.has(set, flags::HIDDEN)
                || !(dictionary.marks(entry, rules.compound)
                    || dictionary.marks(entry, wanted)
                    || (place == Place::Opening
                        && is_plain
                        && BEFORE_HYPHEN.iter().any(|&flag| dictionary.has(set, flag))))
                || !dictionary.fits(reading, place)
            {
                return false;
            }
            if matches!(place, Place::First | Place::Middle)
                && dictionary.has(set, rules.compound_forbid)
            {
                return false;
            }
            let edges = if let Some(suffix) = reading.suffix {
                rules.suffixes.affix(suffix).next
            } else if let Some(prefix) = reading.prefix {
                rules.prefixes.affix(prefix).next
            } else {
                0
            };
            let stem = if place == Place::Last {
                end
            } else if reading.prefix.is_some()
                || reading
                    .suffix
                    .is_some_and(|suffix| !rules.suffixes.stripped(suffix).is_empty())
            {
                start
            } else {
                end - reading
                    .suffix
                    .map_or(0, |suffix| rules.suffixes.added(suffix).len())
            };
            push(Part {
                start: start as u8,
                end: end as u8,
                stem: stem as u8,
                set,
                edges,
                is_plain,
                forces_capital: dictionary.marks(reading, rules.forces_capital),
                words: word_count(dictionary, reading),
                ending_syllables: if place == Place::Last {
                    ending_syllables(dictionary, reading)
                } else {
                    0
                },
            })
        });
    }

    fn parts(
        &mut self,
        word: &[u16],
        start: usize,
        end: usize,
        hash: Hash,
        place: Place,
        known: &mut PartCache,
    ) -> (usize, usize) {
        let place_id = match place {
            Place::Last => 2,
            Place::Middle => 1,
            _ => 0,
        };
        let key = ((start as u32) << 10) | ((end as u32) << 2) | place_id;
        if let Some(found) = known.get(key) {
            return found;
        }
        let base = known.item_count;
        self.collect_parts(word, start, end, hash, place, &mut |part| {
            known.push_item(part);
            known.item_count - base >= 8
        });
        let len = known.item_count - base;
        known.insert(key, base, len);
        (base, len)
    }

    fn joined(
        &mut self,
        word: &[u16],
        start: usize,
        earlier: &mut [Part; MOST_PARTS],
        count: usize,
        capital: bool,
        known: &mut PartCache,
    ) -> bool {
        if !self.spend(1) || count >= self.most_parts {
            return false;
        }
        let rules = &self.dictionary.rules;
        if count > 0 && word.len() - start >= rules.compound_least {
            let last = earlier[count - 1];
            let (base, len) = self.parts(
                word,
                start,
                word.len(),
                Hash::of(&word[start..]),
                Place::Last,
                known,
            );
            for offset in 0..len {
                let part = known.item(base + offset);
                if self.meets(word, last, part)
                    && (capital || !part.forces_capital)
                    && (self.is_open
                        || (self.allows(word, &earlier[..count], part)
                            && !self.splits_word(word, &earlier[..count], part)))
                {
                    self.parts = count + 1;
                    return true;
                }
            }
        }
        let place = if count == 0 {
            if self.is_open {
                Place::Opening
            } else {
                Place::First
            }
        } else {
            Place::Middle
        };
        let extra = usize::from(rules.simplifies_triple);
        let mut end = start + rules.compound_least;
        let limit = (word.len() + extra)
            .saturating_sub(rules.compound_least)
            .min(word.len());
        if end > limit {
            return false;
        }
        let mut hash = Hash::of(&word[start..end]);
        loop {
            let (base, len) = self.parts(word, start, end, hash, place, known);
            for offset in 0..len {
                let part = known.item(base + offset);
                if count > 0 && !self.meets(word, earlier[count - 1], part) {
                    continue;
                }
                earlier[count] = part;
                if end < word.len() && self.joined(word, end, earlier, count + 1, capital, known) {
                    return true;
                }
                if rules.simplifies_triple
                    && end - start > 1
                    && word[end - 1] == word[end - 2]
                    && self.joined(word, end - 1, earlier, count + 1, capital, known)
                {
                    return true;
                }
                if self.is_tired() {
                    return false;
                }
            }
            if self.is_tired() || end >= limit {
                return false;
            }
            hash.add(word[end]);
            end += 1;
        }
    }

    fn meets(&mut self, word: &[u16], first: Part, second: Part) -> bool {
        let rules = &self.dictionary.rules;
        let first_start = usize::from(first.start);
        let first_end = usize::from(first.end);
        let second_start = usize::from(second.start);
        let second_end = usize::from(second.end);
        let second_stem = usize::from(second.stem);
        let edge = word[first_end - 1];
        let next = word[second_start];
        if rules.forbids_repeated && word[first_start..first_end] == word[second_start..second_end]
        {
            return false;
        }
        if rules.forbids_capitals
            && edge != 0x2D
            && next != 0x2D
            && (rules.letters.is_upper(edge) || rules.letters.is_upper(next))
        {
            return false;
        }
        if rules.forbids_triple
            && second_start >= first_end
            && edge == next
            && ((first_end - 1 > first_start && word[first_end - 2] == edge)
                || (second_start + 1 < second_end && word[second_start + 1] == edge))
        {
            return false;
        }
        if second_stem > second_start && self.is_replaceable(word, first_start..second_stem) {
            return false;
        }
        if !self.spend(1 + rules.seams.len() / 16) {
            return false;
        }
        for seam in &rules.seams {
            if seam.is_joined {
                continue;
            }
            if !word[first_start..first_end].ends_with(&seam.end)
                || !word[second_start..second_end].starts_with(&seam.start)
            {
                continue;
            }
            if seam.is_plain_stem && !first.is_plain {
                continue;
            }
            if seam.end_flag != 0
                && !self.has(first.set, seam.end_flag)
                && !self.has(first.edges, seam.end_flag)
            {
                continue;
            }
            if seam.start_flag != 0
                && !self.has(second.set, seam.start_flag)
                && !self.has(second.edges, seam.start_flag)
            {
                continue;
            }
            return false;
        }
        true
    }

    fn allows(&self, word: &[u16], earlier: &[Part], last: Part) -> bool {
        let rules = &self.dictionary.rules;
        if rules.compound_words == 0 {
            return true;
        }
        let total = earlier
            .iter()
            .map(|part| usize::from(part.words))
            .sum::<usize>()
            + usize::from(last.words);
        if total <= rules.compound_words {
            return true;
        }
        rules.syllables > 0
            && syllables(rules, word) <= rules.syllables + usize::from(last.ending_syllables)
    }

    fn splits_word(&mut self, word: &[u16], earlier: &[Part], last: Part) -> bool {
        if self.dictionary.rules.syllables == 0 || earlier.len() <= 1 {
            return false;
        }
        let head = &word[..usize::from(last.start)];
        let tail = &word[usize::from(earlier[1].start)..];
        self.look_word(head, false).0 == Answer::Known
            || self.look_word(tail, false).0 == Answer::Known
    }

    fn is_replaceable(&mut self, word: &[u16], range: Range<usize>) -> bool {
        if !self.dictionary.rules.forbids_replaceable {
            return false;
        }
        if let Some(known) = self.checked.get(&range) {
            return known;
        }
        let answer = self.has_replacement(&word[range.clone()]);
        self.checked.insert(&range, answer);
        answer
    }

    fn has_replacement(&mut self, word: &[u16]) -> bool {
        let dictionary = self.dictionary;
        let matches = dictionary
            .rules
            .replacements
            .matches(word, |steps| self.spend(steps as usize));
        if matches.is_empty() {
            return false;
        }
        let mut buffer = [0u16; 192];
        let mut heap = Vec::new();
        for (entry, start) in matches {
            if entry.at_start || entry.at_end {
                continue;
            }
            if !self.spend(1) {
                return false;
            }
            let tail = &word[start + entry.from.len()..];
            let len = start + entry.to.len() + tail.len();
            let made: &[u16] = if len <= buffer.len() {
                buffer[..start].copy_from_slice(&word[..start]);
                buffer[start..start + entry.to.len()].copy_from_slice(&entry.to);
                buffer[start + entry.to.len()..len].copy_from_slice(tail);
                &buffer[..len]
            } else {
                heap.clear();
                heap.extend_from_slice(&word[..start]);
                heap.extend_from_slice(&entry.to);
                heap.extend_from_slice(tail);
                &heap
            };
            if self.look_word(made, false).0 == Answer::Known {
                return true;
            }
        }
        false
    }

    fn follows(
        &mut self,
        word: &[u16],
        pattern: &[Step],
        start: usize,
        part: usize,
        states: u64,
    ) -> bool {
        if !self.spend(4) || part >= MOST_PARTS {
            return false;
        }
        let dictionary = self.dictionary;
        let mut end = start + dictionary.rules.compound_least;
        if end > word.len() {
            return false;
        }
        let mut hash = Hash::of(&word[start..end]);
        loop {
            let is_last = end == word.len();
            let mut next = 0u64;
            let mode = SearchMode {
                suffix: true,
                prefix: true,
                prefixed_suffix: true,
            };
            self.each_part(&word[start..end], hash, mode, &mut |reading| {
                let set = dictionary.words.flags(reading.word);
                if reading.prefix.is_some()
                    || (reading.suffix.is_some() && !is_last)
                    || dictionary.has(set, dictionary.rules.forbidden)
                    || dictionary.has(set, flags::HIDDEN)
                {
                    return false;
                }
                let mut active = states;
                while active != 0 {
                    let state = active.trailing_zeros() as usize;
                    active &= active - 1;
                    if state < pattern.len() && dictionary.has(set, pattern[state].flag) {
                        let target = if pattern[state].repeats {
                            state
                        } else {
                            state + 1
                        };
                        next |= 1u64 << target;
                    }
                }
                false
            });
            if next != 0 {
                let next = closure(pattern, next);
                if is_last {
                    return start > 0 && next & (1u64 << pattern.len()) != 0;
                }
                if self.follows(word, pattern, end, part + 1, next) {
                    return true;
                }
            }
            if self.is_tired() || is_last {
                return false;
            }
            hash.add(word[end]);
            end += 1;
        }
    }
}

fn closure(pattern: &[Step], states: u64) -> u64 {
    let mut result = states;
    for (state, step) in pattern.iter().enumerate() {
        if result & (1u64 << state) != 0 && step.is_optional {
            result |= 1u64 << (state + 1);
        }
    }
    result
}

fn word_count(dictionary: &Dictionary, reading: Reading) -> u8 {
    let rules = &dictionary.rules;
    let is_long_prefix = rules.syllables > 0
        && reading
            .prefix
            .is_some_and(|prefix| syllables(rules, rules.prefixes.added(prefix)) > 1);
    let base = if dictionary.has(dictionary.words.flags(reading.word), rules.compound_root) {
        2
    } else {
        1
    };
    base + u8::from(is_long_prefix)
}

fn ending_syllables(dictionary: &Dictionary, reading: Reading) -> u8 {
    let rules = &dictionary.rules;
    let (true, Some(suffix)) = (rules.syllables > 0, reading.suffix) else {
        return 0;
    };
    let last = rules.suffixes.affix(suffix);
    let first_index = reading.inner.unwrap_or(suffix);
    let first = rules.suffixes.affix(first_index);
    let letters = rules.suffixes.added(first_index);
    let ends_in_i = first.next != flags::NONE
        && matches!(letters, [before @ .., 0x69] if !matches!(before.last(), Some(0x74 | 0x79)));
    let tail = if last.next == flags::NONE {
        syllables(rules, rules.suffixes.added(suffix)) as u8
    } else {
        0
    };
    tail + u8::from(ends_in_i)
}

fn syllables(rules: &Rules, letters: &[u16]) -> usize {
    letters
        .iter()
        .filter(|&&letter| rules.vowels.contains(letter))
        .count()
}
