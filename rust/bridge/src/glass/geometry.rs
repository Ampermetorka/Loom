use super::{Step, Words};

fn input(words: &[u64]) -> Words<'_> {
    Words { words, pixels: &[] }
}

pub(super) fn path(reader: &mut Words<'_>) -> Option<Vec<Step>> {
    reader.list(2_000_000, Words::step)
}
