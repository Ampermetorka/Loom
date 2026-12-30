#![forbid(unsafe_code)]

mod affixes;
mod check;
mod compounds;
mod conversion;
mod correction;
mod dictionary;
mod encoding;
mod field;
mod flags;
mod hash;
mod learned;
mod letters;
mod listed;
mod reader;
mod rules;
mod similarity;
mod sources;
mod speller;
mod stems;
mod suggestions;
mod system;
mod tables;
mod text;
mod typing;
mod words;

pub use check::Checker;
pub use correction::{choice, choice_utf16, may_change, may_change_utf16};
pub use dictionary::Dictionary;
pub use field::{Edited, FieldSpelling};
pub use learned::{keep_word, learned_words};
pub use listed::{Listed, WordList};
pub use sources::{Surroundings, choose, dictionaries, read_dictionary};
pub use speller::{Check, Report, Speller, Turn, Work, report};
pub use system::{Answer, Languages, News, Questions, Queue, SystemChecker};
pub use text::{Finished, Script, Word, finished, in_turn, surroundings, typed_at, widened, words};
pub use typing::{QuoteMarks, Substitution, dashes, quotes};
