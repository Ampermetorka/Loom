use crate::{
    dictionary::{Dictionary, LONGEST_WORD},
    flags::{PLAIN_FORBIDDEN, PLAIN_KNOWN},
    hash::Hash,
    letters::{Shape, is_digit},
    reader::{Answer, Reader, Reading, SmallList},
    rules::BreakPlace,
};

const MOST_BREAKS: usize = 24;
const DEEPEST_BREAK: usize = 8;

pub struct Checker<'a>(Reader<'a>);

impl<'a> Checker<'a> {
    pub fn new(dictionary: &'a Dictionary) -> Self {
        Self(Reader::fast(dictionary))
    }

    pub fn accepts(&mut self, word: &[u16]) -> bool {
        if self.0.accepts(word) {
            return true;
        }
        if self.0.skipped_bound >= self.0.left {
            return Reader::new(self.0.dictionary).accepts(word);
        }
        false
    }
}

impl Dictionary {
    pub fn checker(&self) -> Checker<'_> {
        Checker::new(self)
    }

    pub fn accepts(&self, word: &str) -> bool {
        let bytes = word.as_bytes();
        let rules = &self.rules;
        if bytes.len() <= 32 {
            if rules.input.is_empty() && rules.ignored.is_empty() {
                if !bytes.is_empty() && self.words.is_bytes() {
                    let mut hash = Hash::default();
                    let mut all_lower = true;
                    for &byte in bytes {
                        if !byte.is_ascii_lowercase() {
                            all_lower = false;
                            break;
                        }
                        hash.add(u16::from(byte));
                    }
                    if all_lower {
                        let mut steps = 0;
                        while let Some(plain) = self.words.next_bytes_direct(hash, &mut steps, bytes)
                        {
                            match self.flags.plain_state(self.words.flags(plain)) {
                                PLAIN_KNOWN => return true,
                                PLAIN_FORBIDDEN => return false,
                                _ => {}
                            }
                        }
                        let mut units = [0u16; 32];
                        for (dst, &byte) in units.iter_mut().zip(bytes) {
                            *dst = u16::from(byte);
                        }
                        let slice = &units[..bytes.len()];
                        let mut reader = Reader::fast(self);
                        if reader.accepts_lower_plain(slice, hash) {
                            return true;
                        }
                        if reader.skipped_bound >= reader.left {
                            return Reader::new(self).accepts(slice);
                        }
                        return false;
                    }
                }
                if bytes.is_ascii() {
                    let mut units = [0u16; 32];
                    for (dst, &byte) in units.iter_mut().zip(bytes) {
                        *dst = u16::from(byte);
                    }
                    let slice = &units[..bytes.len()];
                    let mut reader = Reader::fast(self);
                    if reader.accepts_clean(slice) {
                        return true;
                    }
                    if reader.skipped_bound >= reader.left {
                        return Reader::new(self).accepts(slice);
                    }
                    return false;
                }
            }
            let mut units = [0u16; 32];
            let len = encode_utf16(word, &mut units);
            let slice = &units[..len];
            let mut reader = Reader::fast(self);
            if reader.accepts(slice) {
                return true;
            }
            if reader.skipped_bound >= reader.left {
                return Reader::new(self).accepts(slice);
            }
            return false;
        }
        if word.is_ascii() {
            if word.len() > LONGEST_WORD {
                return true;
            }
            let mut units = [0u16; LONGEST_WORD];
            for (dst, &src) in units.iter_mut().zip(word.as_bytes()) {
                *dst = u16::from(src);
            }
            let slice = &units[..word.len()];
            let mut reader = Reader::fast(self);
            if reader.accepts(slice) {
                return true;
            }
            if reader.skipped_bound >= reader.left {
                return Reader::new(self).accepts(slice);
            }
            return false;
        }
        let mut units = [0u16; LONGEST_WORD];
        let mut len = 0;
        for unit in word.encode_utf16() {
            if len == LONGEST_WORD {
                return true;
            }
            units[len] = unit;
            len += 1;
        }
        let slice = &units[..len];
        let mut reader = Reader::fast(self);
        if reader.accepts(slice) {
            return true;
        }
        if reader.skipped_bound >= reader.left {
            return Reader::new(self).accepts(slice);
        }
        false
    }
}

