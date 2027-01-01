use super::read::{field, parameters, text, whole};
use super::{CodeEditor, EditorAnswer, GUTTER, ORIGIN};
use crate::geometry::{Rect, Size};
use crate::highlight::Kind;
use crate::ink::{BadgeStyle, Face, Ink, TextRun, badge, hex, hex_color, record, spans, tint_of_access, tint_of_kind};
use crate::layout::CodeLayout;
use crate::marks::CodeDiagnosticMark;
use crate::matches::CodeMatches;
use crate::palette;
use crate::popup::{CompletionItem, CompletionList, DocEntry, EditorEntryRow, EditorPopupLayout, Title, popup_summary};
use crate::range::NsRange;
use crate::scanner::{InlineColor, color_tokens, image_calls};
use crate::text::string;
use loom_compiler::Value;
use std::ops::Range;

const COLORS_OF_A_LINE: usize = 3;
const JUMP_HINT: &str = if cfg!(target_os = "macos") {
    "⌘-click or ⌥-click to jump to the declaration"
} else {
    "Ctrl-click or Alt-click to jump to the declaration"
};

pub(super) fn number(value: f64) -> Value {
    Value::Double(value)
}

fn count(value: usize) -> Value {
    Value::Int(value as i64)
}

fn placed(id: Value, rect: Rect, rest: Vec<(&'static str, Value)>) -> Value {
    let mut fields = vec![
        ("id", id),
        ("x", number(rect.x)),
        ("y", number(rect.y)),
        ("w", number(rect.width)),
        ("h", number(rect.height)),
    ];
    fields.extend(rest);
    record(fields)
}

fn text_color(kind: Option<Kind>, dark: bool) -> String {
    let (on_dark, on_light) = match kind {
        None => (0xE5E9F0, 0x1B1F27),
        Some(Kind::Keyword | Kind::Literal) => (0xF472B6, 0xA626A4),
        Some(Kind::View) => (0x67D8FF, 0x0E6BA8),
        Some(Kind::String | Kind::Interpolation) => (0xFF8E7A, 0xC43326),
        Some(Kind::Number) => (0xE9D27B, 0x175CD3),
        Some(Kind::Comment) => (0x707D8F, 0x7B8794),
        Some(Kind::Symbol) => (0x8E9BB0, 0x52606D),
        Some(Kind::EnumCase) => (0xC099FF, 0x6D28D9),
        Some(Kind::Binding) => (0xFFB463, 0xB45309),
        Some(Kind::Library) => (0x5DD8FF, 0x0B4F79),
        Some(Kind::Member) => (0x67B7A4, 0x326D74),
        Some(Kind::State | Kind::Key) => (0xA167E6, 0x6C36A9),
    };
    hex(if dark { on_dark } else { on_light }, 1.)
}

fn severity(is_error: bool, dark: bool, alpha: f64) -> Value {
    Value::string(&hex_color(if is_error { palette::error(dark) } else { palette::warning(dark) }, alpha))
}

impl CodeEditor {
    pub(super) fn draw(&mut self, page: &mut EditorAnswer) {
        page.set("width", number(self.size.width));
        page.set("height", number(self.size.height));
        page.set("contentHeight", number(self.content_height()));
        page.set("editable", Value::Bool(self.is_editable));
        page.set("rows", Value::list(self.drawn.clone().flat_map(|row| self.pieces(row)).collect()));
        page.set("numbers", Value::list(self.drawn.clone().filter_map(|row| self.line_number(row)).collect()));
        page.set("fills", Value::list(self.fills()));
        page.set("boxes", Value::list(self.boxes()));
        page.set("waves", Value::list(if self.popup.is_none() { self.waves() } else { Vec::new() }));
        let (mut swatches, mut pictures, mut notes, mut unknown) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for row in self.drawn.clone() {
            self.decorate(row, &mut swatches, &mut pictures, &mut notes, &mut unknown);
        }
        if !unknown.is_empty() {
            self.pictures.extend(unknown.iter().map(|name| (name.clone(), false)));
            page.tell("pictures", vec![Value::list(unknown.iter().map(|name| Value::string(name)).collect())]);
        }
        page.set("swatches", Value::list(swatches));
        page.set("notes", Value::list(notes));
        page.set("pictures", Value::list(pictures));
        page.set("linked", Value::Bool(self.link.is_some()));
        let (x, y, is_shown) = self.caret;
        page.set("caret", record(vec![("x", number(x)), ("y", number(y)), ("shown", Value::Bool(is_shown))]));
        page.set("caretMoves", Value::Int(self.caret_moves));
        let characters = self.buffer.selected_characters();
        page.set("selection", Value::list(vec![count(characters.start), count(characters.end)]));
        page.set(
            "found",
            Value::string(&self.matches.as_ref().map_or_else(String::new, |matches| self.found(matches))),
        );
        self.draw_completion(page);
        self.place_help(page);
    }

    fn found(&self, matches: &CodeMatches) -> String {
        let ranges = matches.ranges();
        if ranges.is_empty() {
            return "No matches".into();
        }
        let current = ranges.iter().position(|range| *range == self.buffer.selection()).map_or(0, |index| index + 1);
        format!("{current} of {}", ranges.len())
    }

    fn top(row: usize) -> f64 {
        ORIGIN.y + row as f64 * CodeLayout::ROW_HEIGHT
    }

    fn pieces(&self, row: usize) -> Vec<Value> {
        let place = |(index, (range, x)): (usize, (Range<usize>, f64))| {
            record(vec![
                ("id", Value::string(&format!("{row}.{index}"))),
                ("x", number(ORIGIN.x + x)),
                ("y", number(Self::top(row))),
                ("spans", Value::list(self.spans(range))),
            ])
        };
        self.layout.pieces(row).into_iter().enumerate().map(place).collect()
    }

    fn spans(&self, range: Range<usize>) -> Vec<Value> {
        let (mut spans, mut start) = (Vec::new(), range.start);
        let mut add = |end: usize, kind: Option<Kind>| {
            if end > start {
                let text = Value::string(&self.layout.string(start..end));
                let is_link = self.link.is_some_and(|link| link.location <= start && end <= link.max());
                let accent = || hex_color(palette::accent(self.is_dark), 1.);
                let color = if is_link { accent() } else { text_color(kind, self.is_dark) };
                spans.push(record(vec![("text", text), ("color", Value::string(&color))]));
                start = end;
            }
        };
        for token in self.highlighted.tokens_in(range.clone()) {
            add(token.range.location, None);
            add(range.end.min(token.range.max()), Some(token.kind));
        }
        add(range.end, None);
        spans
    }

    fn line_number(&self, row: usize) -> Option<Value> {
        let place = &self.layout.rows()[row];
        if !place.is_first {
            return None;
        }
        let is_current = place.line == self.buffer.lines().line(self.buffer.head());
        let color = match self.marks.lines().get(&place.line) {
            Some(&is_error) => severity(is_error, self.is_dark, 1.),
            None => Value::string(if is_current { "text" } else { "muted" }),
        };
        Some(record(vec![
            ("id", count(place.line)),
            ("text", Value::string(&place.line.to_string())),
            ("weight", Value::string(if is_current { "semibold" } else { "regular" })),
            ("color", color),
            ("y", number(Self::top(row))),
        ]))
    }

    fn frames(&self, range: NsRange, spans_breaks: bool) -> Vec<Rect> {
        let Some(last) = self.drawn.end.checked_sub(1) else { return Vec::new() };
        let frames = self.layout.frames(range, self.drawn.start, last, spans_breaks);
        frames.into_iter().map(|frame| frame.offset_by(ORIGIN.x, ORIGIN.y)).collect()
    }

    fn fills(&self) -> Vec<Value> {
        let (dark, height) = (self.is_dark, CodeLayout::ROW_HEIGHT);
        let mut fills = Vec::new();
        let mut add = |rect: Rect, color: &str, radius: f64| {
            fills.push(placed(
                count(fills.len()),
                rect,
                vec![("color", Value::string(color)), ("radius", number(radius))],
            ));
        };
        let accent = hex_color(palette::accent(dark), 1.);
        let band = hex_color(palette::current_line(dark), 1.);
        let caret = self.caret_frame().min_y() + ORIGIN.y;
        add(Rect::new(0., caret, GUTTER - 1., height), &band, 0.);
        add(Rect::new(0., caret + 1., 2.5, height - 2.), &accent, 0.);
        if self.buffer.selection().length == 0 {
            add(Rect::new(GUTTER, caret, (self.size.width - GUTTER).max(0.), height), &band, 0.);
        }
        for row in self.drawn.clone() {
            let (place, y) = (&self.layout.rows()[row], Self::top(row));
            if self.changed_lines.contains(&place.line) {
                add(Rect::new(GUTTER - 5., y, 3., height), &accent, 0.);
            }
            if let Some(&is_error) = self.marks.lines().get(&place.line).filter(|_| place.is_first) {
                let color = if is_error { palette::error(dark) } else { palette::warning(dark) };
                add(Rect::new(6., y + height / 2. - 3.5, 7., 7.), &hex_color(color, 1.), 3.5);
            }
        }
        let rows = &self.layout.rows()[self.drawn.clone()];
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else { return fills };
        for range in self.matches.iter().flat_map(CodeMatches::ranges) {
            if range.location < last.range.end && range.max() > first.range.start {
                for frame in self.frames(*range, false) {
                    add(frame, &hex(0xFFB020, 0.35), 2.);
                }
            }
        }
        for frame in self.frames(self.buffer.selection(), true) {
            add(frame, &hex_color(palette::accent(dark), if dark { 0.30 } else { 0.18 }), 0.);
        }
        for frame in self.link.into_iter().flat_map(|range| self.frames(range, false)) {
            add(Rect::new(frame.min_x(), frame.max_y() - 2., frame.width, 1.), &accent, 0.);
        }
        for frame in self.buffer.draft().into_iter().flat_map(|range| self.frames(range, false)) {
            add(Rect::new(frame.min_x(), frame.max_y() - 2., frame.width, 1.), &text_color(None, dark), 0.);
        }
        fills
    }

    /// The documentation of a name, with the color or the picture that its text names.
    pub(super) fn documentation(&self, range: NsRange, doc: &DocEntry, snippet: &str) -> Value {
        let mut page = doc_page(self.is_dark, doc);
        let written = self.buffer.units().get(range.location..range.max()).map(string).unwrap_or_default();
        let written = written.trim_matches('"');
        let picture = written.strip_prefix("sf:").unwrap_or(written);
        let color = |theme: usize| self.themes[theme].get(&doc.name);
        let preview = if doc.kind == "token" && let Some(shown) = color(self.is_dark.into()) {
            let sides = [("Day", color(0)), ("Night", color(1))];
            let sides: Vec<_> = sides.iter().filter_map(|(name, color)| Some(format!("{name} {}", (*color)?))).collect();
            Some((format!(".{}", doc.name), sides.join("  ·  "), shown.clone(), ""))
        } else if palette::parse_hex(written).is_some() {
            Some((written.into(), "Literal color".into(), written.into(), ""))
        } else if doc.kind == "string" && self.pictures.get(picture) == Some(&true) {
            Some((written.into(), "14 × 14 pt".into(), String::new(), picture))
        } else {
            None
        };
        if let Some((title, detail, color, symbol)) = preview {
            let runs = [
                TextRun::new(&title, Face::StrongCode, Ink::Primary),
                TextRun::new(&format!("\n{detail}"), Face::Code, Ink::Secondary),
            ];
            let at = page.blocks.len().min(2);
            page.blocks.insert(
                at,
                record(vec![
                    ("id", Value::string("preview")),
                    ("kind", Value::string("preview")),
                    ("color", Value::string(&color)),
                    ("symbol", Value::string(symbol)),
                    ("ink", Value::string(&hex_color(palette::text(self.is_dark), 1.))),
                    ("spans", spans(self.is_dark, &runs, 11., false)),
                ]),
            );
        }
        if !snippet.is_empty() {
            page.text("Definition", Face::Plain, Ink::Secondary, 11.);
            page.text(snippet, Face::Code, Ink::Primary, 11.);
        }
        page.text(JUMP_HINT, Face::Plain, Ink::Tertiary, 10.);
        Value::list(page.blocks)
    }

    fn boxes(&self) -> Vec<Value> {
        let brackets = self.brackets.into_iter().flat_map(|(open, close)| [open, close]);
        let frames = brackets.flat_map(|offset| {
            self.frames(NsRange::new(offset, 1), false).into_iter().map(move |frame| (offset, frame))
        });
        frames.map(|(offset, frame)| placed(count(offset), frame.inset_by(-1., 1.), Vec::new())).collect()
    }

    fn waves(&self) -> Vec<Value> {
        let mut waves = Vec::new();
        for (index, mark) in self.marks.marks().iter().enumerate() {
            for frame in self.frames(NsRange::new(mark.range.location, mark.range.length.max(1)), false) {
                let steps = ((frame.width / 3.).ceil() as usize).max(4);
                let points = (1..=steps).map(|step| format!(" L{} {}", step * 3, if step % 2 == 0 { 3 } else { 0 }));
                waves.push(record(vec![
                    ("id", Value::string(&format!("{index}.{}", (frame.min_y() - ORIGIN.y) as i64))),
                    ("x", number(frame.min_x())),
                    ("y", number(frame.max_y() - 3.)),
                    ("w", count(steps * 3)),
                    ("path", Value::string(&format!("M0 3{}", points.collect::<String>()))),
                    ("color", severity(mark.is_error, self.is_dark, 1.)),
                ]));
            }
        }
        waves
    }

    fn decorate(
        &self,
        row: usize,
        swatches: &mut Vec<Value>,
        pictures: &mut Vec<Value>,
        notes: &mut Vec<Value>,
        unknown: &mut Vec<String>,
    ) {
        let rows = self.layout.rows();
        let place = &rows[row];
        if rows.get(row + 1).is_some_and(|next| !next.is_first) {
            return;
        }
        let line = self.layout.string(self.buffer.content_of_line(self.buffer.lines().offset(place.line)));
        let mut x = ORIGIN.x + self.layout.x_of(place.range.end, row) + 12.;
        let mut index = 0;
        for color in color_tokens(&line, COLORS_OF_A_LINE) {
            let color = match &color {
                InlineColor::Hex(text) => palette::parse_hex(text).map(|color| hex_color(color, 1.)),
                InlineColor::Token(name) => self.colors.get(name).cloned(),
            };
            if let Some(color) = color.filter(|_| x + 14. < self.size.width - 12.) {
                swatches.push(record(vec![
                    ("id", Value::string(&format!("{row}.{index}"))),
                    ("x", number(x)),
                    ("y", number(Self::top(row) + 4.)),
                    ("color", Value::string(&color)),
                ]));
                index += 1;
                x += 15.;
            }
        }
        for name in image_calls(&line, COLORS_OF_A_LINE) {
            let name = name.strip_prefix("sf:").unwrap_or(&name);
            match self.pictures.get(name) {
                Some(true) if x + 18. < self.size.width - 12. => {
                    pictures.push(record(vec![
                        ("id", Value::string(&format!("{row}.{index}"))),
                        ("x", number(x)),
                        ("y", number(Self::top(row) + 2.)),
                        ("name", Value::string(name)),
                        ("ink", Value::string(&hex_color(palette::text(self.is_dark), 1.))),
                    ]));
                    index += 1;
                    x += 21.;
                }
                None if !unknown.iter().any(|known| known == name) => unknown.push(name.into()),
                _ => {}
            }
        }
        let own = || self.marks.marks().iter().filter(|mark| mark.line == place.line);
        let Some(mark) = own().find(|mark| mark.is_error).or_else(|| own().next()) else { return };
        if self.popup.is_none() && x + 48. < self.size.width - 8. {
            let dark = self.is_dark;
            notes.push(record(vec![
                ("id", count(row)),
                ("x", number(x)),
                ("y", number(Self::top(row) + 1.5)),
                ("w", number(self.size.width - x - 10.)),
                ("text", Value::string(&format!("{} {}", if mark.is_error { "⊗" } else { "▲" }, mark.message))),
                ("color", severity(mark.is_error, dark, 1.)),
                ("plate", severity(mark.is_error, dark, if dark { 0.16 } else { 0.11 })),
                ("border", severity(mark.is_error, dark, if dark { 0.35 } else { 0.25 })),
            ]));
        }
    }

    fn caret_at(&self, offset: usize) -> Rect {
        self.layout.caret(offset, self.buffer.lines().line(offset)).offset_by(ORIGIN.x, ORIGIN.y - self.offset)
    }

    fn popup_frame(&self, popup: EditorPopupLayout, size: Size, offset: usize) -> Rect {
        let caret = self.caret_at(offset);
        let flipped = |rect: Rect| Rect::new(rect.x, self.size.height - rect.max_y(), rect.width, rect.height);
        let window = Rect::new(0., 0., self.size.width, self.size.height);
        flipped(popup.frame(size, flipped(caret), Some(window), window))
    }

    /// The highest that a popup may be above or below the line it belongs to.
    fn room(&self, offset: usize) -> f64 {
        let caret = self.caret_at(offset);
        (self.size.height - caret.max_y()).max(caret.min_y())
    }

    /// The size of the list with its documentation and the width of the rows alone. In a small editor both columns
    /// get narrower and fewer rows show, so that the line under the caret stays free.
    pub(super) fn completion_size(&self, list: &CompletionList) -> (Size, f64) {
        const GAP: f64 = 3.;
        const PADDING: f64 = 8.;
        const NARROWEST: f64 = 540.;
        let full = list.size();
        let width = full.width.min(self.size.width);
        let rows = if full.width <= width || width <= CompletionList::LIST_WIDTH {
            CompletionList::LIST_WIDTH.min(width)
        } else if width >= NARROWEST {
            (width * 0.54).round()
        } else {
            CompletionList::LIST_WIDTH
        };
        let width = if full.width > width && width < NARROWEST { rows } else { width };
        let room = self.room(list.range.location) - GAP;
        let height = if full.height <= room {
            full.height
        } else {
            let fitting = ((room - PADDING) / CompletionList::ROW_HEIGHT).floor().max(1.);
            (fitting * CompletionList::ROW_HEIGHT + PADDING).min(self.size.height)
        };
        (Size::new(width, height), rows)
    }

    fn draw_completion(&mut self, page: &mut EditorAnswer) {
        self.lists = self.popup.is_some();
        let Some(popup) = &self.popup else {
            page.set("completions", Value::list(Vec::new()));
            return page.set("detail", Value::list(Vec::new()));
        };
        let (size, list) = self.completion_size(&popup.list);
        page.set(
            "completionFrame",
            frame(self.popup_frame(EditorPopupLayout::Completion, size, popup.list.range.location), list),
        );
        page.set("selected", Value::Int(popup.selected));
        let doc = popup.list.item(popup.selected).and_then(|item| item.doc.as_ref());
        page.set("detail", doc.map_or_else(|| Value::list(Vec::new()), |doc| doc_blocks(self.is_dark, doc)));
        let rows = popup
            .list
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| completion_row(self.is_dark, index, item, &popup.list.partial));
        page.set("completions", Value::list(rows.collect()));
    }

    pub(super) fn place_help(&self, page: &mut EditorAnswer) {
        let Some(help) = &self.help else { return };
        let width = help.signature.unwrap_or(EditorPopupLayout::DOCUMENTATION_WIDTH).min(self.size.width);
        let (popup, size) = match help.signature {
            Some(_) => (EditorPopupLayout::Signature, EditorPopupLayout::signature_size(width, self.help_height)),
            None => (EditorPopupLayout::Documentation, EditorPopupLayout::documentation_size(self.help_height)),
        };
        const SMALLEST: f64 = 60.;
        let room = (self.room(help.offset) - 6.).max(SMALLEST).min(self.size.height);
        let size = Size::new(width, size.height.min(room));
        page.set("helpFrame", frame(self.popup_frame(popup, size, help.offset), 0.));
    }
}

