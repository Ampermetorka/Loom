use crate::{
    Builtin, Record, Shape, Value,
    vm::{COLLECTION_LIMIT, STRING_LIMIT, string},
};

pub(super) fn entries(value: &Value) -> Value {
    let Value::Record(record) = value else { return value.clone() };
    let shape = Shape::of_sorted(vec!["key".into(), "value".into()]);
    Value::list(
        record
            .iter()
            .map(|(k, v)| Value::Record(Record::new(shape.clone(), vec![Value::String(k.clone()), v.clone()])))
            .collect(),
    )
}

pub(super) fn percent(text: &str, part: &Value) -> Value {
    let part = if part.is_null() { Some("path") } else { part.as_str() };
    part.and_then(|part| loom_strings::percent_encoded(text, part))
        .map_or(Value::Null, |text| string(text.into_owned()))
}

pub(super) fn capitalize(text: &str) -> Value {
    string(loom_strings::capitalized(text).into_owned())
}

fn words(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut characters = loom_strings::characters(text);
    let mut end = 0;
    std::iter::from_fn(move || {
        let mut start = end;
        for character in characters.by_ref() {
            let is_space = character.starts_with(char::is_whitespace);
            let word = start..end;
            end += character.len();
            if is_space {
                start = end;
                if !word.is_empty() {
                    return Some(word);
                }
            }
        }
        (start < end).then_some(start..end)
    })
}

pub(super) fn trimmed(text: &str) -> &str {
    let tail = text.trim_start();
    if !crate::text::surely_splits(text, text.len() - tail.len()) {
        return trimmed_words(text);
    }
    let candidate = tail.trim_end();
    let mut clean_end = crate::text::surely_splits(tail, candidate.len());
    for (at, c) in candidate.char_indices().rev() {
        if c.is_whitespace() {
            clean_end = false;
        } else if crate::text::surely_splits(candidate, at) {
            if clean_end {
                return candidate;
            }
            return &tail[..at + trimmed_words(&tail[at..]).len()];
        }
    }
    ""
}

fn trimmed_words(text: &str) -> &str {
    let mut words = words(text);
    let Some(first) = words.next() else { return "" };
    let end = words.last().map_or(first.end, |last| last.end);
    &text[first.start..end]
}

fn split(text: &str) -> Value {
    let words: Vec<_> = words(text).take(COLLECTION_LIMIT + 1).map(|word| Value::string(&text[word])).collect();
    if words.len() > COLLECTION_LIMIT { Value::Null } else { Value::list(words) }
}

fn needs_selector(c: char) -> bool {
    matches!(
            c as u32,
    0x23 | 0x2a | 0x30..=0x39 | 0xa9 | 0xae | 0x203c
                | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x2199 | 0x21a9..=0x21aa | 0x2328
                | 0x23cf | 0x23ed..=0x23ef | 0x23f1..=0x23f2 | 0x23f8..=0x23fa | 0x24c2 | 0x25aa..=0x25ab
                | 0x25b6 | 0x25c0 | 0x25fb..=0x25fc | 0x2600..=0x2604 | 0x260e | 0x2611
                | 0x2618 | 0x261d | 0x2620 | 0x2622..=0x2623 | 0x2626 | 0x262a
                | 0x262e..=0x262f | 0x2638..=0x263a | 0x2640 | 0x2642 | 0x265f..=0x2660 | 0x2663
                | 0x2665..=0x2666 | 0x2668 | 0x267b | 0x267e | 0x2692 | 0x2694..=0x2697
                | 0x2699 | 0x269b..=0x269c | 0x26a0 | 0x26a7 | 0x26b0..=0x26b1 | 0x26c8
                | 0x26cf | 0x26d1 | 0x26d3 | 0x26e9 | 0x26f0..=0x26f1 | 0x26f4
                | 0x26f7..=0x26f9 | 0x2702 | 0x2708..=0x2709 | 0x270c..=0x270d | 0x270f | 0x2712
                | 0x2714 | 0x2716 | 0x271d | 0x2721 | 0x2733..=0x2734 | 0x2744
                | 0x2747 | 0x2763..=0x2764 | 0x27a1 | 0x2934..=0x2935 | 0x2b05..=0x2b07 | 0x3030
                | 0x303d | 0x3297 | 0x3299 | 0x1f170..=0x1f171 | 0x1f17e..=0x1f17f | 0x1f202
                | 0x1f237 | 0x1f321 | 0x1f324..=0x1f32c | 0x1f336 | 0x1f37d | 0x1f396..=0x1f397
                | 0x1f399..=0x1f39b | 0x1f39e..=0x1f39f | 0x1f3cb..=0x1f3ce | 0x1f3d4..=0x1f3df | 0x1f3f3 | 0x1f3f5
                | 0x1f3f7 | 0x1f43f | 0x1f441 | 0x1f4fd | 0x1f549..=0x1f54a | 0x1f56f..=0x1f570
                | 0x1f573..=0x1f579 | 0x1f587 | 0x1f58a..=0x1f58d | 0x1f590 | 0x1f5a5 | 0x1f5a8
                | 0x1f5b1..=0x1f5b2 | 0x1f5bc | 0x1f5c2..=0x1f5c4 | 0x1f5d1..=0x1f5d3 | 0x1f5dc..=0x1f5de | 0x1f5e1
                | 0x1f5e3 | 0x1f5e8 | 0x1f5ef | 0x1f5f3 | 0x1f5fa | 0x1f6cb
                | 0x1f6cd..=0x1f6cf | 0x1f6e0..=0x1f6e5 | 0x1f6e9 | 0x1f6f0 | 0x1f6f3
        )
}

