#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes, find, keep};
use loom_text_tools::{MarkdownSearch, Template, each_run, marks, parse_marked_text, single_bold};
use std::ops::Range;
use std::sync::Mutex;

fn text(input: &[u8]) -> Option<&str> {
    u32::try_from(input.len()).ok()?;
    str::from_utf8(input).ok()
}

struct Output<'a>(&'a mut [u8]);

impl Output<'_> {
    fn number(&mut self, value: usize) {
        self.put(&(value as u32).to_le_bytes());
    }

    fn range(&mut self, range: Range<usize>) {
        self.number(range.start);
        self.number(range.len());
    }

    fn string(&mut self, text: &str) {
        self.number(text.len());
        self.put(text.as_bytes());
    }

    fn put(&mut self, bytes: &[u8]) {
        let (place, rest) = std::mem::take(&mut self.0).split_at_mut(bytes.len());
        place.copy_from_slice(bytes);
        self.0 = rest;
    }
}

fn search(options: u64) -> MarkdownSearch {
    if options & 2 != 0 {
        MarkdownSearch::Unicode17
    } else if options & 4 != 0 {
        MarkdownSearch::Unicode15
    } else {
        MarkdownSearch::Unicode16
    }
}

fn inline_ascii_bold(input: &[u8]) -> Option<[&[u8]; 3]> {
    fn plain(bytes: &[u8]) -> (&[u8], &[u8]) {
        let n = bytes
            .iter()
            .position(|&b| matches!(b, b'*' | b'[' | 128..))
            .unwrap_or(bytes.len());
        bytes.split_at(n)
    }

    let (prefix, rest) = plain(input);
    let (body, rest) = plain(rest.strip_prefix(b"**")?);
    let suffix = rest.strip_prefix(b"**")?;
    (!body.is_empty() && plain(suffix).1.is_empty()).then_some([prefix, body, suffix])
}

pub(crate) fn parse(options: u64, input: &[u8], output: &mut [u8]) -> bool {
    let Some(text) = text(input) else {
        return false;
    };
    let bold = options & 1 != 0;
    let search = search(options);
    if let Some((body, units)) = single_bold(text, bold, search) {
        if output.len() < 20 + body.len() {
            return false;
        }
        let mut out = Output(output);
        out.string(body);
        out.number(1);
        out.range(0..units);
        out.number(0);
        return true;
    }
    if bold
        && (6..=15).contains(&input.len())
        && let Some([prefix, body, suffix]) = inline_ascii_bold(input)
    {
        let count = input.len() - 4;
        if output.len() < 20 + count {
            return false;
        }
        let mut out = Output(output);
        out.number(count);
        out.put(prefix);
        out.put(body);
        out.put(suffix);
        out.number(1);
        out.range(prefix.len()..prefix.len() + body.len());
        out.number(0);
        return true;
    }
    let parsed = parse_marked_text(text, bold, search);
    if output.len()
        < 12 + parsed.text.len()
            + 8 * parsed.bold.len()
            + 12 * parsed.links.len()
            + parsed
                .links
                .iter()
                .map(|link| link.target.len())
                .sum::<usize>()
    {
        return false;
    }
    let mut out = Output(output);
    out.string(&parsed.text);
    out.number(parsed.bold.len());
    for range in parsed.bold {
        out.range(range);
    }
    out.number(parsed.links.len());
    for link in parsed.links {
        out.range(link.range);
        out.string(&link.target);
    }
    true
}

pub(crate) fn runs(keep_brackets: u64, input: &[u8], output: &mut [u8]) -> bool {
    let Some(text) = text(input) else {
        return false;
    };
    if output.len() < 3 * text.len() + 6 {
        return false;
    }
    let mut out = Output(output);
    each_run(text, keep_brackets != 0, |text, target| {
        out.put(&[if target.is_some() { 2 } else { 1 }]);
        out.string(text);
        if let Some(target) = target {
            out.string(target);
        }
    });
    out.put(&[0]);
    true
}

pub(crate) fn links(text: &[u16], code: &[usize], output: &mut [u8]) -> bool {
    let (pairs, rest) = code.as_chunks::<2>();
    if !rest.is_empty() || u32::try_from(text.len()).is_err() {
        return false;
    }
    let mut ranges = Vec::with_capacity(pairs.len());
    let mut from = 0;
    for &[start, end] in pairs {
        if start < from || start > end || end > text.len() {
            return false;
        }
        ranges.push(start..end);
        from = end;
    }
    let marks = marks(text, &ranges);
    if output.len() < 4 + 20 * marks.len() {
        return false;
    }
    let mut out = Output(output);
    out.number(marks.len());
    for mark in marks {
        out.number(mark.open);
        out.number(mark.close);
        out.range(mark.target);
        out.number(mark.end);
    }
    true
}

