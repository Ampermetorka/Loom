//! The logic of the portable code editor: the buffer, the typing rules, the marks, the search matches and
//! the draft history. Every offset counts UTF-16 units, as the `NSRange` of the Swift editor does.
#![forbid(unsafe_code)]

mod buffer;
mod draft;
mod lines;
mod marks;
mod matches;
mod range;
mod scan;
mod text;
mod typing;

pub use buffer::{CodeBuffer, CodeChange, Move};
pub use draft::{Cursor, DraftError, DraftHistory, History, HistoryMove, Report, ReportVersion, Version, iso8601};
pub use lines::LineOffsetIndex;
pub use marks::{CodeDiagnosticMark, CodeDiagnosticMarks, CodeJsonCompletion, CodeLineChanges, Diagnostic};
pub use matches::CodeMatches;
pub use range::NsRange;
pub use scan::{imports, is_in_string};
pub use typing::{CodeEdit, CodeTyping, Syntax};
