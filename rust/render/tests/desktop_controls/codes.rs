use crate::{
    desktop_input::{Host, Screen, near},
    pointer::surface,
};
use loom_motion::CodeDigitMotion;
use loom_render::{
    list::TextLine,
    step_fills::{Label, StepFills},
};
use loom_runtime::{
    access::{Told, ToldRole},
    controls::{
        batch::Input as Touch,
        input_keys::{System, code},
        keyboard::{COMMAND, CONTROL, SHIFT},
        typing::{Outcome, Rows, Segmented, Typed},
    },
    display::{CodeFieldSample, Step},
    layout::tree::Kind,
    model::Frame,
    page::Surface,
    session::Input,
};

const SIDE: f64 = 40.;
const STEP: f64 = 48.;

fn letters(text: &str) -> Vec<usize> {
    text.char_indices().map(|(at, letter)| at + letter.len_utf8()).collect()
}

fn open_in(digits: &str, outside: &str, surface: Surface) -> Screen {
    let source = format!(
        r#"
        state code = "{digits}"
        state name = ""
        VStack(spacing: 0) {{
            CodeField(count: 4, code: $code).id("code").accessibilityLabel("Login code")
                .onChange {{ emit("edit", newValue.kind, newValue.code) }}.onTap {{ emit("submit", code) }}
            TextField("Name", text: $name).id("name").frame(width: 200, height: 40)
        }}{outside}"#
    );
    let mut screen = Screen::open(&source, surface);
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    screen.frame();
    screen
}

fn open(digits: &str) -> Screen {
    open_in(digits, "", surface(300., 120.))
}

impl Screen {
    fn give_code(&mut self, input: Typed<'_>) -> Outcome<'static> {
        let rules = Segmented { clusters: letters, words: letters };
        let outcome = self.page.type_into(input, &rules, &Rows::default(), System::Linux, self.surface, &mut Host).unwrap();
        self.hear();
        Outcome { handled: outcome.handled, refused: outcome.refused, ..Outcome::default() }
    }

    fn code_key(&mut self, name: &str, flags: u32) -> Outcome<'static> {
        let letter = (name.len() == 1).then_some(name);
        self.give_code(Typed::Key { code: code(name).unwrap(), letter, flags })
    }

    fn code_keys(&mut self, names: &[&str]) {
        for name in names {
            assert!(self.code_key(name, 0).handled, "{name}");
        }
    }

    fn focus_code(&mut self) {
        let field = self.page.named_instance("code").unwrap();
        self.input(&[Touch::Focus(Some(field))]);
        assert!(self.edits());
    }

    fn focused_name(&mut self) -> &'static str {
        let focused = self.page.focused_identity();
        let nodes = self.page.session().instances();
        let is = |name| self.page.named_instance(name).map(|at| nodes[at as usize].identity) == focused;
        ["code", "name"].into_iter().find(|name| is(name)).unwrap_or_default()
    }

    fn first_cell(&mut self) -> f64 {
        let field = self.place("code");
        field.x + (field.width - 4. * SIDE - 3. * (STEP - SIDE)) / 2.
    }

    fn focused_cell(&mut self) -> Option<usize> {
        let start = self.first_cell();
        let (_, cell) = self.page.code_caret(None)?;
        Some(((cell.x - start) / STEP).round() as usize)
    }

    fn cells(&mut self) -> String {
        self.frame_at(self.now + 1.);
        let field = self.page.named_instance("code").unwrap();
        let shown = self.page.snapshot().unwrap();
        let cells = shown.display.drawing().unwrap().shown_code_cells(shown.session, field, self.now + 1.).unwrap();
        cells.iter().map(|&digit| if digit < 10 { char::from(b'0' + digit) } else { '_' }).collect()
    }

    fn click_code(&mut self, x: f64) {
        let field = self.place("code");
        let (x, y) = (self.first_cell() + x, field.y + field.height / 2.);
        self.tap(x, y);
    }

    fn spoken_code(&mut self) -> Vec<Told> {
        let field = self.page.named_instance("code").unwrap();
        self.spoken_rows().into_iter().filter(|row| row.instance == field).collect()
    }
}