fn frame(rect: Rect, list: f64) -> Value {
    record(vec![
        ("x", number(rect.x)),
        ("y", number(rect.y)),
        ("w", number(rect.width)),
        ("h", number(rect.height)),
        ("list", number(list)),
    ])
}

pub(super) fn completion_row(dark: bool, index: usize, item: &CompletionItem, partial: &str) -> Value {
    let row = EditorEntryRow::for_item(item, partial);
    let title = match &row.title {
        Title::Name(name) => vec![TextRun::new(name, Face::Code, Ink::Primary)],
        Title::Completion { matched, remaining, suffix } => vec![
            TextRun::new(matched, Face::StrongCode, Ink::Primary),
            TextRun::new(remaining, Face::Code, Ink::Primary),
            TextRun::new(suffix, Face::Code, Ink::Secondary),
        ],
    };
    let trust = row
        .trust_label()
        .map(|label| badge(dark, &label, tint_of_access(row.access, row.permission.as_deref()), BadgeStyle::SUBTLE));
    record(vec![
        ("id", count(index)),
        ("label", Value::string(&item.label)),
        ("summary", Value::string(&row.summary)),
        ("badge", badge(dark, &row.badge, tint_of_kind(item.kind.name()), BadgeStyle::SOLID)),
        ("title", spans(dark, &title, 12., false)),
        ("selectedTitle", spans(dark, &title, 12., true)),
        ("trust", Value::list(trust.into_iter().collect())),
    ])
}

