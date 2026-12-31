use crate::{INDEXES, VALUES, characters::grapheme_extend, combining_class, decompose, search_data::{special, width}};

const fn base_index(scalar: u32) -> Option<usize> {
    match scalar {
        0..0x500 => Some(scalar as usize),
        0x1e00..0x2300 => Some(0x500 + (scalar - 0x1e00) as usize),
        _ => None,
    }
}

static BASES: [u16; 0xa00] = {
    let mut bases = [0; 0xa00];
    let mut i = 0;
    while i < INDEXES.len() {
        let [a, b, c, d, low, high, _] = INDEXES[i];
        let first = u32::from_le_bytes(VALUES[u16::from_le_bytes([low, high]) as usize]);
        if first < 0x510 {
            let index = base_index(u32::from_le_bytes([a, b, c, d])).expect("extend the search base ranges");
            bases[index] = first as u16;
        }
        i += 1;
    }
    bases
};

fn search_base(c: char) -> char {
    match base_index(c as u32).map(|i| BASES[i]) {
        None | Some(0) => c,
        Some(base) => char::from_u32(u32::from(base)).unwrap(),
    }
}

// The Foundation fold tables are Unicode 15.1; ignore combining classes
// assigned only in Unicode 16 or 17, without altering shared canonical tables.
fn foundation_class(c: char) -> u8 {
    if matches!(c as u32, 0x897 | 0x1acf..=0x1add | 0x1ae0..=0x1aeb |
        0x10d69..=0x10d6d | 0x10efa..=0x10efb | 0x113ce..=0x113d0 |
        0x1612f | 0x1e5ee..=0x1e5ef | 0x1e6e3 | 0x1e6e6 | 0x1e6ee..=0x1e6ef | 0x1e6f5) {
        0
    } else {
        combining_class(c)
    }
}

// CoreFoundation CFStringFold with nil locale and case, width and diacritic insensitivity.
pub fn search_fold(input: &str) -> String {
    if input.is_ascii() {
        return input.to_ascii_lowercase();
    }
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut cluster = Vec::new();
    while let Some(raw) = chars.next() {
        if raw == '\0' {
            output.push(raw);
            continue;
        }
        let c = width(raw);
        let base = search_base(c);
        if base.is_ascii() {
            output.push(base.to_ascii_lowercase());
            while chars.next_if(|&v| !v.is_ascii() && grapheme_extend(v)).is_some() {}
            continue;
        }
        if let Some(value) = special(base) {
            cluster.extend(value.chars());
        } else {
            let mut lower = base.to_lowercase();
            let first = lower.next().unwrap();
            if first < '\u{510}' && lower.len() == 0 {
                output.push(first);
                while chars.next_if(|&v| grapheme_extend(v)).is_some() {}
                continue;
            }
            cluster.push(first);
            cluster.extend(lower);
        }
        let mut unchanged = cluster.as_slice() == [raw] && raw == c && base == c;
        let keep = cluster.last().is_some_and(|&v| v >= '\u{510}');
        while let Some(mark) = chars.next_if(|&v| grapheme_extend(v)) {
            // For an unchanged non-Latin base CF checks the first mark before collecting the rest.
            if keep && (!unchanged || mark >= '\u{510}') {
                decompose(mark, foundation_class(mark), |v, _| cluster.extend(char::from_u32(v)));
            }
            unchanged = false;
        }
        if cluster.len() > 1 {
            let start = cluster.iter().rposition(|&v| !grapheme_extend(v)).unwrap_or(0);
            cluster[start..].sort_by_key(|&v| foundation_class(v));
        }
        output.extend(cluster.drain(..));
    }
    output
}

pub fn search_words(text: &str) -> Vec<String> {
    if text.is_ascii() {
        return text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
    }
    let folded = search_fold(text);
    let mut words = Vec::new();
    let mut start = 0;
    let mut offset = 0;
    for g in crate::characters(&folded) {
        if !g.starts_with(crate::search_data::word_start) {
            if start < offset {
                words.push(folded[start..offset].to_owned());
            }
            start = offset + g.len();
        }
        offset += g.len();
    }
    if start < offset {
        words.push(folded[start..].to_owned());
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_bases_match_the_first_canonical_scalar_below_the_cutoff() {
        for &[a, b, c, d, ..] in INDEXES {
            let c = char::from_u32(u32::from_le_bytes([a, b, c, d])).unwrap();
            let mut first = None;
            decompose(c, foundation_class(c), |v, _| {
                first.get_or_insert(v);
            });
            let expected = first.filter(|&v| v < 0x510).and_then(char::from_u32).unwrap_or(c);
            assert_eq!(search_base(c), expected, "{c:?}");
        }
        assert_eq!(search_fold("Й\u{301} ᾈ Ḟ ≠ 각"), "и α f = 각");
    }

    #[test]
    fn ascii_words_and_mixed_names_follow_the_same_search_rules() {
        assert_eq!(search_words("@Dev_Team-42\r\nRust"), ["dev", "team", "42", "rust"]);
        assert!(search_words(" \r\n._#\0").is_empty());
        assert_eq!(search_words("Андрей Pe\u{301}trov Ａ\u{301}ＢＣ"), ["андреи", "petrov", "abc"]);
        assert_eq!(search_fold("Z\u{301}\u{308}É\0\u{301}A"), "ze\0\u{301}a");
        assert_eq!(search_fold("A\u{fe0f}\u{20e3}中\u{301}"), "a中");
    }

    #[test]
    fn foundation_search_does_not_apply_general_compatibility_decomposition() {
        assert_eq!(search_fold("ẞ ① ㍿ ﬁ Σςσ İ ı"), "ss ① ㍿ fi σσσ i ı");
        assert_eq!(search_words("ÉMILE (Zoë) ﾃｽﾄ ＡＢＣ"), ["emile", "zoe", "テスト", "abc"]);
        assert_eq!(search_words("㍿ #team_news-2026"), ["team", "news", "2026"]);
    }

    #[test]
    fn foundation_preserves_order_around_new_unicode_marks() {
        let text = "\u{2460}\u{a8e7}\u{1612f}\u{afc}\u{1bf2}";
        assert_eq!(search_fold(text), text);
        assert_eq!(search_words(text), [text]);
        assert_eq!(search_fold("ẞ\u{10d6a}\u{e01e2}\u{111bb}\u{11f36}a"),
            "ss\u{10d6a}\u{e01e2}\u{111bb}\u{11f36}a");
    }

    #[test]
    fn marks_depend_on_the_base_and_the_position_in_the_cluster() {
        assert_eq!(search_fold("e\u{301} АНДРЕЙ Ёлкин"), "e андреи елкин");
        assert_eq!(search_fold("हिन्दी ก้ カ\u{3099} ｶﾞ"), "हिन्दी ก้ カ\u{3099} カﾞ");
        assert_eq!(search_fold("א\u{362} इ\u{1dd5}\u{20d8}"), "א इ\u{20d8}\u{1dd5}");
    }
}