#[test]
fn tab_and_arrows_walk_the_cells_and_leave_a_complete_code_by_its_submit() {
    let mut screen = open("12");
    screen.focus_code();
    assert_eq!(screen.focused_cell(), Some(2));
    for (key, flags, cell) in [("tab", 0, 3), ("tab", 0, 0), ("tab", 0, 1), ("tab", SHIFT, 0), ("left", 0, 3), ("right", 0, 0)] {
        assert!(screen.code_key(key, flags).handled);
        assert_eq!(screen.focused_cell(), Some(cell), "{key}");
    }
    assert!(screen.events.is_empty());
    screen.code_key("tab", SHIFT);
    screen.enter("4");
    assert_eq!(screen.focused_cell(), Some(2));
    screen.enter("3");
    assert_eq!(screen.events, ["edit type 124", "edit type 1234"]);
    screen.code_key("tab", 0);
    assert_eq!(screen.focused_cell(), Some(0));
    assert_eq!(screen.events.last().unwrap(), "submit 1234");
    assert!(!screen.code_key("tab", CONTROL).handled);
    screen.traverse(true);
    assert_eq!(screen.focused_name(), "name");
    screen.traverse(false);
    assert_eq!(screen.focused_name(), "code");
    assert_eq!(screen.focused_cell(), Some(3));
}

#[test]
fn backspace_empties_its_cell_and_steps_back_from_an_empty_one() {
    let mut screen = open("1234");
    screen.focus_code();
    screen.code_keys(&["left", "backspace"]);
    assert_eq!(screen.cells(), "12_4");
    assert_eq!(screen.focused_cell(), Some(1));
    screen.code_keys(&["right", "backspace"]);
    assert_eq!(screen.events, ["edit delete 124"]);
    assert_eq!(screen.focused_cell(), Some(1));
    screen.input(&[Touch::Focus(None)]);
    assert_eq!(screen.cells(), "12_4");
    assert_eq!(screen.focused_cell(), None);
    screen.focus_code();
    assert_eq!(screen.focused_cell(), Some(2));
    screen.enter("7");
    assert_eq!(screen.cells(), "1274");
    assert_eq!(screen.events, ["edit delete 124", "edit type 1274"]);
    screen.set("code", Input::Text("98"));
    assert_eq!(screen.cells(), "98__");
    assert_eq!(screen.focused_cell(), Some(2));
}

#[test]
fn other_keys_shake_the_focused_cell() {
    let mut screen = open("1234");
    screen.focus_code();
    screen.code_keys(&["left"]);
    for key in ["delete", "home", "up"] {
        assert!(screen.code_key(key, 0).refused, "{key}");
    }
    let start = screen.now;
    screen.frame_at(start);
    screen.frame_at(start + 0.05);
    let field = screen.page.named_instance("code").unwrap();
    let shown = screen.page.snapshot().unwrap();
    let sample = shown.display.drawing().unwrap().code_field(field).unwrap();
    assert_eq!(sample.shifts.iter().map(|shift| shift.0).collect::<Vec<_>>(), [2]);
    assert_ne!(sample.shift(2), 0.);
    assert_eq!(screen.cells(), "1234");
    for key in ["a", "x", "z", "backspace"] {
        assert!(!screen.code_key(key, COMMAND | CONTROL).refused, "{key}");
    }
    assert_eq!(screen.focused_cell(), Some(2));
    assert!(screen.events.is_empty());
    screen.code_key("escape", 0);
    assert!(!screen.edits());
}