struct Blocks {
    dark: bool,
    blocks: Vec<Value>,
}

impl Blocks {
    fn add(&mut self, kind: &'static str, content: &'static str, value: Value) {
        self.blocks.push(record(vec![
            ("id", count(self.blocks.len())),
            ("kind", Value::string(kind)),
            (content, value),
        ]));
    }

    fn badges(&mut self, badges: Vec<Value>, category: &str) {
        self.blocks.push(record(vec![
            ("id", count(self.blocks.len())),
            ("kind", Value::string("badges")),
            ("badges", Value::list(badges)),
            ("category", spans(self.dark, &[TextRun::new(category, Face::Plain, Ink::Tertiary)], 10.5, false)),
        ]));
    }

    fn runs(&mut self, runs: &[TextRun], size: f64) {
        self.add("text", "spans", spans(self.dark, runs, size, false));
    }

    fn text(&mut self, text: &str, face: Face, ink: Ink, size: f64) {
        self.runs(&[TextRun::new(text, face, ink)], size);
    }

    fn section(&mut self, title: &str, runs: &[TextRun], size: f64) {
        self.text(title, Face::Plain, Ink::Secondary, 11.);
        self.runs(runs, size);
    }
}

fn trust(doc: &DocEntry) -> Option<String> {
    let access = doc.access.map(crate::popup::Access::name);
    let Some(permission) = doc.permission.as_deref().filter(|permission| !permission.is_empty()) else {
        return access.map(Into::into);
    };
    Some(match access.filter(|&name| name != "public") {
        Some(access) => format!("{permission} · {access}"),
        None => permission.into(),
    })
}

