use std::cell::RefCell;

pub fn clusters(source: &str) -> Vec<(u32, u32)> {
    boundaries(source, false)
}

pub(crate) fn source_columns(source: &str) -> Vec<(u32, u32)> {
    boundaries(source, true)
}

#[derive(Default)]
struct Joining {
    previous: Option<char>,
    regional: usize,
}

impl Joining {
    fn joins(&mut self, c: char, length: usize, split_delimiters: bool) -> bool {
        let joins = match self.previous {
            Some('"' | ')') if split_delimiters => false,
            Some('\r') => c == '\n' && length == 1,
            Some(p) if is_control(p) => false,
            Some('\u{200D}') => !is_control(c),
            Some(_) => extends(c) || (is_regional(c) && self.regional % 2 == 1),
            None => false,
        };
        if !joins {
            self.regional = 0;
        }
        if is_regional(c) {
            self.regional += 1;
        }
        self.previous = Some(c);
        joins
    }
}

fn boundaries(source: &str, split_delimiters: bool) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::with_capacity(source.len());
    let mut joining = Joining::default();
    for (start, c) in source.char_indices() {
        let end = (start + c.len_utf8()) as u32;
        let length = out.last().map_or(0, |(s, e)| (e - s) as usize);
        if joining.joins(c, length, split_delimiters) {
            out.last_mut().unwrap().1 = end;
        } else {
            out.push((start as u32, end));
        }
    }
    out
}

pub(crate) fn first_column(source: &str) -> &str {
    let mut joining = Joining::default();
    for (at, c) in source.char_indices() {
        if !joining.joins(c, at, true) && at > 0 {
            return &source[..at];
        }
    }
    source
}

fn is_control(c: char) -> bool {
    c < ' ' || ('\u{7F}'..='\u{9F}').contains(&c)
}

fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

pub(crate) fn extends(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x05C7
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8
        | 0x06EA..=0x06ED | 0x0900..=0x0903 | 0x093A..=0x093C | 0x093E..=0x094F | 0x0951..=0x0957 | 0x0962..=0x0963
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200C..=0x200D
        | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F
        | 0xE0100..=0xE01EF)
}

pub fn is_mark(c: char) -> bool {
    extends(c)
}

pub fn simple(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii() && b != b'\r')
}

pub fn count(text: &str) -> usize {
    if simple(text) { text.len() } else { clusters(text).len() }
}

pub(crate) fn holds(text: &str, part: &str) -> bool {
    const SHORT: usize = 64;
    if text.len() > SHORT {
        return text.contains(part);
    }
    let (text, part) = (text.as_bytes(), part.as_bytes());
    let Some((&first, rest)) = part.split_first() else { return true };
    let mut from = 0;
    while let Some(p) = text[from..].iter().position(|&b| b == first) {
        from += p + 1;
        match text.get(from..from + rest.len()) {
            Some(next) if next == rest => return true,
            Some(_) => {}
            None => return false,
        }
    }
    false
}

pub(crate) fn scratch<R>(build: impl FnOnce(&mut String) -> R) -> R {
    thread_local! {
        static SCRATCH: RefCell<String> = const { RefCell::new(String::new()) };
    }
    SCRATCH.with(|cell| match cell.try_borrow_mut() {
        Ok(mut text) => {
            text.clear();
            build(&mut text)
        }
        Err(_) => build(&mut String::new()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(source: &str) -> Vec<&str> {
        clusters(source).into_iter().map(|(s, e)| &source[s as usize..e as usize]).collect()
    }

    #[test]
    fn columns_found_one_by_one_match_the_table() {
        const CHARS: [char; 16] = [
            'a',
            '"',
            ')',
            '\r',
            '\n',
            '\0',
            '\u{85}',
            '\u{301}',
            '\u{200d}',
            '\u{1f469}',
            '\u{1f3fb}',
            '\u{1f1e6}',
            '\u{1f1e7}',
            '\u{fe0f}',
            '\u{e9}',
            ' ',
        ];
        let mut state = 1u64;
        let mut next = |limit: usize| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 33) as usize % limit
        };
        for _ in 0..20_000 {
            let source: String = (0..next(12)).map(|_| CHARS[next(CHARS.len())]).collect();
            let mut found = Vec::new();
            let mut at = 0;
            while at < source.len() {
                let end = at + first_column(&source[at..]).len();
                found.push((at as u32, end as u32));
                at = end;
            }
            assert_eq!(found, source_columns(&source), "{source:?}");
        }
    }

    #[test]
    fn holds_finds_what_contains_finds() {
        let texts = ["", "a", "aab", "abcabd", "chen 12", "e\u{301}é", "ééé", &"ab".repeat(40), &"é".repeat(30)];
        let parts = ["", "a", "b", "ab", "abd", "aab", "n 1", "12", "é", "\u{301}é", "éé", "bab", "ba", "c"];
        for text in texts {
            for part in parts {
                assert_eq!(holds(text, part), text.contains(part), "{text:?} {part:?}");
            }
            for end in (0..=text.len()).filter(|&e| text.is_char_boundary(e)) {
                assert!(holds(text, &text[..end]) && holds(text, &text[end..]));
            }
        }
    }

    #[test]
    fn joins_marks_line_ends_and_flags() {
        assert_eq!(split("e\u{301}x"), ["e\u{301}", "x"]);
        assert_eq!(split("a\r\nb\r\r\n"), ["a", "\r\n", "b", "\r", "\r\n"]);
        assert_eq!(split("\n\u{301}"), ["\n", "\u{301}"]);
        assert_eq!(split("🇮🇹🇫🇷"), ["🇮🇹", "🇫🇷"]);
        assert_eq!(split("👩\u{200D}💻!"), ["👩\u{200D}💻", "!"]);
    }
}

pub fn utf16_column(line: &str, column: u32) -> usize {
    let before = source_columns(line).into_iter().take(column.saturating_sub(1) as usize);
    before.map(|(start, end)| line[start as usize..end as usize].encode_utf16().count()).sum()
}

pub(crate) fn is_letter(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphabetic)
}

pub(crate) fn is_number(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_numeric)
}

pub(crate) fn is_whitespace(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_whitespace)
}
