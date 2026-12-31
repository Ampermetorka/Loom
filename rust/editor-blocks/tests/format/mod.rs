//! The JSON of a recorded case. A block is what `Codable` of the Swift document writes, plus the two media
//! blocks of the app. The attributes of a run and the buttons stay opaque: each different value gets a number.

use loom_compiler::{Record, Value, json};
use loom_editor_blocks::*;

const STYLES: [(&str, Style); 9] = [
    ("heading1", Style::Heading1),
    ("heading2", Style::Heading2),
    ("heading3", Style::Heading3),
    ("heading4", Style::Heading4),
    ("heading5", Style::Heading5),
    ("heading6", Style::Heading6),
    ("body", Style::Body),
    ("caption", Style::Caption),
    ("pullQuote", Style::PullQuote),
];
const ALIGNMENTS: [(&str, Alignment); 5] = [
    ("natural", Alignment::Natural),
    ("left", Alignment::Left),
    ("center", Alignment::Center),
    ("right", Alignment::Right),
    ("justified", Alignment::Justified),
];
const VERTICALS: [(&str, VerticalAlignment); 3] =
    [("top", VerticalAlignment::Top), ("middle", VerticalAlignment::Middle), ("bottom", VerticalAlignment::Bottom)];
const MARKERS: [(&str, Marker); 3] =
    [("bullet", Marker::Bullet), ("ordered", Marker::Ordered), ("checklist", Marker::Checklist)];
const MEDIA: [(&str, MediaKind); 5] = [
    ("file", MediaKind::File),
    ("audio", MediaKind::Audio),
    ("map", MediaKind::Map),
    ("image", MediaKind::Image),
    ("video", MediaKind::Video),
];
const GROUPS: [(&str, GroupKind); 2] = [("collage", GroupKind::Collage), ("slideshow", GroupKind::Slideshow)];
const BUTTONS: [ButtonAlignment; 4] =
    [ButtonAlignment::Justify, ButtonAlignment::Left, ButtonAlignment::Center, ButtonAlignment::Right];

pub fn parse(text: &str) -> Value {
    json::read_exact(text.as_bytes(), usize::MAX, 64, true).expect("JSON")
}

pub fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    optional(value, key).unwrap_or_else(|| panic!("no {key}"))
}

pub fn optional<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_record().expect("an object").get(key)
}

pub fn string(value: &Value) -> &str {
    value.as_str().expect("a string")
}

pub fn list(value: &Value) -> &[Value] {
    value.as_list().expect("a list")
}

pub fn integer(value: &Value) -> usize {
    value.as_int().expect("an integer").try_into().expect("not negative")
}

fn double(value: &Value) -> f64 {
    value.as_double().expect("a number")
}

fn flag(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        _ => panic!("not a boolean"),
    }
}

fn small(value: &Value) -> u32 {
    integer(value).try_into().expect("a small integer")
}

fn named<T: Copy>(table: &[(&str, T)], value: &Value) -> T {
    let name = string(value);
    table.iter().find(|(known, _)| *known == name).unwrap_or_else(|| panic!("unknown {name}")).1
}

fn name<T: PartialEq>(table: &[(&str, T)], wanted: T) -> Value {
    Value::string(table.iter().find(|(_, value)| *value == wanted).expect("a known value").0)
}

fn text(value: &str) -> Value {
    Value::string(value)
}

fn number(value: f64) -> Value {
    if value.fract() == 0. { Value::Int(value as i64) } else { Value::Double(value) }
}

fn count(value: u32) -> Value {
    Value::Int(value.into())
}

fn object<const N: usize>(pairs: [(&str, Option<Value>); N]) -> Value {
    Value::Record(Record::from_pairs(
        pairs.into_iter().filter_map(|(key, value)| value.map(|value| (key.into(), value))),
    ))
}

fn array<T>(items: &[T], write: impl FnMut(&T) -> Value) -> Value {
    Value::list(items.iter().map(write).collect())
}

#[derive(Default)]
pub struct Format {
    values: Vec<Value>,
}

impl Format {
    fn number_of(&mut self, value: &Value) -> u32 {
        let found = self.values.iter().position(|known| known == value);
        found.unwrap_or_else(|| {
            self.values.push(value.clone());
            self.values.len() - 1
        }) as u32
    }

    fn value_of(&self, number: u32) -> Value {
        self.values[number as usize].clone()
    }

    fn attribute(&mut self, value: &Value) -> Attribute {
        Attribute {
            number: self.number_of(value),
            indivisible: ["emoji", "formula", "button"].iter().any(|key| optional(value, key).is_some()),
            code: optional(value, "inlineCode").is_some_and(flag),
            link: optional(value, "link").is_some(),
        }
    }

    fn read_runs(&mut self, value: &Value) -> Vec<Run> {
        list(value)
            .iter()
            .map(|run| Run {
                text: string(field(run, "text")).into(),
                attribute: self.attribute(field(run, "attributes")),
            })
            .collect()
    }