#[inline(always)]
fn encode_utf16(word: &str, units: &mut [u16]) -> usize {
    if word.is_ascii() {
        for (dst, &src) in units.iter_mut().zip(word.as_bytes()) {
            *dst = u16::from(src);
        }
        return word.len();
    }
    let mut len = 0;
    for unit in word.encode_utf16() {
        units[len] = unit;
        len += 1;
    }
    len
}

impl Reader<'_> {
    pub(crate) fn accepts(&mut self, source: &[u16]) -> bool {
        self.rest();
        if source.len() > LONGEST_WORD {
            return true;
        }
        let rules = &self.dictionary.rules;
        if !rules.input.may_change(source) && rules.ignored.is_empty() {
            return self.accepts_clean(source);
        }
        let mut word = rules.input.apply(source);
        rules.ignore(&mut word);
        self.accepts_clean(&word)
    }

    fn accepts_lower_plain(&mut self, word: &[u16], hash: Hash) -> bool {
        if !self.spend(4 + word.len()) {
            return self.splits(word, 0) || self.is_tired();
        }
        match self.look(word, hash, false).0 {
            Answer::Known => true,
            Answer::Forbidden => false,
            Answer::Unknown => self.joins(word, false) || self.splits(word, 0) || self.is_tired(),
        }
    }

    fn accepts_clean(&mut self, word: &[u16]) -> bool {
        let dots = word
            .iter()
            .rev()
            .take_while(|&&letter| letter == 0x2E)
            .count();
        let bare = &word[..word.len() - dots];
        if bare.is_empty() || is_number(bare) {
            return true;
        }
        match self.verdict(bare, dots) {
            Answer::Known => true,
            Answer::Forbidden => false,
            Answer::Unknown => self.splits(bare, 0) || self.is_tired(),
        }
    }

    fn simple(&mut self, word: &[u16], dots: usize, capitals: bool) -> (Answer, Option<Reading>) {
        let hash = Hash::of(word);
        let found = self.look(word, hash, capitals);
        if found.0 != Answer::Unknown || dots == 0 {
            return found;
        }
        let mut dotted_hash = hash;
        dotted_hash.add(0x2E);
        if word.len() < LONGEST_WORD {
            let mut buffer = [0u16; LONGEST_WORD];
            buffer[..word.len()].copy_from_slice(word);
            buffer[word.len()] = 0x2E;
            self.look(&buffer[..word.len() + 1], dotted_hash, capitals)
        } else {
            let mut buffer = Vec::with_capacity(word.len() + 1);
            buffer.extend_from_slice(word);
            buffer.push(0x2E);
            self.look(&buffer, dotted_hash, capitals)
        }
    }

    fn simple_buf(
        &mut self,
        buffer: &mut SmallList<u16, 40>,
        dots: usize,
        capitals: bool,
    ) -> (Answer, Option<Reading>) {
        let hash = Hash::of(buffer.as_slice());
        let found = self.look(buffer.as_slice(), hash, capitals);
        if found.0 != Answer::Unknown || dots == 0 {
            return found;
        }
        let mut dotted_hash = hash;
        dotted_hash.add(0x2E);
        buffer.push(0x2E);
        let found = self.look(buffer.as_slice(), dotted_hash, capitals);
        buffer.pop();
        found
    }

    fn verdict(&mut self, word: &[u16], dots: usize) -> Answer {
        if !self.spend(4 + word.len()) {
            return Answer::Unknown;
        }
        let letters = self.dictionary.rules.letters;
        let shape = letters.shape(word);
        match shape {
            Shape::Lower | Shape::Mixed | Shape::MixedTitle => {
                let (answer, _) = self.simple(word, dots, false);
                if answer != Answer::Unknown {
                    return answer;
                }
                if self.joins(word, shape == Shape::MixedTitle) {
                    Answer::Known
                } else {
                    Answer::Unknown
                }
            }
            Shape::Title | Shape::Upper => {
                let is_upper = shape == Shape::Upper;
                let (answer, _) = self.simple(word, dots, is_upper);
                if answer != Answer::Unknown {
                    return answer;
                }
                if self.joins(word, true) {
                    return Answer::Known;
                }
                let mut low = SmallList::<u16, 40>::new();
                if is_upper
                    && word.contains(&0x3A3)
                    && let Ok(text) = String::from_utf16(word)
                {
                    for letter in text.to_lowercase().encode_utf16() {
                        low.push(letter);
                    }
                } else {
                    for &letter in word {
                        low.push(letters.lower(letter));
                    }
                }
                if is_upper {
                    let answer = self.after_apostrophe(&mut low);
                    if answer != Answer::Unknown {
                        return answer;
                    }
                    if self.dictionary.rules.checks_sharps && self.sharpened(low.as_slice()) {
                        return Answer::Known;
                    }
                }
                let low_has_sharp = low.as_slice().contains(&0xDF);
                if is_upper {
                    let first_low = low.as_slice()[0];
                    low.as_mut_slice()[0] = letters.upper(first_low);
                    let (answer, reading) = self.simple_buf(&mut low, dots, true);
                    if answer == Answer::Forbidden {
                        return Answer::Forbidden;
                    }
                    if answer == Answer::Known
                        && (!self.keeps_case(reading)
                            || (self.dictionary.rules.checks_sharps && !low_has_sharp))
                    {
                        return Answer::Known;
                    }
                    if self.joins(low.as_slice(), true) {
                        return Answer::Known;
                    }
                    low.as_mut_slice()[0] = first_low;
                }
                let (answer, reading) = self.simple_buf(&mut low, dots, false);
                if answer == Answer::Forbidden {
                    return Answer::Forbidden;
                }
                if answer == Answer::Known {
                    if !self.keeps_case(reading) {
                        return Answer::Known;
                    }
                    return if self.dictionary.rules.checks_sharps
                        && low_has_sharp
                        && !(is_upper && word.contains(&0xDF))
                    {
                        Answer::Known
                    } else {
                        Answer::Unknown
                    };
                }
                if self.joins(low.as_slice(), true) {
                    Answer::Known
                } else {
                    Answer::Unknown
                }
            }
        }
    }

    fn after_apostrophe(&mut self, low: &mut SmallList<u16, 40>) -> Answer {
        let Some(at) = low
            .as_slice()
            .iter()
            .position(|&letter| letter == 0x27 || letter == 0x2019)
        else {
            return Answer::Unknown;
        };
        if at == 0 || at + 1 >= low.len() {
            return Answer::Unknown;
        }
        let letters = self.dictionary.rules.letters;
        let first_low = low.as_slice()[0];
        let after_low = low.as_slice()[at + 1];
        low.as_mut_slice()[at + 1] = letters.upper(after_low);
        let found = self.look_word(low.as_slice(), true).0;
        if found != Answer::Unknown {
            low.as_mut_slice()[at + 1] = after_low;
            return found;
        }
        low.as_mut_slice()[0] = letters.upper(first_low);
        let found = self.look_word(low.as_slice(), true).0;
        low.as_mut_slice()[0] = first_low;
        low.as_mut_slice()[at + 1] = after_low;
        found
    }

    fn sharpened(&mut self, low: &[u16]) -> bool {
        let mut pairs = [0usize; 5];
        let mut pair_count = 0;
        for at in 0..low.len().saturating_sub(1) {
            if low[at] == 0x73 && low[at + 1] == 0x73 {
                pairs[pair_count] = at;
                pair_count += 1;
                if pair_count == 5 {
                    break;
                }
            }
        }
        if pair_count == 0 {
            return false;
        }
        let letters = self.dictionary.rules.letters;
        let mut made = SmallList::<u16, 40>::new();
        for mask in 1usize..(1usize << pair_count) {
            made.clear();
            let mut at = 0;
            let mut pair_index = 0;
            while at < low.len() {
                while pair_index < pair_count && pairs[pair_index] < at {
                    pair_index += 1;
                }
                if pair_index < pair_count
                    && pairs[pair_index] == at
                    && (mask & (1usize << pair_index)) != 0
                {
                    made.push(0xDF);
                    at += 2;
                } else {
                    made.push(low[at]);
                    at += 1;
                }
            }
            if made.len() + mask.count_ones() as usize != low.len() {
                continue;
            }
            if self.look_word(made.as_slice(), false).0 == Answer::Known
                || self.joins(made.as_slice(), true)
            {
                return true;
            }
            if !made.is_empty() {
                made.as_mut_slice()[0] = letters.upper(made.as_slice()[0]);
                if self.look_word(made.as_slice(), false).0 == Answer::Known
                    || self.joins(made.as_slice(), true)
                {
                    return true;
                }
            }
        }
        false
    }

    fn splits(&mut self, word: &[u16], depth: usize) -> bool {
        let dictionary = self.dictionary;
        let breaks = &dictionary.rules.breaks;
        if breaks.is_empty()
            || depth >= DEEPEST_BREAK
            || !self.spend(16 + breaks.len() * word.len() / 4)
        {
            return false;
        }
        for rule in breaks {
            if rule.letters.len() >= word.len() {
                continue;
            }
            if rule.place == BreakPlace::Start
                && word.starts_with(&rule.letters)
                && self.whole(&word[rule.letters.len()..], depth)
            {
                return true;
            }
            if rule.place == BreakPlace::End
                && word.ends_with(&rule.letters)
                && self.whole(&word[..word.len() - rule.letters.len()], depth)
            {
                return true;
            }
        }
        let has_middle = breaks.iter().any(|rule| {
            rule.place == BreakPlace::Middle
                && !rule.letters.is_empty()
                && word.len() > rule.letters.len() + 1
                && (1..word.len() - rule.letters.len())
                    .any(|at| word[at..].starts_with(&rule.letters))
        });
        if !has_middle {
            return false;
        }
        self.split_middle(word)
    }

    fn split_middle(&mut self, word: &[u16]) -> bool {
        let dictionary = self.dictionary;
        let mut cuts = SmallList::<(u32, u32), 32>::new();
        for rule in &dictionary.rules.breaks {
            if rule.place != BreakPlace::Middle
                || rule.letters.is_empty()
                || word.len() <= rule.letters.len() + 1
            {
                continue;
            }
            for at in 1..word.len() - rule.letters.len() {
                if word[at..].starts_with(&rule.letters) {
                    cuts.push((at as u32, (at + rule.letters.len()) as u32));
                }
            }
        }
        cuts.as_mut_slice().sort_by_key(|&(start, _)| start);
        cuts.truncate(MOST_BREAKS);
        let mut starts = [0usize; 1 + MOST_BREAKS];
        let mut starts_len = 1;
        for &(end, next) in cuts.as_slice() {
            let (end, next) = (end as usize, next as usize);
            let opens = dictionary.rules.opens_at_hyphen && &word[end..next] == [0x2D];
            let mut matched = false;
            for &start in &starts[..starts_len] {
                if start < end
                    && (self.is_right(&word[start..end], opens)
                        || (opens && self.is_right(&word[start..next], false)))
                {
                    matched = true;
                    break;
                }
            }
            if matched {
                starts[starts_len] = next;
                starts_len += 1;
            }
            if self.is_tired() {
                return false;
            }
        }
        for &start in &starts[1..starts_len] {
            if start < word.len() && self.is_right(&word[start..], false) {
                return true;
            }
        }
        false
    }

    fn is_right(&mut self, part: &[u16], opens: bool) -> bool {
        self.is_open = opens;
        let right = self.verdict(part, 0) == Answer::Known || is_number(part);
        self.is_open = false;
        right
    }

    fn whole(&mut self, word: &[u16], depth: usize) -> bool {
        !word.is_empty() && (self.verdict(word, 0) == Answer::Known || self.splits(word, depth + 1))
    }
}