pub(crate) fn template(options: u64, input: &[u8]) -> LoomBridgeAnswer {
    keep(
        |_| 0,
        || {
            Some(Mutex::new(Template::with_search(
                text(input)?,
                search(options),
            )))
        },
    )
}

pub(crate) fn insert(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    bytes(|| {
        let template = find::<Mutex<Template>>(id)?;
        Some(template.lock().ok()?.insert(text(input)?).into_bytes())
    })
}

pub(crate) fn substitute(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    bytes(|| {
        let template = find::<Mutex<Template>>(id)?;
        Some(template.lock().ok()?.substituted(text(input)?).into_bytes())
    })
}

pub(crate) fn plain_runs(
    id: u64,
    input: Option<&[u8]>,
    marked: bool,
    emphasize: bool,
) -> LoomBridgeAnswer {
    bytes(|| {
        let template = find::<Mutex<Template>>(id)?;
        let runs = template
            .lock()
            .ok()?
            .runs_with_markers(text(input?)?, marked, emphasize);
        let capacity = runs.iter().map(|(text, _)| text.len() + 5).sum();
        let mut out = Vec::with_capacity(capacity);
        for (text, bold) in runs {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
            out.push(u8::from(bold));
        }
        Some(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DONE, REFUSED, free};

    #[test]
    fn parse_matches_parse_marked_and_keeps_short_output_untouched() {
        let cases = [
            "**bold text**",
            "**текст😀東京**",
            "****",
            "*****",
            "**a** **b**",
            "**abc[foo](bar)xyz**",
            "**",
            "a **b** c",
            "",
            "a **bold** word",
            "a **bold** words",
            "**bold** suffix",
            "prefix **bold**",
            "*a **b** c",
            "a ***b** c",
            "a **** c",
            "a **b*** c",
            "a **b** c*",
            "a **b** c **d**",
            "[a **b** c](d)",
            "a **[b](x)** c",
            "a **b** [c](d)",
            "😀 **b** c",
            "a **😀** c",
            "a **b**\u{301}c",
            "[a](b)",
            "**a*b**",
            "**[a](b)**",
            "**\u{301}a**",
            "**\u{903}**",
            "**\u{903}\u{600}**",
            "**\u{1acf}a**",
            "**\u{1171e}a**",
        ];
        for text in cases {
            for options in [0, 1, 2, 3, 4, 5] {
                let expected =
                    loom_text_tools::parse_marked(text, options & 1 != 0, search(options));
                let mut want = Vec::new();
                want.extend((expected.text.len() as u32).to_le_bytes());
                want.extend_from_slice(expected.text.as_bytes());
                want.extend((expected.bold.len() as u32).to_le_bytes());
                for range in expected.bold {
                    want.extend((range.start as u32).to_le_bytes());
                    want.extend((range.len() as u32).to_le_bytes());
                }
                want.extend((expected.links.len() as u32).to_le_bytes());
                for link in expected.links {
                    want.extend((link.range.start as u32).to_le_bytes());
                    want.extend((link.range.len() as u32).to_le_bytes());
                    want.extend((link.target.len() as u32).to_le_bytes());
                    want.extend_from_slice(link.target.as_bytes());
                }
                let mut short = vec![0xAA; want.len() - 1];
                assert!(!parse(options, text.as_bytes(), &mut short), "{text:?}");
                assert!(short.iter().all(|&byte| byte == 0xAA), "{text:?}");
                let mut exact = vec![0xAA; want.len()];
                assert!(parse(options, text.as_bytes(), &mut exact), "{text:?}");
                assert_eq!(exact, want, "{text:?}");
            }
        }
    }

    #[test]
    fn refuses_invalid_text_and_code_ranges() {
        assert!(!parse(1, &[0xff], &mut [0; 16]));
        for code in [&[0][..], &[0, 2], &[1, 0], &[0, 1, 0, 1]] {
            assert!(!links(&[0], code, &mut [0; 4]));
        }
    }

    #[test]
    fn a_template_lives_until_swift_releases_it() {
        let handle = template(0, b"7F");
        let marker = insert(handle.id, b"**x**");
        assert_eq!(marker.state, DONE);
        let text = find::<Vec<u8>>(marker.id).unwrap();
        let value = substitute(handle.id, &text);
        assert_eq!(find::<Vec<u8>>(value.id).unwrap().as_slice(), b"**x**");
        assert!(free(marker.id) && free(value.id) && free(handle.id));
        assert_eq!(insert(handle.id, b"x").state, REFUSED);
    }
}
