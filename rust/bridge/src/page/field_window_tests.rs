use super::{host, interaction::tests::type_field, stage::{Reply, Stage, packet}};
use crate::find;
use loom_runtime::session::Input;
use loom_runtime::controls::{Point, typing::{Press, Typed}};

const ROW_UNITS: usize = 5;
const FIRST: f64 = 92.;
const SECOND: f64 = 108.;
const UP: u16 = 126;
const DOWN: u16 = 125;

extern "C" fn rows_of_the_text(_: u64, kind: u32, request: u64, _: usize) {
    if matches!(kind, host::TEXT | host::PICTURE) {
        let size = packet(b"LPI1", &[Input::Double(40.), Input::Double(16.)]);
        assert!(host::answer(request, Some(&size)));
    }
    if kind != host::TEXT_ROWS { return }
    let question = find::<Vec<u8>>(request).unwrap();
    let start = question.windows(4).position(|bytes| bytes == b"aaaa").unwrap();
    let length = u32::from_le_bytes(question[start - 4..start].try_into().unwrap()) as usize;
    let text = std::str::from_utf8(&question[start..start + length]).unwrap();
    let two_lines = [27, 0, 3, 2, 0, 0, 0, 0, 0, 0, 0];
    let shown = if question.windows(two_lines.len()).any(|bytes| bytes == two_lines) { 2 } else { usize::MAX };
    let mut first = 0;
    let rows: Vec<_> = text.split_inclusive(['\n', '|']).take(shown).enumerate().map(|(at, line)| {
        let units = line.encode_utf16().count();
        let row = (first, at, units);
        first += units;
        row
    }).collect();
    let places: Vec<Vec<_>> = rows.iter().map(|&(_, _, units)| (0..=units).flat_map(|unit| [Input::Double(unit as f64 * 9.), Input::Double((unit + 1) as f64 * 9.)]).collect()).collect();
    let rows: Vec<_> = rows.iter().zip(&places).map(|(&(first, at, _), places)| [Input::Int(first as i64), Input::Int(at as i64 * 16), Input::Int(16), Input::List(places)]).collect();
    let rows: Vec<_> = rows.iter().map(|row| Input::List(row)).collect();
    assert!(host::answer(request, Some(&packet(b"LPI1", &rows))));
}

struct Field(Stage);

impl Field {
    fn new(text: &str, modifiers: &str) -> Self {
        let source = format!("state text = {text:?}\nZStack {{ TextField(\"Name\", text: $text){modifiers}.frame(width: 200, height: 42) }}.frame(width: 200, height: 200)");
        let stage = Stage::ready_measured_by(&source, rows_of_the_text);
        let field = Self(stage);
        field.render();
        field
    }

    fn render(&self) {
        let mut surface = self.0.surface();
        if let Input::Int(flags) = &mut surface[5] { *flags |= 1 << 25 }
        self.0.ask(&[Input::Text("render"), Input::List(&surface), Input::List(&[])]);
    }

    fn focused(text: &str) -> Self {
        let mut field = Self::new(text, ".lineLimit(2)");
        type_field(field.0.id, Typed::Focus(Some(0), None));
        field.drawn();
        field
    }

    fn drawn(&mut self) -> String {
        self.render();
        let id = self.0.id;
        let mut presenter = crate::mac_display::painted_field_names(id);
        assert_eq!(presenter.len(), 1, "{presenter:?}");
        presenter.remove(0)
    }

    fn key(&mut self, code: u16) -> String {
        type_field(self.0.id, Typed::Key { code, letter: None, flags: 0 });
        self.drawn()
    }

    fn press(&self, [x, y]: [f64; 2]) {
        type_field(self.0.id, Typed::Focus(Some(0), Some(Press { point: Point { x, y }, clicks: 1, extends: false })));
    }

    fn selection(&self) -> std::ops::Range<usize> {
        self.0.page(|live| live.page.field_edit().unwrap().selection())
    }
}