    fn write_runs(&self, runs: &[Run]) -> Value {
        array(runs, |run| {
            object([("attributes", Some(self.value_of(run.attribute.number))), ("text", Some(text(&run.text)))])
        })
    }

    pub fn read_blocks(&mut self, value: &Value) -> Vec<Block> {
        list(value).iter().map(|block| self.read(block)).collect()
    }

    pub fn read(&mut self, block: &Value) -> Block {
        let value = field(block, "value");
        let kind = match string(field(block, "type")) {
            "paragraph" => Kind::Paragraph(self.read_paragraph(value)),
            "table" => Kind::Table(self.read_table(value)),
            "code" => Kind::Code {
                language: optional(value, "language").map(|language| string(language).into()),
                runs: self.read_runs(field(value, "runs")),
            },
            "pullQuote" => Kind::PullQuote {
                runs: self.read_runs(field(value, "runs")),
                author: self.read_runs(field(value, "author")),
            },
            "blockQuote" => {
                assert!(list(field(value, "author")).is_empty(), "the editor keeps no author of a block quote");
                Kind::Quote {
                    children: self.read_blocks(field(value, "children")),
                    collapsed: flag(field(value, "collapsed")),
                }
            }
            "details" => Kind::Details {
                title: self.read_runs(field(value, "title")),
                children: self.read_blocks(field(value, "children")),
                expanded: flag(field(value, "expanded")),
            },
            "buttonRow" => Kind::Buttons {
                buttons: list(field(value, "buttons")).iter().map(|button| self.number_of(button)).collect(),
                alignment: BUTTONS[integer(field(value, "alignment"))],
            },
            "appMedia" => Kind::Media(Media {
                kind: named(&MEDIA, field(value, "kind")),
                media_id: string(field(value, "mediaID")).into(),
                display_width: optional(value, "displayWidth").map(double),
                height: optional(value, "height").map(double),
                caption: self.read_runs(field(value, "caption")),
                spoiler: flag(field(value, "spoiler")),
            }),
            "appMediaGroup" => Kind::Group(Group {
                kind: named(&GROUPS, field(value, "kind")),
                media_ids: list(field(value, "mediaIDs")).iter().map(|id| string(id).into()).collect(),
                caption: self.read_runs(field(value, "caption")),
                spoilers: list(field(value, "spoilers")).iter().map(flag).collect(),
            }),
            other => panic!("unknown block {other}"),
        };
        Block { id: BlockId(string(field(value, "id")).into()), kind }
    }

    fn read_paragraph(&mut self, value: &Value) -> Paragraph {
        let format = field(value, "paragraph");
        Paragraph {
            style: named(&STYLES, field(value, "style")),
            format: ParagraphFormat {
                alignment: named(&ALIGNMENTS, field(format, "alignment")),
                first_line_indent: double(field(format, "firstLineIndent")),
                head_indent: double(field(format, "headIndent")),
                spacing_before: double(field(format, "paragraphSpacingBefore")),
                spacing_after: double(field(format, "paragraphSpacingAfter")),
                line_height: double(field(format, "lineHeightMultiple")),
            },
            list: optional(value, "list").map(|list| List {
                marker: named(&MARKERS, field(list, "marker")),
                level: small(field(list, "level")),
                checked: optional(list, "checked").map(flag),
            }),
            runs: self.read_runs(field(value, "runs")),
        }
    }

    fn read_table(&mut self, value: &Value) -> Table {
        let rows = list(field(value, "rows")).iter().map(|row| Row {
            id: BlockId(string(field(row, "id")).into()),
            height: optional(row, "height").map(double),
            cells: list(field(row, "cells")).iter().map(|cell| self.read_cell(cell)).collect(),
        });
        Table {
            rows: rows.collect(),
            column_widths: list(field(value, "columns")).iter().map(|column| double(field(column, "width"))).collect(),
            compact: flag(field(value, "compact")),
            bordered: flag(field(value, "bordered")),
        }
    }

    fn read_cell(&mut self, cell: &Value) -> Cell {
        Cell {
            id: BlockId(string(field(cell, "id")).into()),
            blocks: self.read_blocks(field(cell, "blocks")),
            background: optional(cell, "background").map(|color| Color {
                red: double(field(color, "red")),
                green: double(field(color, "green")),
                blue: double(field(color, "blue")),
                alpha: double(field(color, "alpha")),
            }),
            alignment: named(&ALIGNMENTS, field(cell, "horizontalAlignment")),
            vertical_alignment: named(&VERTICALS, field(cell, "verticalAlignment")),
            header: flag(field(cell, "isHeader")),
            column_span: small(field(cell, "colspan")),
            row_span: small(field(cell, "rowspan")),
        }
    }

