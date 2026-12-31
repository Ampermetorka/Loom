use crate::Run;
use crate::positions::length;

fn byte_at(text: &str, unit: usize) -> usize {
    let mut units = 0;
    for (byte, letter) in text.char_indices() {
        units += letter.len_utf16();
        if units > unit {
            return byte;
        }
    }
    text.len()
}

pub(crate) fn slice(runs: &[Run], from: usize, to: usize) -> Vec<Run> {
    let mut before = 0;
    let mut sliced = Vec::new();
    for run in runs {
        let start = before;
        before += loom_strings::utf16_count(&run.text);
        let (low, high) = (from.max(start), to.min(before));
        if low < high {
            let text = &run.text[byte_at(&run.text, low - start)..byte_at(&run.text, high - start)];
            sliced.push(Run { text: text.into(), number: run.number });
        }
    }
    sliced
}

pub(crate) fn join(runs: impl IntoIterator<Item = Run>) -> Vec<Run> {
    let mut joined: Vec<Run> = Vec::new();
    for run in runs.into_iter().filter(|run| !run.text.is_empty()) {
        match joined.last_mut() {
            Some(last) if last.number == run.number => last.text.push_str(&run.text),
            _ => joined.push(run),
        }
    }
    joined
}

pub(crate) fn replace(runs: &mut Vec<Run>, from: usize, to: usize, text: &str, number: u32) {
    let inserted = Run { text: text.into(), number };
    let tail = slice(runs, to, length(runs));
    *runs = join(slice(runs, 0, from).into_iter().chain([inserted]).chain(tail));
}

pub(crate) fn number_at(runs: &[Run], unit: usize) -> Option<u32> {
    slice(runs, unit, unit + 1).first().map(|run| run.number)
}

pub(crate) fn units(runs: &[Run]) -> Vec<u16> {
    runs.iter().flat_map(|run| run.text.encode_utf16()).collect()
}