const FIVE_ROWS: &str = "aaaa\nbbbb\ncccc\ndddd\neeee";

#[test]
fn a_wrapped_field_shows_the_line_of_its_caret() {
    let mut field = Field::focused(FIVE_ROWS);
    assert_eq!(field.selection(), 24..24);
    assert_eq!(field.drawn(), "dddd\neeee");
    assert_eq!(field.key(UP), "dddd\neeee");
    assert_eq!(field.key(UP), "cccc\ndddd");
    assert_eq!(field.key(UP), "bbbb\ncccc");
    assert_eq!(field.key(DOWN), "bbbb\ncccc");
    assert_eq!(field.key(DOWN), "cccc\ndddd");
}

#[test]
fn a_click_into_a_scrolled_wrapped_field_lands_in_the_line_under_the_pointer() {
    let mut field = Field::focused(FIVE_ROWS);
    field.press([18., FIRST]);
    assert_eq!(field.selection(), 17..17);
    assert_eq!(field.drawn(), "dddd\neeee");
    field.press([18., FIRST - 12.]);
    assert_eq!(field.selection(), 17..17);
}

#[test]
fn the_wheel_scrolls_a_wrapped_field_and_typing_returns_to_the_caret() {
    let mut field = Field::focused(FIVE_ROWS);
    field.0.wheel([18., FIRST], 0., 48.);
    assert_eq!(field.drawn(), "aaaa\nbbbb");
    assert_eq!(field.selection(), 24..24);
    field.press([18., SECOND]);
    assert_eq!(field.selection(), 7..7);
    field.0.wheel([18., FIRST], 0., -48.);
    assert_eq!(field.drawn(), "dddd\neeee");
    type_field(field.0.id, Typed::Text("f"));
    assert_eq!(field.drawn(), "bbfbb\ncccc");
}

#[test]
fn the_wheel_that_the_mac_view_sends_scrolls_a_wrapped_field() {
    let mut field = Field::focused(FIVE_ROWS);
    let [x, y] = [18., FIRST].map(Input::Double);
    let [zero, three] = [0., 3.].map(Input::Double);
    let [still, off, on] = [Input::Int(0), Input::Bool(false), Input::Bool(true)];
    let event = [Input::Int(3), x, y, zero, Input::Double(48.), still, still, on, still, on, zero, Input::Double(48.), still, zero];
    let reply = field.0.ask(&[Input::Text("pointer"), Input::List(&event), x, y, still, zero, off, three, zero]);
    let mut told = Reply(&reply);
    told.emitted();
    told.byte();
    assert_ne!(told.byte() & 4, 0);
    assert_eq!(field.drawn(), "aaaa\nbbbb");
}

#[test]
fn a_selection_dragged_above_a_wrapped_field_scrolls_it() {
    let mut field = Field::focused(FIVE_ROWS);
    field.press([18., SECOND]);
    field.0.touch(6, [18., 60.], &[Input::Double(48.)]);
    assert_eq!(field.drawn(), "bbbb\ncccc");
    assert_eq!(field.selection(), 7..22);
}

#[test]
fn a_window_inside_a_right_to_left_paragraph_keeps_its_direction() {
    let mut field = Field::focused("aaaa\n\u{5d0}\u{5d1}\u{5d2}|abc|def");
    assert_eq!(field.drawn(), "\u{200f}abc|def");
}

#[test]
fn a_field_left_alone_and_a_field_of_one_line_are_drawn_whole() {
    for modifiers in ["", ".lineLimit(1)"] {
        let mut field = Field::new("aaaa bbbb cccc", modifiers);
        type_field(field.0.id, Typed::Focus(Some(0), None));
        assert_eq!(field.drawn(), "aaaa bbbb cccc");
    }
    let mut field = Field::new(FIVE_ROWS, ".lineLimit(2)");
    assert_eq!(field.drawn(), FIVE_ROWS);
}
