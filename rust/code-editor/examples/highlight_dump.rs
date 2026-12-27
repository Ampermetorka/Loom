//! The Rust side of the highlighter comparison: reads the commands of `rust/tools/proof/code_highlight.py` and
//! prints what the Swift driver prints for them.
use loom_code_editor::{CodeHighlight, CodeRepaint, CodeToken, CodeTokenPages, LineOffsetIndex, NsRange, Syntax, classify};
use std::collections::HashSet;
use std::io::{BufRead, Write};

fn units_of(text: &str) -> Vec<u16> {
    if text == "-" {
        return Vec::new();
    }
    let bytes: Vec<u8> = (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect();
    String::from_utf8_lossy(&bytes).encode_utf16().collect()
}

fn list(tokens: &[CodeToken]) -> String {
    tokens.iter().map(|t| format!("{}:{}:{}", t.kind.name(), t.range.location, t.range.length)).collect::<Vec<_>>().join(" ")
}

fn dump(tokens: &[CodeToken]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for token in tokens {
        for byte in format!("{}:{}:{} ", token.kind.name(), token.range.location, token.range.length).bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{} {:x}", tokens.len(), hash)
}

fn main() {
    let verbose = std::env::args().any(|a| a == "--verbose");
    let mut units: Vec<u16> = Vec::new();
    let mut syntax = Syntax::Loom;
    let mut libraries: HashSet<String> = HashSet::new();
    let mut pages = CodeTokenPages::new(&[], Syntax::Plain, HashSet::new());
    let mut highlight = CodeHighlight::new();
    let mut lines = LineOffsetIndex::default();
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let parts: Vec<&str> = line.split(' ').collect();
        match parts[0] {
            "S" => {
                syntax = match parts[1] {
                    "loom" => Syntax::Loom,
                    "json" => Syntax::Json,
                    _ => Syntax::Plain,
                };
                libraries = if parts[2] == "-" { HashSet::new() } else { parts[2].split(',').map(String::from).collect() };
                units = units_of(parts[3]);
                pages = CodeTokenPages::new(&units, syntax, libraries.clone());
                highlight = CodeHighlight::new();
                lines = LineOffsetIndex::default();
                lines.rebuild(&units);
                let all = highlight.repaint_all(&units, syntax, &libraries);
                writeln!(out, "A {} {} {} | {}", all.range.location, all.range.length, dump(&all.tokens), dump(&pages.tokens())).unwrap();
                if verbose {
                    writeln!(out, "a {}", list(&all.tokens)).unwrap();
                }
            }
            "E" => {
                let per: usize = parts[1].parse().unwrap();
                let per_length: usize = parts[2].parse().unwrap();
                let inserted = units_of(parts[3]);
                let trail = |u: u16| (0xDC00..0xE000).contains(&u);
                let lead = |u: u16| (0xD800..0xDC00).contains(&u);
                let mut at = per * units.len() / 1000;
                if at > 0 && at < units.len() && trail(units[at]) && lead(units[at - 1]) {
                    at -= 1;
                }
                let mut end = units.len().min(at + per_length * units.len().min(400) / 1000);
                if end > at && end < units.len() && trail(units[end]) && lead(units[end - 1]) {
                    end -= 1;
                }
                let old = NsRange::new(at, end - at);
                let delta = inserted.len() as i64 - old.length as i64;
                units.splice(at..end, inserted.iter().copied());
                let change = pages.replace(old, inserted.len(), &units);
                writeln!(
                    out,
                    "C {} {} {} {}",
                    change.range.location,
                    change.range.length,
                    dump(&change.tokens),
                    change.replaced.as_ref().map_or("-".to_string(), |r| r.len().to_string())
                )
                .unwrap();
                highlight.note_edit(NsRange::new(at, inserted.len()), delta, syntax);
                let repaint: Option<CodeRepaint> = if syntax == Syntax::Json {
                    highlight.repaint_json_edit(&units, syntax, &mut lines)
                } else {
                    highlight.repaint_edit(&units, syntax, &libraries)
                };
                if let Some(repaint) = repaint {
                    writeln!(out, "R {} {} {}", repaint.range.location, repaint.range.length, dump(&repaint.tokens)).unwrap();
                } else {
                    let all = highlight.repaint_all(&units, syntax, &libraries);
                    lines.rebuild(&units);
                    writeln!(out, "F {} {} {}", all.range.location, all.range.length, dump(&all.tokens)).unwrap();
                }
                let whole = classify(&units, syntax, &libraries);
                writeln!(out, "W {} {} {}", dump(&pages.tokens()), dump(&whole), pages.length()).unwrap();
                if verbose {
                    writeln!(out, "w {}\nk {}", list(&pages.tokens()), list(&whole)).unwrap();
                }
            }
            _ => {}
        }
    }
}