fn is_number(word: &[u16]) -> bool {
    let mut digits = false;
    let mut joiner = true;
    for (index, &letter) in word.iter().enumerate() {
        if is_digit(letter) {
            digits = true;
            joiner = false;
        } else if matches!(letter, 0x2E | 0x2C | 0x2D) && (!joiner || (letter == 0x2D && index == 0))
        {
            joiner = true;
        } else {
            return false;
        }
    }
    digits && !joiner
}

#[cfg(test)]
mod tests {
    use crate::{
        dictionary::Dictionary,
        hash::Hash,
        reader::{Answer, EFFORT, Reader},
    };

    #[test]
    fn repeated_endings_exhaust_reader_effort() {
        let rules = (0..6_000)
            .map(|i| format!("SFX A 0 a/AB [a{i}]"))
            .collect::<Vec<_>>()
            .join("\n");
        let more = (0..6_000)
            .map(|i| format!("SFX B 0 a/BA [a{i}]"))
            .collect::<Vec<_>>()
            .join("\n");
        let pairs = (0..4_000)
            .map(|i| format!("REP a {i}a"))
            .collect::<Vec<_>>()
            .join("\n");
        let affixes = format!(
            "SET UTF-8\nTRY ab\nCHECKCOMPOUNDREP\nCOMPOUNDFLAG C\nCOMPOUNDMIN 1\n\
             REP 4000\n{pairs}\nSFX A Y 6000\n{rules}\nSFX B Y 6000\n{more}\n"
        );
        let dict = Dictionary::read(affixes.as_bytes(), b"3\na/ABC\naa/ABC\naab/BC\n")
            .expect("valid dictionary");
        let mut reader = Reader::new(&dict);
        let mut word = vec![b'a' as u16; 60];
        word.push(0x78);
        assert!(reader.accepts(&word));
        assert!(reader.is_tired());
        assert_eq!(reader.left, 0);
    }