pub(super) fn problem_blocks(dark: bool, mark: &CodeDiagnosticMark) -> Value {
    let mut page = Blocks { dark, blocks: Vec::new() };
    let title = if mark.is_error { "Compile Error" } else { "Compiler Warning" };
    page.text(title, Face::StrongCode, Ink::Primary, 13.);
    page.text(&format!("Line {}, Column {}", mark.line, mark.column), Face::Code, Ink::Accent, 11.5);
    page.text(&mark.message, Face::Plain, Ink::Primary, 12.);
    Value::list(page.blocks)
}

pub(super) fn doc_blocks(dark: bool, doc: &DocEntry) -> Value {
    Value::list(doc_page(dark, doc).blocks)
}

fn doc_page(dark: bool, doc: &DocEntry) -> Blocks {
    let mut page = Blocks { dark, blocks: Vec::new() };
    page.text(&doc.name, Face::StrongCode, Ink::Primary, 13.);
    let kind = if doc.kind == "enumCase" { "enum" } else { &doc.kind };
    let mut badges = vec![badge(dark, kind, tint_of_kind(&doc.kind), BadgeStyle::SOLID)];
    badges.extend(
        trust(doc).map(|trust| {
            badge(dark, &trust, tint_of_access(doc.access, doc.permission.as_deref()), BadgeStyle::SUBTLE)
        }),
    );
    page.badges(badges, &doc.category);
    if !doc.signature.is_empty() {
        page.text(&doc.signature, Face::Code, Ink::Accent, 11.5);
    }
    let body = if doc.detail.is_empty() { &doc.summary } else { &doc.detail };
    if !body.is_empty() {
        page.text(body, Face::Plain, Ink::Primary, 12.);
    }
    if !doc.parameters.is_empty() {
        let mut runs = Vec::new();
        for parameter in &doc.parameters {
            if !runs.is_empty() {
                runs.push(TextRun::new("\n", Face::Plain, Ink::Primary));
            }
            runs.push(TextRun::new("• ", Face::Plain, Ink::Tertiary));
            runs.push(TextRun::new(&parameter.display_label(), Face::Code, Ink::Primary));
            if let Some(summary) = parameter.summary.as_deref().filter(|summary| !summary.is_empty()) {
                runs.push(TextRun::new(&format!(" — {summary}"), Face::Plain, Ink::Secondary));
            }
        }
        page.section("Parameters", &runs, 11.5);
    }
    if doc.return_type.is_some() || doc.return_shape.is_some() {
        let mut runs = Vec::new();
        if let Some(name) = doc.return_type.as_deref().filter(|name| !name.is_empty()) {
            runs.push(TextRun::new(name, Face::Code, Ink::Primary));
        }
        if let Some(shape) = doc.return_shape.as_deref().filter(|shape| !shape.is_empty()) {
            if !runs.is_empty() {
                runs.push(TextRun::new("\n", Face::Plain, Ink::Primary));
            }
            runs.push(TextRun::new(shape, Face::Plain, Ink::Secondary));
        }
        page.section("Returns", &runs, 11.5);
    }
    if let Some(example) = doc.example.as_deref().filter(|example| !example.is_empty()) {
        page.section("Example", &[TextRun::new(example, Face::Code, Ink::Primary)], 11.);
    }
    page
}

