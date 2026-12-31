#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attribute {
    pub number: u32,
    pub indivisible: bool,
    pub code: bool,
    pub link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub attribute: Attribute,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Auto,
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub direction: Direction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: BlockId,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Paragraph(Paragraph),
    Table(Table),
    Code { language: Option<String>, runs: Vec<Run> },
    PullQuote { runs: Vec<Run>, author: Vec<Run> },
    Quote { children: Vec<Block>, collapsed: bool },
    Details { title: Vec<Run>, children: Vec<Block>, expanded: bool },
    Buttons { buttons: Vec<u32>, alignment: ButtonAlignment },
    Media(Media),
    Group(Group),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    #[default]
    Body,
    Caption,
    PullQuote,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    Natural,
    Left,
    Center,
    Right,
    Justified,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParagraphFormat {
    pub alignment: Alignment,
    pub first_line_indent: f64,
    pub head_indent: f64,
    pub spacing_before: f64,
    pub spacing_after: f64,
    pub line_height: f64,
}

impl Default for ParagraphFormat {
    fn default() -> Self {
        Self {
            alignment: Alignment::Natural,
            first_line_indent: 0.,
            head_indent: 0.,
            spacing_before: 0.,
            spacing_after: 0.,
            line_height: 1.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Ordered,
    Checklist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    pub marker: Marker,
    pub level: u32,
    pub checked: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    pub style: Style,
    pub format: ParagraphFormat,
    pub list: Option<List>,
    pub runs: Vec<Run>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAlignment {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub id: BlockId,
    pub blocks: Vec<Block>,
    pub background: Option<Color>,
    pub alignment: Alignment,
    pub vertical_alignment: VerticalAlignment,
    pub header: bool,
    pub column_span: u32,
    pub row_span: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: BlockId,
    pub height: Option<f64>,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub column_widths: Vec<f64>,
    pub rows: Vec<Row>,
    pub compact: bool,
    pub bordered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonAlignment {
    Justify,
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    File,
    Audio,
    Map,
    Image,
    Video,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub kind: MediaKind,
    pub media_id: String,
    pub display_width: Option<f64>,
    pub height: Option<f64>,
    pub caption: Vec<Run>,
    pub spoiler: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Collage,
    Slideshow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: GroupKind,
    pub media_ids: Vec<String>,
    pub caption: Vec<Run>,
    pub spoilers: Vec<bool>,
}
