//! The document of the block editor and the places in it. Every position counts UTF-16 units over the
//! whole document, as `nodeStart`, `textStart` and `textLength` of the Swift editor do.
#![forbid(unsafe_code)]

mod model;
mod positions;

pub use model::{
    Alignment, Attribute, Block, BlockId, ButtonAlignment, Cell, Color, Direction, Document, Group, GroupKind, Kind,
    List, Marker, Media, MediaKind, Paragraph, ParagraphFormat, Row, Run, Style, Table, VerticalAlignment,
};
pub use positions::{Field, Region, length};
