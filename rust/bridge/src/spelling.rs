#![forbid(unsafe_code)]

use crate::{DONE, LoomBridgeAnswer, REFUSED_ANSWER, bytes, find, keep};
use loom_spelling::{Dictionary, QuoteMarks, Script, Speller, Surroundings, SystemChecker, Turn};
use std::{sync::Arc, thread};

pub fn open_speller(system: Option<Arc<dyn SystemChecker>>) -> u64 {
    keep(|_| 0, || Some(Speller::new(Surroundings::current(), system))).id
}

pub(crate) fn open(affixes: Option<&[u8]>, words: Option<&[u8]>) -> LoomBridgeAnswer {
    keep(|_| 0, || {
        let mut lines = words?.split(|&byte| byte == b'\n').map(String::from_utf8_lossy);
        let script = lines.find_map(|line| line.encode_utf16().find_map(Script::of))?;
        Some(Speller::of(script, Dictionary::read(affixes?, words?)?))
    })
}

pub(crate) fn check(speller: u64, text: Option<&[u16]>, turn: &Turn, waits: bool) -> LoomBridgeAnswer {
    numbers(|| {
        let text = text.filter(|text| u32::try_from(text.len()).is_ok())?;
        let speller = find::<Speller>(speller)?;
        let found = if waits {
            let (found, faults) = speller.settled(text, turn);
            tell(faults);
            found
        } else {
            speller.check(text, turn)
        };
        let typed = found.typed.map_or([u32::MAX; 2], |typed| [typed.start as u32, typed.end as u32]);
        let mut out = vec![found.revision as u32, found.is_waiting.into(), found.checked.start as u32, found.checked.end as u32, typed[0], typed[1]];
        out.extend(found.misspellings.iter().flat_map(|range| [range.start as u32, range.end as u32]));
        Some(out)
    })
}

pub(crate) fn spelling_word(speller: u64, text: Option<&[u16]>, limit: usize, accepts: bool, keeps: bool) -> LoomBridgeAnswer {
    if accepts {
        numbers(|| {
            let (speller, text) = (find::<Speller>(speller)?, text?);
            let work = if keeps { speller.learn_word(text) } else { speller.ignore(text) };
            tell(work.faults);
            if work.jobs > 0 {
                thread::spawn(move || tell(speller.finish()));
            }
            Some(vec![work.revision as u32])
        })
    } else {
        numbers(|| {
            let (speller, text) = (find::<Speller>(speller)?, text?);
            let (found, meant) = speller.corrections(text, limit);
            let lines = [meant.unwrap_or_default()].into_iter().chain(found);
            Some(lines.flat_map(|line| line.into_iter().chain([0x0A])).map(u32::from).collect())
        })
    }
}

fn tell(faults: Vec<String>) {
    for fault in faults {
        eprintln!("LoomDesktop: {fault}");
    }
}

fn numbers(work: impl FnOnce() -> Option<Vec<u32>>) -> LoomBridgeAnswer {
    bytes(|| Some(work()?.into_iter().flat_map(u32::to_le_bytes).collect()))
}

pub(crate) fn substitutions(letters: Option<&[u16]>, shift: usize, quotes: bool, dashes: bool, marks: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes_or_empty(|| {
        let letters = letters.filter(|letters| u32::try_from(letters.len()).is_ok())?;
        let table = quote_marks(marks?)?;
        let marks = |script: Option<Script>| {
            let code = script.map_or(0, |script| script as u16 + 1);
            table.iter().find(|entry| entry.0 == code).or(table.first()).map_or(PLAIN_MARKS, |entry| entry.1)
        };
        let mut found = if quotes { loom_spelling::quotes(letters, marks) } else { Vec::new() };
        if dashes {
            found.extend(loom_spelling::dashes(letters));
        }
        let mut out = Vec::new();
        for change in found.iter().filter(|change| change.location >= shift) {
            let head = [change.is_dash.into(), change.location as u32, change.length as u32, change.replacement.len() as u32];
            let units = change.replacement.iter().map(|&unit| u32::from(unit));
            out.extend(head.into_iter().chain(units).flat_map(u32::to_le_bytes));
        }
        Some(out)
    })
}

const PLAIN_MARKS: QuoteMarks<'static> = QuoteMarks { open: &[0x201C], close: &[0x201D], inner_open: &[0x2018], inner_close: &[0x2019] };