    pub fn write(&self, block: &Block) -> Value {
        let id = Some(text(&block.id.0));
        let (tag, value) = match &block.kind {
            Kind::Paragraph(paragraph) => ("paragraph", self.write_paragraph(id, paragraph)),
            Kind::Table(table) => ("table", self.write_table(id, table)),
            Kind::Code { language, runs } => (
                "code",
                object([
                    ("id", id),
                    ("language", language.as_deref().map(text)),
                    ("runs", Some(self.write_runs(runs))),
                ]),
            ),
            Kind::PullQuote { runs, author } => (
                "pullQuote",
                object([("id", id), ("runs", Some(self.write_runs(runs))), ("author", Some(self.write_runs(author)))]),
            ),
            Kind::Quote { children, collapsed } => (
                "blockQuote",
                object([
                    ("id", id),
                    ("children", Some(array(children, |child| self.write(child)))),
                    ("collapsed", Some(Value::Bool(*collapsed))),
                    ("author", Some(Value::list(Vec::new()))),
                ]),
            ),
            Kind::Details { title, children, expanded } => (
                "details",
                object([
                    ("id", id),
                    ("title", Some(self.write_runs(title))),
                    ("children", Some(array(children, |child| self.write(child)))),
                    ("expanded", Some(Value::Bool(*expanded))),
                ]),
            ),
            Kind::Buttons { buttons, alignment } => (
                "buttonRow",
                object([
                    ("id", id),
                    ("buttons", Some(array(buttons, |button| self.value_of(*button)))),
                    ("alignment", BUTTONS.iter().position(|known| known == alignment).map(|at| count(at as u32))),
                ]),
            ),
            Kind::Media(media) => (
                "appMedia",
                object([
                    ("id", id),
                    ("kind", Some(name(&MEDIA, media.kind))),
                    ("mediaID", Some(text(&media.media_id))),
                    ("displayWidth", media.display_width.map(number)),
                    ("height", media.height.map(number)),
                    ("caption", Some(self.write_runs(&media.caption))),
                    ("spoiler", Some(Value::Bool(media.spoiler))),
                ]),
            ),
            Kind::Group(group) => (
                "appMediaGroup",
                object([
                    ("id", id),
                    ("kind", Some(name(&GROUPS, group.kind))),
                    ("mediaIDs", Some(array(&group.media_ids, |id| text(id)))),
                    ("caption", Some(self.write_runs(&group.caption))),
                    ("spoilers", Some(array(&group.spoilers, |spoiler| Value::Bool(*spoiler)))),
                ]),
            ),
        };
        object([("type", Some(text(tag))), ("value", Some(value))])
    }

    fn write_paragraph(&self, id: Option<Value>, paragraph: &Paragraph) -> Value {
        let format = paragraph.format;
        let format = object([
            ("alignment", Some(name(&ALIGNMENTS, format.alignment))),
            ("firstLineIndent", Some(number(format.first_line_indent))),
            ("headIndent", Some(number(format.head_indent))),
            ("paragraphSpacingBefore", Some(number(format.spacing_before))),
            ("paragraphSpacingAfter", Some(number(format.spacing_after))),
            ("lineHeightMultiple", Some(number(format.line_height))),
        ]);
        let list = paragraph.list.map(|list| {
            object([
                ("marker", Some(name(&MARKERS, list.marker))),
                ("level", Some(count(list.level))),
                ("checked", list.checked.map(Value::Bool)),
            ])
        });
        object([
            ("id", id),
            ("style", Some(name(&STYLES, paragraph.style))),
            ("paragraph", Some(format)),
            ("list", list),
            ("runs", Some(self.write_runs(&paragraph.runs))),
        ])
    }

    fn write_table(&self, id: Option<Value>, table: &Table) -> Value {
        let cell = |cell: &Cell| {
            let background = cell.background.map(|color| {
                object([
                    ("red", Some(number(color.red))),
                    ("green", Some(number(color.green))),
                    ("blue", Some(number(color.blue))),
                    ("alpha", Some(number(color.alpha))),
                ])
            });
            object([
                ("id", Some(text(&cell.id.0))),
                ("blocks", Some(array(&cell.blocks, |block| self.write(block)))),
                ("background", background),
                ("horizontalAlignment", Some(name(&ALIGNMENTS, cell.alignment))),
                ("verticalAlignment", Some(name(&VERTICALS, cell.vertical_alignment))),
                ("isHeader", Some(Value::Bool(cell.header))),
                ("colspan", Some(count(cell.column_span))),
                ("rowspan", Some(count(cell.row_span))),
            ])
        };
        let row = |row: &Row| {
            object([
                ("id", Some(text(&row.id.0))),
                ("height", row.height.map(number)),
                ("cells", Some(array(&row.cells, cell))),
            ])
        };
        object([
            ("id", id),
            ("columns", Some(array(&table.column_widths, |width| object([("width", Some(number(*width)))])))),
            ("rows", Some(array(&table.rows, row))),
            ("compact", Some(Value::Bool(table.compact))),
            ("bordered", Some(Value::Bool(table.bordered))),
        ])
    }
}
