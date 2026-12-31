use crate::{characters::grapheme_extend, combining_class, decompose, search_data::{special, width}};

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
        let mut first = None;
        decompose(c, foundation_class(c), |v, _| {
            first.get_or_insert(v);
        });
        let base = first.filter(|&v| v < 0x510).and_then(char::from_u32).unwrap_or(c);
        if let Some(value) = special(base) {
            cluster.extend(value.chars());
        } else {
            cluster.extend(base.to_lowercase());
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