fn quote_marks(mut data: &[u16]) -> Option<Vec<(u16, QuoteMarks<'_>)>> {
    let mut table = Vec::new();
    while let Some((&code, rest)) = data.split_first() {
        data = rest;
        let mut next = || {
            let (&count, rest) = data.split_first()?;
            let (mark, rest) = rest.split_at_checked(count.into())?;
            data = rest;
            Some(mark)
        };
        table.push((code, QuoteMarks { open: next()?, close: next()?, inner_open: next()?, inner_close: next()? }));
    }
    Some(table)
}

fn bytes_or_empty(work: impl FnOnce() -> Option<Vec<u8>>) -> LoomBridgeAnswer {
    let Some(data) = work() else {
        return REFUSED_ANSWER;
    };
    if data.is_empty() {
        return LoomBridgeAnswer {
            id: 0,
            length: 0,
            state: DONE,
            reason: 0,
        };
    }
    bytes(|| Some(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FAILED, REFUSED, free};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn take(answer: LoomBridgeAnswer) -> Vec<u32> {
        assert_eq!(answer.state, DONE);
        let kept = find::<Vec<u8>>(answer.id).unwrap();
        assert!(free(answer.id));
        kept.chunks_exact(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect()
    }

    fn lines(answer: LoomBridgeAnswer) -> String {
        take(answer).into_iter().map(|unit| char::from_u32(unit).unwrap()).collect()
    }

    #[test]
    fn a_speller_loads_checks_suggests_and_accepts() {
        let opened = open(Some(b"SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n"), Some(b"3\nhello\nworld/S\nthe\n"));
        let (speller, text) = (opened.id, units("hello worlds wrold world-wrold \u{43F}\u{440}\u{438}\u{432}\u{435}\u{442}"));
        let none = u32::MAX;
        let whole = |waits| take(check(speller, Some(&text), &Turn::whole(&text), waits));
        assert_eq!(whole(false), [0, 1, 0, 37, none, none]);
        assert_eq!(whole(false), [0, 0, 0, 37, none, none]);
        assert_eq!(whole(true), [1, 0, 0, 37, none, none, 13, 18, 25, 30]);
        assert_eq!(whole(false), whole(true));
        let typing = Turn { caret: 14, ..Turn::whole(&text) };
        assert_eq!(take(check(speller, Some(&text), &typing, false)), [1, 0, 0, 37, 13, 18, 25, 30]);
        for (word, found) in [("wrold", "world\nworld\n"), ("Wrold", "\nWorld\n"), ("One, Wrold ", "\nWorld\n"), ("One. Wrold ", "World\nWorld\n"), ("a wrold, ", "world\nworld\n"), ("the :wrold: ", "\n"), ("the @wrold ", "\n"), ("", "\n")] {
            assert_eq!(lines(spelling_word(speller, Some(&units(word)), 1, false, false)), found, "{word}");
        }
        assert_eq!(take(spelling_word(speller, Some(&units("wrold")), 0, true, false)), [2]);
        assert_eq!(take(spelling_word(speller, Some(&units("wrold")), 0, true, true)), [3]);
        assert_eq!(whole(false)[6..], [19, 30]);
        assert!(free(speller));
        for answer in [spelling_word(speller, Some(&text), 0, true, true), spelling_word(speller, Some(&text), 1, false, false), check(speller, Some(&text), &Turn::whole(&text), true)] {
            assert_eq!(answer.state, REFUSED);
        }
        assert_ne!(opened.state, FAILED);
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        for (affixes, words) in [(None, Some(&b"1\nhello\n"[..])), (Some(&b"SET UTF-8\n"[..]), None), (Some(b"SET KLINGON\n"), Some(b"1\nhello\n")), (Some(b""), Some(b"1\n12\n"))] {
            assert_eq!(open(affixes, words).state, REFUSED);
        }
        let mut largest = vec![b' '; Dictionary::LARGEST_WORD_FILE];
        largest[..7].copy_from_slice(b"1\nhello");
        let opened = open(Some(b"SET UTF-8\n"), Some(&largest));
        assert!(opened.state == DONE && free(opened.id));
        largest.push(b' ');
        assert_eq!(open(Some(b"SET UTF-8\n"), Some(&largest)).state, REFUSED);
    }
}