pub(super) fn signature_blocks(dark: bool, help: &Value) -> Value {
    let value = |name| field(Some(help), name);
    let (parameters, active) = (parameters(value("parameters")), whole(value("active")));
    let mut runs = Vec::new();
    if parameters.is_empty() {
        runs.push(TextRun::new(text(value("signature")), Face::Code, Ink::Primary));
    } else {
        runs.push(TextRun::new(&format!("{}(", text(value("name"))), Face::Code, Ink::Secondary));
        for (index, parameter) in parameters.iter().enumerate() {
            if index > 0 {
                runs.push(TextRun::new(", ", Face::Code, Ink::Tertiary));
            }
            let is_active = index as i64 == active;
            let (face, ink) = if is_active { (Face::StrongCode, Ink::Accent) } else { (Face::Code, Ink::Primary) };
            runs.push(TextRun { underlined: is_active, ..TextRun::new(&parameter.display_label(), face, ink) });
        }
        runs.push(TextRun::new(")", Face::Code, Ink::Secondary));
        let result = text(value("returns"));
        if !result.is_empty() {
            runs.push(TextRun::new(&format!(" -> {result}"), Face::Code, Ink::Tertiary));
        }
    }
    let mut page = Blocks { dark, blocks: Vec::new() };
    page.runs(&runs, 11.5);
    let summary = popup_summary(&parameters, active, text(value("summary")));
    if !summary.is_empty() {
        page.text(&summary, Face::Plain, Ink::Secondary, 11.);
    }
    Value::list(page.blocks)
}