fn tone(c: char) -> bool {
    matches!(c, '\u{1f3fb}'..='\u{1f3ff}')
}

pub(super) fn unicode(op: Builtin, first: &Value, second: &Value) -> Value {
    let Some(text) = first.as_str().filter(|s| s.len() <= STRING_LIMIT) else { return Value::Null };
    let mut result = String::new();
    match op {
        Builtin::SplitWhitespace => return split(text),
        Builtin::EmojiStripSkinTone => {
            if !text.chars().any(|c| c == '\u{fe0f}' || tone(c)) {
                return first.clone();
            }
            result.extend(text.chars().filter(|&c| c != '\u{fe0f}' && !tone(c)));
        }
        Builtin::EmojiWithSkinTone => {
            let Some(modifier) = second.as_str() else { return Value::Null };
            let joins = text.matches('\u{200d}').count();
            if modifier.len() > (STRING_LIMIT - text.len()) / joins.max(1) {
                return Value::Null;
            }
            result.reserve(text.len() + joins.max(1) * modifier.len());
            for ch in text.chars() {
                if ch == '\u{200d}' {
                    result.push_str(modifier)
                }
                result.push(ch);
            }
            if joins == 0 {
                result.push_str(modifier)
            }
        }
        Builtin::EmojiNormalize => {
            let mut insert = false;
            for ch in text.chars() {
                if insert
                    && !tone(ch)
                    && !matches!(ch as u32,0x180b..=0x180d | 0x180f | 0xfe00..=0xfe0f | 0xe0100..=0xe01ef)
                {
                    result.push('\u{fe0f}');
                }
                result.push(ch);
                if result.len() > STRING_LIMIT {
                    return Value::Null;
                }
                insert = needs_selector(ch);
            }
            if insert {
                result.push('\u{fe0f}')
            }
        }
        _ => return Value::Null,
    }
    string(result)
}

#[cfg(test)]
mod tests {
    #[test]
    fn trim_respects_whole_whitespace_graphemes_at_the_edges() {
        for (text, expected) in [
            ("\u{3000}\r\n", ""),
            (" \u{301}alpha", "alpha"),
            ("alpha \u{301}", "alpha"),
            ("  весна \u{301} \u{301}  ", "весна"),
            (" 👩‍💻 ", "👩‍💻"),
            (" \u{301}alpha \u{301} beta \u{301}", "alpha \u{301} beta"),
            ("  text \u{600} ", "text \u{600} "),
            (" \u{600} \u{301} ", "\u{600} \u{301}"),
            ("\r\nfirst\r\nsecond\r\n", "first\r\nsecond"),
            ("  words with spaces  ", "words with spaces"),
        ] {
            assert_eq!(super::trimmed(text), expected, "{text:?}");
        }
    }
}