    #[test]
    fn missing_intermediate_stem_still_allows_two_suffixes() {
        let rules = b"SET UTF-8\nSFX A Y 1\nSFX A 0 x/B .\nSFX B Y 1\nSFX B 0 s .\n";
        let words = format!("4096\nroot/A\n{}", "pad\n".repeat(4095));
        let dictionary = Dictionary::read(rules, words.as_bytes()).unwrap();
        let middle: Vec<_> = "rootx".encode_utf16().collect();
        assert!(!dictionary.words.might_contain(Hash::of(&middle)));
        assert!(dictionary.accepts("rootx"));
        assert!(dictionary.accepts("rootxs"));
    }

    #[test]
    fn only_complete_compound_misses_are_reused_at_the_original_cost() {
        let dictionary = Dictionary::read(
            b"SET UTF-8\nCOMPOUNDMIN 3\nCOMPOUNDFLAG C\n",
            b"2\ncat/C\nhat/C\n",
        )
        .unwrap();
        let mut reader = Reader::new(&dictionary);
        let miss: Vec<_> = "ahghat".encode_utf16().collect();
        let hit: Vec<_> = "cathat".encode_utf16().collect();
        for _ in 0..2 {
            reader.rest();
            assert!(!reader.joins(&miss, false));
            assert_eq!(reader.left, EFFORT - 2);
        }
        let mask = reader.misses.len() - 1;
        assert_eq!(
            Hash::of(&hit[..3]).slot() & mask,
            Hash::of(&miss[..3]).slot() & mask
        );
        reader.left = 2;
        assert!(!reader.joins(&hit, false));
        for _ in 0..2 {
            reader.rest();
            assert!(reader.joins(&hit, false));
        }
        let mut fast = Reader::fast(&dictionary);
        assert!(fast.joins(&hit, false));
        assert!(fast.misses.is_empty());
    }

