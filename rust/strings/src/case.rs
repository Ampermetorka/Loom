use std::borrow::Cow;

const CASED: &[[u8; 4]] = include_bytes!("../unicode/cased.bin").as_chunks().0;
const CASED_DARWIN: &[[u8; 4]] = include_bytes!("../unicode/cased-darwin.bin").as_chunks().0;

fn contains(bounds: &[[u8; 4]], c: char) -> bool {
    bounds.partition_point(|&edge| u32::from_le_bytes(edge) <= u32::from(c)) % 2 == 1
}

fn swift_cased_for<const INCLUDE_DARWIN_CASES: bool>(c: char) -> bool {
    c.is_ascii() || contains(CASED, c) || (INCLUDE_DARWIN_CASES && contains(CASED_DARWIN, c))
}

pub fn swift_cased(c: char) -> bool {
    swift_cased_for::<{ cfg!(target_vendor = "apple") }>(c)
}

pub fn has_no_case(c: char) -> bool {
    matches!(c, '\0'..='\u{7f}' | '\u{600}'..='\u{109f}' | '\u{2e80}'..='\u{a63f}' | '\u{1f000}'..)
}

fn ascii_case<const UPPER: bool>(text: &str) -> Cow<'_, str> {
    let changes = |byte: &u8| {
        if UPPER { byte.is_ascii_lowercase() } else { byte.is_ascii_uppercase() }
    };
    let (chunks, tail) = text.as_bytes().as_chunks::<16>();
    if chunks.iter().any(|chunk| chunk.iter().fold(false, |found, b| found | changes(b))) || tail.iter().any(changes) {
        Cow::Owned(if UPPER { text.to_ascii_uppercase() } else { text.to_ascii_lowercase() })
    } else {
        Cow::Borrowed(text)
    }
}

fn change_case_for<const UPPER: bool, const INCLUDE_DARWIN_CASES: bool>(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return ascii_case::<UPPER>(text);
    }
    let bytes = text.as_bytes();
    let mut result = std::string::String::new();
    let mut has_ascii = false;
    let (mut copied, mut at) = (0, 0);
    while let Some(&byte) = bytes.get(at) {
        if byte < 0x80 {
            has_ascii = true;
            let word = bytes[at..].first_chunk().map_or(!0, |word| u64::from_le_bytes(*word));
            at += ((word & 0x8080_8080_8080_8080).trailing_zeros() / 8).max(1) as usize;
            continue;
        }
        let start = at;
        let Some(c) = text[start..].chars().next() else {
            break;
        };
        at += c.len_utf8();
        let changed = match c {
            c if has_no_case(c) => continue,
            '\u{430}'..='\u{45f}' if !UPPER => continue,
            '\u{400}'..='\u{42f}' if UPPER => continue,
            '\u{410}'..='\u{42f}' => char::from_u32(c as u32 + 32),
            '\u{430}'..='\u{44f}' => char::from_u32(c as u32 - 32),
            _ => None,
        };
        let mut letters = [changed, None, None];
        if changed.is_none() {
            let (mut upper, mut lower) = (c.to_uppercase(), c.to_lowercase());
            letters = std::array::from_fn(|_| if UPPER { upper.next() } else { lower.next() });
            if letters == [Some(c), None, None] || !swift_cased_for::<INCLUDE_DARWIN_CASES>(c) {
                continue;
            }
        }
        if copied == 0 {
            result.reserve(text.len());
        }
        result.push_str(&text[copied..start]);
        if let [Some(letter), None, None] = letters {
            result.push(letter);
        } else {
            result.extend(letters.into_iter().flatten());
        }
        copied = at;
    }
    if copied == 0 {
        return if has_ascii { ascii_case::<UPPER>(text) } else { Cow::Borrowed(text) };
    }
    result.push_str(&text[copied..]);
    if has_ascii {
        if UPPER {
            result.make_ascii_uppercase();
        } else {
            result.make_ascii_lowercase();
        }
    }
    Cow::Owned(result)
}

pub fn change_case<const UPPER: bool>(text: &str) -> Cow<'_, str> {
    change_case_for::<UPPER, { cfg!(target_vendor = "apple") }>(text)
}

pub fn compiler_case<const UPPER: bool>(text: &str) -> String {
    if text.is_ascii() {
        return if UPPER { text.to_ascii_uppercase() } else { text.to_ascii_lowercase() };
    }
    change_case_for::<UPPER, true>(text).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_conversion_preserves_unchanged_borrows_and_converts_around_expansions() {
        for n in [0, 1, 15, 16, 17, 31, 32, 33] {
            let prefix = "x".repeat(n);
            for tail in ["", "東京", "я", "🌿"] {
                let text = format!("{prefix}{tail}");
                assert!(matches!(change_case::<false>(&text), Cow::Borrowed(_)));
                assert_eq!(change_case::<false>(&format!("{text}Z")), format!("{text}z"));
            }
        }
        assert!(matches!(change_case::<true>("OK ДА!"), Cow::Borrowed(_)));
        assert_eq!(change_case::<true>("aßbяc"), "ASSBЯC");
        assert_eq!(change_case::<false>("AİBЯC"), "ai\u{307}bяc");
        assert_eq!(change_case::<true>("字a字"), "字A字");
    }

    #[test]
    fn platform_modes_and_compiler_constants_remain_distinct_where_required() {
        assert_eq!(change_case_for::<true, false>("꟏"), "꟏");
        assert_eq!(change_case_for::<true, true>("꟏"), "꟎");
        assert_eq!(change_case_for::<false, false>("꟎"), "꟎");
        assert_eq!(change_case_for::<false, true>("꟎"), "꟏");
        assert_eq!(compiler_case::<true>("꟏ ɷ"), "꟎ ɷ");
        assert_eq!(compiler_case::<false>("꟎ ꟝"), "꟏ ꟝");
        assert_eq!(compiler_case::<true>("ɷ 𝽁"), "ɷ 𝽁");
        assert_eq!(compiler_case::<false>("꟝ 𝽀"), "꟝ 𝽀");
    }
}