#[test]
fn a_click_takes_the_cell_under_it() {
    for right_to_left in [false, true] {
        let place = Surface { right_to_left, ..surface(300., 120.) };
        let mut screen = open_in("1", r#".onTap { emit("around") }"#, place);
        screen.click_code(3. * STEP + SIDE / 2.);
        assert_eq!(screen.focused_cell(), Some(3));
        screen.code_keys(&["left"]);
        assert_eq!(screen.focused_cell(), Some(2));
        screen.code_keys(&["right"]);
        screen.enter("4");
        assert_eq!(screen.cells(), "1__4");
        assert_eq!(screen.focused_cell(), Some(1));
        assert_eq!(screen.events, ["edit type 14"]);
        screen.click_code(STEP + SIDE + 4.);
        assert_eq!(screen.focused_cell(), None);
        assert_eq!(screen.events, ["edit type 14", "around"]);
    }
}

#[test]
fn a_paste_takes_the_digits_of_a_message() {
    for text in ["12 34", "1 2 3 4\n", "验证码 1234，一分钟内有效", "⑩12-34"] {
        let mut screen = open("9");
        screen.focus_code();
        screen.give_code(Typed::Paste("123"));
        screen.give_code(Typed::Paste("12345"));
        assert!(screen.events.is_empty());
        screen.give_code(Typed::Paste(text));
        assert_eq!(screen.cells(), "1234");
        assert_eq!(screen.focused_cell(), Some(3));
        assert_eq!(screen.events, ["edit paste 1234", "submit 1234"], "{text}");
    }
}

#[test]
fn a_screen_reader_reads_and_takes_the_cells() {
    let mut screen = open("7");
    let rows = screen.spoken_code();
    let roles = rows.iter().map(|row| row.role).collect::<Vec<_>>();
    assert_eq!(roles, [ToldRole::Group, ToldRole::Field, ToldRole::Field, ToldRole::Field, ToldRole::Field]);
    let labels = rows.iter().map(|row| row.label.as_str()).collect::<Vec<_>>();
    assert_eq!(labels, ["Login code", "Digit 1 of 4", "Digit 2 of 4", "Digit 3 of 4", "Digit 4 of 4"]);
    let values = |rows: &[Told]| rows.iter().map(|row| row.value.clone()).collect::<Vec<_>>();
    assert_eq!(values(&rows), ["7", "7", "", "", ""]);
    let x = |frame: Frame| frame.x;
    assert_eq!(x(rows[2].frame) - x(rows[1].frame), STEP);
    assert!(rows.iter().all(|row| !row.is_focused));
    let field = screen.page.session().instances()[rows[3].instance as usize].identity;
    assert!(screen.page.focus_spoken(field, rows[3].part, screen.surface, &mut Host).unwrap());
    assert_eq!(screen.focused_cell(), Some(2));
    screen.enter("5");
    assert_eq!(screen.events, ["edit type 75"]);
    let after = screen.spoken_code();
    assert_eq!(values(&after), ["75", "7", "", "5", ""]);
    assert_eq!(after.iter().map(|row| row.is_focused).collect::<Vec<_>>(), [false, false, false, false, true]);
}

fn stage(code: &str, modifiers: &str) -> Screen {
    let source = format!("state code = \"{code}\"\nZStack(alignment: .topLeading) {{ CodeField(count: 2, code: $code){modifiers}.id(\"code\") }}.fillWidth().fillHeight()");
    let mut screen = Screen::open(&source, surface(140., 80.));
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    screen.frame_at(1.);
    screen
}

impl Screen {
    fn drawn_code(&self) -> (CodeFieldSample, Vec<TextLine>) {
        let page = self.page.snapshot().unwrap();
        let scene = page.display.drawing().unwrap();
        let fields = scene.commands.iter().filter_map(|command| match command.step {
            Step::Control { kind: Kind::CodeField, frame } => Some((command.instance, frame)),
            _ => None,
        });
        let [(field, frame)] = fields.collect::<Vec<_>>()[..] else { panic!() };
        let sample = scene.code_field(field).unwrap();
        let fills = StepFills::code_field(sample, &page, frame, |_| Ok(Label { block: 0, width: 8., height: 14., ascent: 11. })).unwrap();
        (sample.clone(), fills.list().text.to_vec())
    }
}

#[test]
fn digits_stand_where_the_rule_of_their_cells_places_them() {
    for (code, modifiers, top, ink) in [
        ("47", "", 0., "text"),
        ("4", "", 0., "text"),
        ("47", ".disabled(true)", 0., "secondary"),
        ("47", ".frame(width: 108, height: 60)", 10., "text"),
    ] {
        let screen = stage(code, modifiers);
        let page = screen.page.snapshot().unwrap();
        let theme = &page.layout.theme;
        let plates: Vec<_> = screen.fills().into_iter().map(|(shell, color)| (shell.frame, shell.radii, shell.smooth, color)).collect();
        let plate = |x| (Frame { x, y: top, width: SIDE, height: SIDE }, [10.; 4], true, theme.token("surface"));
        assert_eq!(plates, [plate(10.), plate(10. + STEP)], "{code} {modifiers}");
        let (sample, lines) = screen.drawn_code();
        let shown = sample.digits.iter().map(|digit| char::from(b'0' + digit.digit)).collect::<String>();
        assert_eq!(shown, code);
        let color = theme.token(ink).map(|part| (part * 255.).round() as u8);
        for (cell, line) in lines.iter().enumerate() {
            let place = [26. + cell as f32 * STEP as f32, top as f32 + 7. + 11.];
            assert_eq!([line.x, line.baseline, line.scale, line.opacity], [place[0], place[1], 1., 1.], "{code} {modifiers}");
            assert_eq!(line.tint.map(u32::to_be_bytes), Some(color));
        }
        assert_eq!(lines.len(), code.len());
    }
}

#[test]
fn digits_grow_and_shrink_around_their_own_middle() {
    let mut screen = stage("4", "");
    screen.set("code", Input::Text("7"));
    screen.frame_at(2.);
    screen.frame_at(2.1);
    let (sample, lines) = screen.drawn_code();
    let poses = [CodeDigitMotion::leaving(2.1 - 2., 1.), CodeDigitMotion::entering(2.1 - 2.)];
    let digits: Vec<_> = sample.digits.iter().map(|digit| (digit.cell, digit.digit, digit.pose)).collect();
    assert_eq!(digits, [(0, 4, poses[0]), (0, 7, poses[1])]);
    for (pose, [rise, scale, opacity]) in poses.into_iter().zip([[0., 0.32220324444681336, 0.3153568125725388], [1.576784062862694, 1.0244930882278218, 0.6846431874274612]]) {
        let found = [pose.rise, pose.scale, pose.opacity];
        assert!(found.iter().zip([rise, scale, opacity]).all(|(a, b)| (a - b).abs() < 1e-9), "{found:?}");
    }
    assert_eq!(lines.len(), 2);
    for (line, pose) in lines.iter().zip(poses) {
        let middle = [f64::from(line.x) + 4. * pose.scale, f64::from(line.baseline) - 4. * pose.scale];
        assert!(near(middle[0], 30., 1e-5) && near(middle[1], 14. + pose.rise, 1e-5), "{middle:?}");
        assert_eq!([line.scale, line.opacity], [pose.scale as f32, pose.opacity as f32]);
    }
}

#[test]
fn a_removed_code_cell_does_not_take_focus_from_another_field() {
    let mut screen = Screen::open(r#"
        state digits = 4
        state code = "1"
        VStack(spacing: 0) {
            CodeField(count: digits, code: $code).id("code")
            TextField("Name").frame(width: 200, height: 40).id("name")
        }
    "#, surface(300., 120.));
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    screen.frame();
    let old = screen.spoken_code();
    assert_eq!(old.len(), 5);
    let field = screen.page.session().instances()[old[4].instance as usize].identity;
    let name = screen.page.named_instance("name").unwrap();
    screen.input(&[Touch::Focus(Some(name))]);
    assert_eq!(screen.focused_name(), "name");
    screen.set("digits", Input::Int(2));
    screen.frame();
    assert_eq!(screen.spoken_code().len(), 3);
    assert!(!screen.page.focus_spoken(field, old[4].part, screen.surface, &mut Host).unwrap());
    assert_eq!(screen.focused_name(), "name");
    let remaining = screen.spoken_code();
    assert!(screen.page.focus_spoken(field, remaining[2].part, screen.surface, &mut Host).unwrap());
    assert_eq!(screen.focused_name(), "code");
}

#[test]
fn only_digits_are_typed_and_each_edit_is_told_once_with_its_binding() {
    let mut screen = Screen::open(
        r#"state code = ""
        VStack { CodeField(count: 4, code: $code).id("code").onChange { emit("changed", code, newValue.code, newValue.kind) } }"#,
        surface(300., 120.),
    );
    screen.focus_code();
    screen.enter("a");
    assert!(screen.events.is_empty());
    for (text, code) in [("7", "7"), ("8b", "78")] {
        screen.enter(text);
        assert_eq!(screen.take(), [format!("changed {code} {code} type")]);
    }
    for _ in 0..4 {
        screen.code_key("backspace", 0);
        screen.frame();
    }
    assert_eq!(screen.take(), ["changed 7 7 delete", "changed   delete"]);
}

#[test]
fn return_submits_only_a_complete_code() {
    let mut screen = open("");
    screen.focus_code();
    screen.write("12");
    screen.code_key("enter", 0);
    assert_eq!(screen.take(), ["edit type 1", "edit type 12"]);
    screen.write("34");
    assert_eq!(screen.take(), ["edit type 123", "edit type 1234", "submit 1234"]);
    screen.code_key("enter", 0);
    assert_eq!(screen.take(), ["submit 1234"]);
}

#[test]
fn a_paste_of_another_length_keeps_the_code_and_its_cell() {
    let mut screen = open("98");
    screen.focus_code();
    screen.code_keys(&["left", "left"]);
    for text in ["", "abc", "123", "12345", "12⑩3"] {
        screen.give_code(Typed::Paste(text));
    }
    assert!(screen.events.is_empty());
    screen.enter("7");
    assert_eq!(screen.events, ["edit type 78"]);
    for text in ["56-78", "５６-٧٨"] {
        screen.take();
        screen.give_code(Typed::Paste(text));
        assert_eq!(screen.events, ["edit paste 5678", "submit 5678"], "{text}");
    }
}

#[test]
fn an_input_method_composes_nothing_in_a_code() {
    for text in ["1", ""] {
        let mut screen = open("");
        screen.focus_code();
        screen.give_code(Typed::Marked { text: "1", start: 1, end: 1 });
        assert_eq!(screen.cells(), "____");
        screen.enter(text);
        assert_eq!(screen.cells(), format!("{text:_<4}"));
    }
}

#[test]
fn digits_of_every_script_fill_the_focused_cell() {
    let mut screen = open("");
    screen.focus_code();
    screen.write("1٢");
    assert_eq!(screen.take(), ["edit type 1", "edit type 12"]);
    screen.code_keys(&["left"]);
    screen.write("3");
    assert_eq!(screen.take(), ["edit type 13"]);
    screen.write("45");
    assert_eq!(screen.take(), ["edit type 134", "edit type 1345", "submit 1345"]);
    screen.code_keys(&["left"]);
    screen.write("6");
    assert_eq!(screen.take(), ["edit type 1365"]);
    screen.write("7");
    assert_eq!(screen.take(), ["edit type 1367", "submit 1367"]);
    screen.click_code(STEP + SIDE / 2.);
    screen.write("8");
    assert_eq!(screen.take(), ["edit type 1867"]);
    screen.code_keys(&["backspace"]);
    screen.write("9");
    assert_eq!(screen.take(), ["edit delete 187", "edit type 197"]);
    screen.code_key("a", COMMAND);
    screen.enter("x");
    assert!(screen.events.is_empty());
    screen.write("2");
    assert_eq!(screen.take(), ["edit type 1927"]);
}

#[test]
fn a_secret_code_tells_only_its_length() {
    let mut screen = Screen::open(
        r#"VStack { CodeField(count: 4).secretField("input").id("code").onChange { emit("changed", newValue.kind, newValue.length, newValue.code == nil) } }"#,
        surface(300., 120.),
    );
    screen.focus_code();
    screen.give_code(Typed::Paste("12 34"));
    assert_eq!(screen.take(), ["changed paste 4 true"]);
}

#[test]
fn the_caret_stands_in_the_drawn_cell_of_a_scaled_field() {
    for (modifiers, cell) in [
        (".offset(x: 6, y: 4)", Frame { x: 64., y: 4., width: 40., height: 40. }),
        (".scale(0.5)", Frame { x: 56., y: 10., width: 20., height: 20. }),
        (".scale(0.5).offset(x: 6, y: 4)", Frame { x: 62., y: 14., width: 20., height: 20. }),
    ] {
        let mut screen = stage("4", modifiers);
        screen.focus_code();
        assert_eq!(screen.page.code_caret(None), Some((1, cell)), "{modifiers}");
    }
}
