use super::{Step, Words};

pub(super) fn path(reader: &mut Words<'_>) -> Option<Vec<Step>> {
    reader.list(2_000_000, Words::step)
}