    #[test]
    fn broken_utf16_and_exact_effort_counts() {
        let dict = Dictionary::read(
            b"SET UTF-8\nSFX S Y 1\nSFX S 0 s .\nFORBIDDENWORD F\n",
            b"3\ncat/S\ndog\nno/F\n",
        )
        .expect("valid dictionary");
        let mut reader = Reader::new(&dict);
        let broken = [0xD800, 0x61, 0xDFFF];
        assert!(!reader.accepts(&broken));
        assert!(!reader.is_tired());

        let cat: Vec<u16> = "cat".encode_utf16().collect();
        assert!(reader.accepts(&cat));
        assert_eq!(reader.left, EFFORT - (4 + 3) - (1 + 3 / 8));

        let cats: Vec<u16> = "cats".encode_utf16().collect();
        assert!(reader.accepts(&cats));
        assert_eq!(
            reader.left,
            EFFORT - (4 + 4) - (1 + 4 / 8) - (2 + 4 / 8) - 1
        );

        reader.rest();
        let (answer, reading) = reader.look(&cat, Hash::of(&cat), false);
        assert!(answer == Answer::Known);
        let reading = reading.expect("reading");
        assert!(reader.has(reader.stem(reading), b'S' as u16));

        let no: Vec<u16> = "no".encode_utf16().collect();
        reader.rest();
        assert!(reader.look(&no, Hash::of(&no), false).0 == Answer::Forbidden);

        let compound = Dictionary::read(
            b"SET UTF-8\nCOMPOUNDMIN 3\nCOMPOUNDFLAG c\n",
            b"2\nwork/c\nhome/c\n",
        )
        .expect("valid dictionary");
        let mut reader = Reader::new(&compound);
        let hw: Vec<u16> = "homework".encode_utf16().collect();
        assert!(reader.accepts(&hw));
        let expected_left = EFFORT
            - (4 + 8)
            - (1 + 8 / 8)
            - 1
            - (1 + 3 / 8)
            - (1 + 4 / 8)
            - 1
            - (1 + 4 / 8)
            - 1;
        assert_eq!(reader.left, expected_left);
    }
}
