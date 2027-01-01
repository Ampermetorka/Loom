#![forbid(unsafe_code)]

use loom_compiler::libraries::Library;
use loom_tools::{check::Environment, runner};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

fn env_with_ui() -> Environment {
    let mut env = Environment::default();
    env.libraries.declare(
        Library::from_json(
            r#"{"name":"ui","functions":[{"name":"ui.pass","kind":"action","access":"user"}]}"#,
        )
        .unwrap(),
    );
    env
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "loom-runner-keys-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn ctrl_shortcuts_dispatch_aliases_and_modifiers_matching_portable_swift() {
    let dir = temp_dir("shortcuts");
    let path = dir.join("keys.loom");
    fs::write(
        &path,
        r#"state seen = []
state mods = []
state fieldText = ""
on key(name, modifiers, repeated) {
    seen = seen + [name]
    mods = modifiers
}
VStack {
    TextField("Name", text: $fieldText).id("name")
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "ctrl letter" {
    key("ctrl+k")
    expect(seen == ["k"])
    expect(mods == ["ctrl"])
}
test "ctrl f offers search alias first" {
    key("ctrl+f")
    expect(seen == ["search"])
    expect(mods == ["ctrl"])
}
test "ctrl r t and digits offer cmd alias first" {
    key("ctrl+r")
    key("ctrl+t")
    key("ctrl+1")
    expect(seen == ["cmdR", "cmdT", "cmd1"])
}
test "ctrl shift skips alias and includes shift modifier" {
    key("ctrl+shift+f")
    key("ctrl+shift+1")
    expect(seen == ["f", "1"])
    expect(mods == ["shift", "ctrl"])
}
test "ctrl editing shortcuts reach key only when not editing" {
    key("ctrl+a")
    key("ctrl+c")
    key("ctrl+x")
    key("ctrl+z")
    expect(seen == ["a", "c", "x", "z"])
}
test "ctrl editing shortcuts stay with focused field" {
    focus("name")
    key("ctrl+a")
    key("ctrl+c")
    key("ctrl+x")
    key("ctrl+z")
    expect(seen == [])
    key("ctrl+k")
    expect(seen == ["k"])
}
test "non ctrl chords and plain letters do not dispatch shortcuts" {
    key("k")
    key("1")
    key("shift+k")
    key("option+k")
    key("cmd+k")
    key("cmd+f")
    key("ctrl+option+k")
    key("ctrl+cmd+k")
    expect(seen == [])
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "7 passed, 0 failed", "{}", report.json());
}

#[test]
fn shortcuts_fall_back_on_ui_pass_and_tab_respects_ui_pass() {
    let dir = temp_dir("pass");
    let path = dir.join("pass.loom");
    fs::write(
        &path,
        r#"import ui
state seen = []
state picked = ""
on key(name, modifiers, repeated) {
    seen = seen + [name]
    if name == "search" || name == "cmd2" || (name == "tab" && modifiers == ["shift"]) {
        ui.pass()
    }
}
VStack {
    Button("One") { picked = "one" }.id("one")
    Button("Two") { picked = "two" }.id("two")
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "passed alias falls back to raw shortcut name" {
    key("ctrl+f")
    key("ctrl+2")
    expect(seen == ["search", "f", "cmd2", "2"])
}
test "tab stops when on key handles it and traverses when passed" {
    key("tab")
    expect(seen == ["tab"])
    key("space")
    expect(picked == "")
    key("shift+tab")
    expect(seen == ["tab", "space", "tab"])
    key("space")
    expect(picked == "two")
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &env_with_ui(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "2 passed, 0 failed", "{}", report.json());
}

#[test]
fn focused_field_routes_field_key_and_ctrl_shortcuts() {
    let dir = temp_dir("fieldkey");
    let path = dir.join("field.loom");
    fs::write(
        &path,
        r#"import ui
state draft = ""
state events = []
state keys = []
on fieldKey(name, id, send, modifiers) {
    if send {
        events = events + [name + ":" + id + ":send"]
    } else {
        events = events + [name + ":" + id + ":keep"]
    }
    if name == "search" || name == "cmdR" || name == "escape" {
        ui.pass()
    }
}
on key(name, modifiers, repeated) {
    keys = keys + [name]
    if name == "cmdR" {
        ui.pass()
    }
}
VStack {
    TextField("Draft", text: $draft).id("composer")
    Button("Next") { keys = keys + ["btn"] }.id("next")
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "fieldKey handles return shift return and ctrl return send flag" {
    focus("composer")
    key("return")
    key("shift+return")
    key("ctrl+return")
    expect(events == ["return:composer:send", "return:composer:keep", "return:composer:send"])
    expect(keys == [])
}
test "fieldKey handles tab and passes alias and escape to on key" {
    focus("composer")
    key("tab")
    expect(events == ["tab:composer:keep"])
    key("ctrl+f")
    expect(events == ["tab:composer:keep", "search:composer:keep"])
    expect(keys == ["search"])
    key("ctrl+r")
    expect(events == ["tab:composer:keep", "search:composer:keep", "cmdR:composer:keep", "r:composer:keep"])
    expect(keys == ["search", "cmdR"])
    key("escape")
    expect(keys == ["search", "cmdR", "escape"])
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &env_with_ui(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "2 passed, 0 failed", "{}", report.json());
}

#[test]
fn unsupported_keys_still_fail() {
    let dir = temp_dir("unsupported");
    let path = dir.join("plain.loom");
    fs::write(&path, "Text(\"ok\")\n").unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "f11" { key("f11") }"#,
    )
    .unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        report.summary().starts_with("0 passed, 1 failed"),
        "{}",
        report.json()
    );
    assert!(
        report.json().contains("unsupported key f11"),
        "{}",
        report.json()
    );
}

#[test]
fn focused_text_and_search_fields_edit_before_activating_controls() {
    let dir = temp_dir("edits");
    let path = dir.join("keys.loom");
    fs::write(
        &path,
        r#"state draft = ""
state query = "abc"
state fixed = "read only"
state changes = 0
state submits = 0
state active = false
state locked = false
VStack {
    TextField("Draft", text: $draft).id("draft").lineLimit(3).disabled(locked)
        .onTap { submits += 1 }.onChange { changes += 1 }
        .onFocus { active = focused }
    SearchField("Search", text: $query).id("search")
        .onTap { submits += 1 }.onChange { changes += 1 }
        .onFocus { active = focused }
    TextField("Readonly").id("fixed")
    TextField("Disabled", text: $fixed).disabled(true).id("disabled")
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "space stays with the field and return still submits" {
    focus("draft")
    key("space")
    expect(draft == "" && changes == 0 && submits == 0)
    key("return")
    key("ctrl+return")
    expect(submits == 2)
}
test "modified return inserts lines only in multiline fields" {
    type("draft", "hi")
    focus("draft")
    key("shift+return")
    key("option+return")
    expect(draft == "hi\n\n" && changes == 3 && submits == 0)
    focus("search")
    key("shift+return")
    expect(query == "abc" && submits == 1)
}
test "repeated delete removes a character once per change" {
    type("draft", "a👩‍💻")
    focus("draft")
    key("delete")
    expect(draft == "a")
    key("delete")
    key("delete")
    expect(draft == "" && changes == 3)
}
test "movement and selection persist between keys" {
    type("draft", "one two")
    focus("draft")
    key("ctrl+left")
    key("forwardDelete")
    expect(draft == "one wo")
    key("end")
    key("shift+left")
    key("shift+left")
    key("delete")
    expect(draft == "one ")
    key("ctrl+a")
    key("delete")
    expect(draft == "" && changes == 4)
}
test "focus changes reset the caret even for identical text" {
    type("draft", "abc")
    focus("draft")
    key("left")
    focus("search")
    focus("draft")
    key("delete")
    key("escape")
    expect(draft == "ab" && query == "abc" && !active)
}
test "escape clears search once and leaves focus" {
    focus("search")
    key("escape")
    expect(query == "" && changes == 1 && !active)
    focus("search")
    key("escape")
    expect(changes == 1 && !active)
}
test "read only and disabled fields cannot change the value" {
    focus("fixed")
    key("delete")
    focus("disabled")
    key("delete")
    expect(fixed == "read only" && changes == 0)
}
test "tab selects the new field and typing resynchronizes it" {
    type("draft", "hi")
    focus("draft")
    key("tab")
    key("delete")
    expect(query == "")
    key("shift+tab")
    type("draft", "!")
    key("delete")
    expect(draft == "hi")
}
test "movement preserves graphemes and explicit lines" {
    type("draft", "áb\n👩‍💻c")
    focus("draft")
    key("left")
    key("delete")
    expect(draft == "áb\nc")
    key("up")
    key("forwardDelete")
    expect(draft == "b\nc")
}
test "down moves one line and shift down selects to the next line" {
    type("draft", "ab\ncd\nef")
    focus("draft")
    key("ctrl+home")
    key("right")
    key("down")
    key("forwardDelete")
    expect(draft == "ab\nc\nef")
    key("up")
    key("shift+down")
    key("delete")
    expect(draft == "a\nef")
}
test "editing aliases and undo belong to the focused field" {
    type("draft", "abc")
    focus("draft")
    key("a")
    key("x")
    expect(draft == "")
    key("cmd+z")
    expect(draft == "abc")
    key("end")
    key("delete")
    focus("search")
    key("cmd+z")
    expect(query == "abc" && draft == "ab")
}
test "a field disabled after focus cannot submit" {
    focus("draft")
    set(locked: true)
    key("space")
    key("return")
    expect(!active && submits == 0)
}
"#,
    )
    .unwrap();
    let path = dir.join("priority.loom");
    fs::write(
        &path,
        r#"state draft = "abc"
state seen = []
on fieldKey(name, id, send, modifiers) {
    seen = seen + [name]
}
VStack {
    TextField("Draft", text: $draft).id("draft").lineLimit(3)
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "fieldKey and shortcut aliases take precedence over edits" {
    focus("draft")
    key("delete")
    key("shift+return")
    key("ctrl+f")
    expect(seen == ["delete", "return", "search"])
    expect(draft == "abc")
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "13 passed, 0 failed", "{}", report.json());
}

#[test]
fn leaving_a_field_reports_its_own_row_once() {
    let dir = temp_dir("leaving");
    let path = dir.join("fields.loom");
    fs::write(
        &path,
        r#"state rows = [["id":"first", "label":"A"], ["id":"second", "label":"B"], ["id":"third", "label":"C"]]
state hidden = false
state button = true
state removeOnFocus = false
state left = ""
state text = ""
func manyRows() = map(range(48), i => ["id": i, "label": "Item \(i)"])
VStack {
    Text("Active: \(focusedField)").id("active")
    ScrollView {
        LazyVStack(spacing: 0) {
            for row in rows key row.id {
                TextField(row.label, text: $text).frame(width: 200, height: 40).id("\(row.id)").onFocus {
                    emit("field", row.id, focused)
                    if !focused { left = row.label } else if removeOnFocus { rows = [] }
                }
            }
        }
    }.frame(width: 200, height: 120).id("feed").hidden(hidden)
    if button { Button("Ok") { emit("ok") }.id("ok") }
    TextField("Final", text: $text).id("final")
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "a move keeps focus but removal releases the old row" {
    focus("second")
    set(rows: [rows[1], rows[0], rows[2]])
    expect(left == "" && element("active").text == "Active: second")
    set(rows: [rows[1], rows[2]])
    expect(left == "B" && element("active").text == "Active: ")
    focus("third")
    type("third", "Hi")
    expect(text == "Hi" && element("active").text == "Active: third")
    expectEvent("field", args: ["second", false])
    expectEvent("field", args: ["third", false], count: 0)
}
test "a removed field reports the latest data for its key" {
    focus("second")
    set(rows: [["id":"second", "label":"Updated"], rows[0]])
    expect(left == "" && element("active").text == "Active: second")
    set(rows: [])
    expect(left == "Updated" && element("active").text == "Active: ")
    expectEvent("field", args: ["second", false])
}
test "a hidden parent releases its field" {
    focus("first")
    set(hidden: true)
    expect(left == "A" && element("active").text == "Active: ")
    set(hidden: false)
    expectEvent("field", args: ["first", false])
}
test "the focus action removes its own row" {
    set(removeOnFocus: true)
    focus("second")
    expect(left == "B" && element("active").text == "Active: ")
    expectEvent("field", args: ["second", true])
    expectEvent("field", args: ["second", false])
}
test "leaving the realized window" {
    set(rows: manyRows())
    focus("0")
    scroll(40, id: "feed")
    expect(!element("0").visible && element("0").exists)
    expectEvent("field", args: [0, false], count: 0)
    scroll(10000, id: "feed")
    expect(!element("0").exists)
    expect(element("active").text == "Active: ")
    scroll(-10000, id: "feed")
    focus("0")
    type("0", "Hi")
    expect(text == "Hi")
    expectEvent("field", args: [0, true], count: 2)
    expectEvent("field", args: [0, false])
}
test "a removed button is not a field" {
    focus("third")
    key("tab")
    expect(element("active").text == "Active: ")
    expectEvent("field", args: ["third", false])
    set(button: false)
    focus("final")
    expectEvent("field", args: ["third", false])
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "6 passed, 0 failed", "{}", report.json());
}

#[test]
fn disabling_a_focused_field_ends_editing_before_the_next_key() {
    let dir = temp_dir("disabled");
    let path = dir.join("fields.loom");
    fs::write(
        &path,
        r#"state words = "ab"
state rows = ["name", "other"]
state off = false
state waiting = false
state parent = false
VStack {
    Text("Active: \(focusedField)").id("active")
    Button("First") { emit("first") }
    for row in rows key row {
        TextField(row, text: $words).id(row).disabled(off).busy(waiting)
            .onFocus { emit("focus", row, focused) }.onTap { emit("submit") }
    }
    SearchField("Find", text: $words).id("search").disabled(off).onFocus { emit("focus", "search", focused) }
    TokenField("Person", text: $words, tokens: []).id("token").disabled(off).onFocus { emit("focus", "token", focused) }
    TimePicker(time: ["hours": 9, "minutes": 5]).id("time").disabled(off).onChange { }
    Button("Send") { emit("send") }.id("send").disabled(off)
    Button("Last") { emit("last") }
}.disabled(parent)
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "disabling a moved field ends editing once" {
    key("tab")
    key("tab")
    expect(element("active").text == "Active: name")
    set(rows: ["other", "name"])
    expectEvent("focus", args: ["name", false], count: 0)
    set(off: true)
    expect(element("active").text == "Active: ")
    expectEvent("focus", args: ["name", false])
    set(off: false)
    key("end")
    key("delete")
    key("return")
    expect(words == "ab")
    expectEvent("submit", count: 0)
    focus("name")
    key("end")
    key("delete")
    key("return")
    expect(words == "a")
    expectEvent("submit")
    expectEvent("focus", args: ["name", false])
}
test "a disabled search field leaves focus" {
    focus("search")
    set(off: true)
    set(off: false)
    expectEvent("focus", args: ["search", false])
}
test "a disabled token field leaves focus" {
    focus("token")
    set(off: true)
    set(off: false)
    expectEvent("focus", args: ["token", false])
}
test "Tab starts over after a disabled time picker returns" {
    focus("time")
    key("tab")
    key("return")
    expectEvent("send")
    focus("time")
    set(off: true)
    set(off: false)
    key("tab")
    key("return")
    expectEvent("first")
}
test "Tab continues from a disabled button" {
    focus("send")
    set(off: true)
    key("tab")
    key("return")
    expectEvent("last")
}
test "a disabled parent and a busy field keep editing open" {
    focus("name")
    set(parent: true)
    set(waiting: true)
    set(parent: false)
    set(waiting: false)
    key("end")
    key("delete")
    expect(words == "a")
    expectEvent("focus", args: ["name", false], count: 0)
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "6 passed, 0 failed", "{}", report.json());
}

#[test]
fn a_focus_change_reports_only_the_fields_that_gain_focus() {
    let dir = temp_dir("disabled-transfer");
    let path = dir.join("change.loom");
    fs::write(
        &path,
        r#"state words = "ab"
state off = false
state reject = false
state hide = false
state route = ""
VStack {
    Text("Active: \(focusedField)").id("active")
    TextField("First", text: $words).id("first")
        .onFocus {
            route += focused ? "first+" : "first-"
            if !focused { off = true }
        }
    TextField("Last", text: $words).id("last")
        .disabled(off || (reject && focusedField == "last"))
        .hidden(hide && focusedField == "last")
        .onFocus { route += focused ? "last+" : "last-" }
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "a blur handler closes the next field after it gains focus" {
    key("tab")
    key("tab")
    expect(element("active").text == "Active: ")
    expect(route == "first+first-last+last-")
    set(off: false)
    focus("last")
    expect(route == "first+first-last+last-last+")
}
test "a field disabled by focusedField never gains focus" {
    set(reject: true)
    focus("last")
    expect(element("active").text == "Active: ")
    expect(route == "")
}
test "a rejected hidden field leaves only the previous field" {
    set(reject: true, hide: true)
    focus("first")
    focus("last")
    expect(element("active").text == "Active: ")
    expect(route == "first+first-")
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "3 passed, 0 failed", "{}", report.json());
}

enum ParityStep {
    Key(&'static str),
    Focus(&'static str),
    SetBool(&'static str, bool),
    SetInt(&'static str, i64),
    SetDouble(&'static str, f64),
}

struct ParityHost;

impl loom_runtime::access::AccessHost for ParityHost {}

impl loom_runtime::layout::page::TextHost for ParityHost {
    fn text(
        &mut self,
        item: loom_runtime::layout::page::TextItem<'_>,
        max_width: f64,
    ) -> loom_runtime::layout::engine::TextAnswer {
        let columns = (max_width / 7.).floor().max(1.) as usize;
        let mut widest = 0usize;
        let mut lines = 0usize;
        for part in item.text.split('\n') {
            let count = part.chars().count();
            let rows = count.div_ceil(columns).max(1);
            widest = widest.max(count.min(columns));
            lines += rows;
        }
        if item.line_limit > 0 {
            lines = lines.min(item.line_limit as usize);
        }
        loom_runtime::layout::engine::TextAnswer {
            size: loom_runtime::layout::box_model::Size {
                width: (widest as f64 * 7.).min(max_width.max(0.)),
                height: lines as f64 * 16.,
            },
            reusable: true,
        }
    }

    fn field_prompt(
        &mut self,
        item: loom_runtime::layout::page::TextItem<'_>,
        width: f64,
        _: &loom_runtime::session::Session<'_>,
        _: &[loom_runtime::session::EvaluatedProperty],
    ) -> Option<loom_runtime::layout::engine::TextAnswer> {
        Some(self.text(item, width))
    }

    fn image(&mut self, _: &str) -> loom_runtime::layout::box_model::Size {
        loom_runtime::layout::box_model::Size::default()
    }
}

fn compile_bytes(source: &str) -> Vec<u8> {
    let env = Environment::default();
    let options = loom_compiler::Options {
        libraries: &env.libraries,
        trust: env.trust,
        prelude: env.prelude.as_ref(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let compiled = loom_tools::files::compile_file(source, &options, false).unwrap();
    compiled.document.encoded().unwrap()
}

fn page_slot(page: &loom_runtime::page::Page<'_>, name: &str) -> loom_runtime::model::SlotId {
    let session = page.snapshot().unwrap().session;
    let index = session
        .document()
        .slots
        .iter()
        .position(|slot| session.values().string(slot.name) == Ok(name))
        .unwrap_or_else(|| panic!("missing slot {name}"));
    loom_runtime::model::SlotId(index as u32)
}

fn page_id_instance(page: &loom_runtime::page::Page<'_>, id: &str) -> u32 {
    let snapshot = page.snapshot().unwrap();
    let session = snapshot.session;
    let values = session.values();
    session
        .instances()
        .iter()
        .enumerate()
        .find_map(|(index, item)| {
            let props = item.properties.slice(session.properties())?;
            let matched = props.iter().any(|prop| {
                prop.key == 48
                    && matches!(prop.value, loom_runtime::model::Value::String(text) if values.string(text) == Ok(id))
            });
            matched.then_some(index as u32)
        })
        .unwrap_or_else(|| panic!("missing instance #{id}"))
}

fn page_state_string(page: &loom_runtime::page::Page<'_>, name: &str) -> String {
    let slot = page_slot(page, name);
    let session = page.snapshot().unwrap().session;
    let value = session.state()[slot.0 as usize];
    loom_tools::runner::values::export(session.values(), value)
        .unwrap()
        .text()
}

fn run_on_page(bytes: &[u8], steps: &[ParityStep], slots: &[&str]) -> Vec<String> {
    use loom_runtime::{
        controls::{
            actions::Tap,
            batch::{Input as PageInput, TimedInput},
        },
        layout::box_model::Size,
        model::Trust,
        page::{Page, Surface},
        session::{Event, Input},
    };
    let mut surface = Surface {
        viewport: Size {
            width: 400.,
            height: 700.,
        },
        reduces_motion: true,
        ..Surface::default()
    };
    let mut page = Page::open_owned(bytes, Trust::App, &[], &[], surface, &mut ParityHost).unwrap();
    for step in steps {
        surface.now += 1.;
        match *step {
            ParityStep::Key(name) => {
                let event = match name {
                    "tab" => PageInput::Traverse { forward: true },
                    "shift+tab" => PageInput::Traverse { forward: false },
                    other => PageInput::Key(other),
                };
                let input = TimedInput {
                    time: surface.now,
                    event,
                };
                page.step_inputs(&[], &[input], surface, &mut ParityHost, |_, _, _| {
                    Tap::default()
                })
                .unwrap();
            }
            ParityStep::Focus(id) => {
                let target = page_id_instance(&page, id);
                let input = TimedInput {
                    time: surface.now,
                    event: PageInput::Focus(Some(target)),
                };
                page.step_inputs(&[], &[input], surface, &mut ParityHost, |_, _, _| {
                    Tap::default()
                })
                .unwrap();
            }
            ParityStep::SetBool(name, value) => {
                let slot = page_slot(&page, name);
                page.step(&[Event::Set(slot, Input::Bool(value))], &[], surface, &mut ParityHost)
                    .unwrap();
            }
            ParityStep::SetInt(name, value) => {
                let slot = page_slot(&page, name);
                page.step(&[Event::Set(slot, Input::Int(value))], &[], surface, &mut ParityHost)
                    .unwrap();
            }
            ParityStep::SetDouble(name, value) => {
                let slot = page_slot(&page, name);
                page.step(
                    &[Event::Set(slot, Input::Double(value))],
                    &[],
                    surface,
                    &mut ParityHost,
                )
                .unwrap();
            }
        }
    }
    slots
        .iter()
        .map(|name| page_state_string(&page, name))
        .collect()
}

fn format_test_case(name: &str, steps: &[ParityStep], slots: &[&str], expected: &[String]) -> String {
    let mut out = format!("test \"{name}\" {{\n");
    for step in steps {
        match *step {
            ParityStep::Key(key) => out.push_str(&format!("    key(\"{key}\")\n")),
            ParityStep::Focus(id) => out.push_str(&format!("    focus(\"{id}\")\n")),
            ParityStep::SetBool(slot, value) => out.push_str(&format!("    set({slot}: {value})\n")),
            ParityStep::SetInt(slot, value) => out.push_str(&format!("    set({slot}: {value})\n")),
            ParityStep::SetDouble(slot, value) => {
                out.push_str(&format!("    set({slot}: {value:?})\n"))
            }
        }
    }
    for (slot, value) in slots.iter().zip(expected) {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        if *slot == "$focusedField" {
            out.push_str(&format!(
                "    expect(element(\"active\").text == \"{escaped}\")\n"
            ));
        } else {
            out.push_str(&format!(
                "    expect(\"{slot}=\" + {slot} == \"{slot}={escaped}\")\n"
            ));
        }
    }
    out.push_str("}\n");
    out
}

fn assert_parity_matrix(
    tag: &str,
    source: &str,
    slots: &[&str],
    cases: &[(&str, Vec<ParityStep>)],
) {
    let bytes = compile_bytes(source);
    let mut fixture = String::new();
    for (name, steps) in cases {
        let expected = run_on_page(&bytes, steps, slots);
        fixture.push_str(&format_test_case(name, steps, slots, &expected));
    }
    let dir = temp_dir(tag);
    let path = dir.join("screen.loom");
    fs::write(&path, source).unwrap();
    fs::write(path.with_extension("test.loom"), &fixture).unwrap();
    let report = runner::run(&dir, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    let want = format!("{} passed, 0 failed", cases.len());
    assert_eq!(report.summary(), want, "{}\n{}", report.json(), fixture);
}

#[test]
fn hiding_controls_matches_runtime_page_across_all_hiding_mechanisms() {
    use ParityStep::*;
    let source = r#"state log = ""
state ownHidden = false
state parentHidden = false
state grandHidden = false
state ownOpacity = 1.0
state parentOpacity = 1.0
state page = 0
state loopPage = 0
state loopPages = ["p0", "p1"]
state fitsWidth = 400
state nestedFitsWidth = 400
state siblingHidden = false
state on = false
state level = 5.0
state toggleHidden = false
state sliderHidden = false
state removed = false
state selfHide = false
state selfFade = false
state selfPage = 0

VStack(spacing: 2) {
    Button("Accept") { log += "accept;" }.frame(width: 100, height: 18).id("accept")
    Button("Own") { log += "own;" }.frame(width: 100, height: 18).hidden(ownHidden).opacity(ownOpacity).id("own")
    VStack {
        HStack {
            Button("Inner") { log += "inner;" }.frame(width: 100, height: 18).id("inner")
            Text("Tapped").frame(width: 100, height: 18).onTap { log += "tapped;" }.id("tapped")
        }.hidden(parentHidden).opacity(parentOpacity)
    }.hidden(grandHidden)
    Pager(selection: page) {
        Button("Front") { log += "front;" }.frame(width: 100, height: 18).id("front")
        Button("Back") { log += "back;" }.frame(width: 100, height: 18).id("back")
    }.frame(width: 300, height: 18)
    Pager(selection: loopPage) {
        for item in loopPages key item {
            Button(item) { log += item + ";" }.frame(width: 100, height: 18).id(item)
        }
    }.frame(width: 300, height: 18)
    ViewThatFits {
        Button("Wide") { log += "wide;" }.frame(width: 360, height: 18).id("wide")
        Button("Short") { log += "short;" }.frame(width: 100, height: 18).id("short")
    }.frame(width: fitsWidth, height: 18)
    ViewThatFits {
        VStack {
            Button("NestWide") { log += "nestWide;" }.frame(width: 360, height: 18).id("nestWide")
        }
        VStack {
            Button("NestShort") { log += "nestShort;" }.frame(width: 100, height: 18).id("nestShort")
        }
    }.frame(width: nestedFitsWidth, height: 18)
    Button("Sibling") { log += "sibling;" }.frame(width: 100, height: 18).hidden(siblingHidden).id("sibling")
    Toggle(isOn: $on).onChange { log += "toggle:" + (on ? "1;" : "0;") }.hidden(toggleHidden).id("toggle")
    Slider(value: $level, min: 0, max: 10).frame(width: 100, height: 18).onChange { log += "slider;" }.hidden(sliderHidden).id("slider")
    if !removed {
        Button("Gone") { log += "gone;" }.frame(width: 100, height: 18).id("gone")
    }
    Button("SelfHide") { log += "selfHide;"; selfHide = true }.frame(width: 100, height: 18).hidden(selfHide).id("selfHide")
    Button("SelfFade") { log += "selfFade;"; selfFade = true }.frame(width: 100, height: 18).opacity(selfFade ? 0.0 : 1.0).id("selfFade")
    Pager(selection: selfPage) {
        Button("SelfPage") { log += "selfPage;"; selfPage = 1 }.frame(width: 100, height: 18).id("selfPage")
        Button("OtherPage") { log += "otherPage;" }.frame(width: 100, height: 18).id("otherPage")
    }.frame(width: 300, height: 18)
    Button("Last") { log += "last;" }.frame(width: 100, height: 18).id("last")
}
"#;

    let cases: Vec<(&str, Vec<ParityStep>)> = vec![
        (
            "hidden self clears keys and does not restore focus",
            vec![
                Focus("own"),
                Key("space"),
                SetBool("ownHidden", true),
                Key("space"),
                Key("return"),
                Key("enter"),
                SetBool("ownHidden", false),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden self resets tab to first and shift tab to last",
            vec![
                Focus("own"),
                SetBool("ownHidden", true),
                Key("shift+tab"),
                Key("return"),
                SetBool("ownHidden", false),
                Focus("own"),
                SetBool("ownHidden", true),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden parent clears button and tapped text",
            vec![
                Focus("inner"),
                Key("space"),
                SetBool("parentHidden", true),
                Key("space"),
                SetBool("parentHidden", false),
                Key("space"),
                Focus("tapped"),
                SetBool("parentHidden", true),
                Key("return"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden grandparent clears focus",
            vec![
                Focus("inner"),
                SetBool("grandHidden", true),
                Key("space"),
                SetBool("grandHidden", false),
                Key("space"),
                Key("shift+tab"),
                Key("space"),
            ],
        ),
        (
            "opacity zero self clears focus and does not restore",
            vec![
                Focus("own"),
                Key("space"),
                SetDouble("ownOpacity", 0.0),
                Key("space"),
                Key("return"),
                SetDouble("ownOpacity", 1.0),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "negative opacity self clears focus",
            vec![
                Focus("own"),
                SetDouble("ownOpacity", -0.5),
                Key("space"),
                Key("shift+tab"),
                Key("space"),
            ],
        ),
        (
            "small positive opacity keeps focus",
            vec![
                Focus("own"),
                SetDouble("ownOpacity", 0.01),
                Key("space"),
                Key("return"),
            ],
        ),
        (
            "opacity zero parent clears focus",
            vec![
                Focus("inner"),
                SetDouble("parentOpacity", 0.0),
                Key("space"),
                SetDouble("parentOpacity", 1.0),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "pager turning from page 0 to 1 clears focus and resets tab",
            vec![
                Focus("front"),
                Key("space"),
                SetInt("page", 1),
                Key("space"),
                Key("return"),
                Key("enter"),
                SetInt("page", 0),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "pager turning from page 0 to 1 resets shift tab",
            vec![
                Focus("front"),
                SetInt("page", 1),
                Key("shift+tab"),
                Key("return"),
            ],
        ),
        (
            "pager turning from page 1 back to 0 clears focus",
            vec![
                SetInt("page", 1),
                Focus("back"),
                Key("space"),
                SetInt("page", 0),
                Key("space"),
                Key("return"),
                SetInt("page", 1),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "pager with foreach transparent wrapper clears focus on turn",
            vec![
                Focus("p0"),
                Key("space"),
                SetInt("loopPage", 1),
                Key("space"),
                SetInt("loopPage", 0),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "viewThatFits wide to short clears focus and resets tab",
            vec![
                Focus("wide"),
                Key("space"),
                SetInt("fitsWidth", 320),
                Key("space"),
                Key("return"),
                SetInt("fitsWidth", 400),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "viewThatFits wide to short resets shift tab",
            vec![
                Focus("wide"),
                SetInt("fitsWidth", 320),
                Key("shift+tab"),
                Key("space"),
            ],
        ),
        (
            "viewThatFits short to wide clears focus",
            vec![
                SetInt("fitsWidth", 320),
                Focus("short"),
                Key("space"),
                SetInt("fitsWidth", 400),
                Key("space"),
                SetInt("fitsWidth", 320),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "viewThatFits keeps focus when same alternative still fits",
            vec![
                Focus("wide"),
                SetInt("fitsWidth", 380),
                Key("space"),
                Key("return"),
            ],
        ),
        (
            "viewThatFits nested vstack branch clears focus",
            vec![
                Focus("nestWide"),
                Key("space"),
                SetInt("nestedFitsWidth", 320),
                Key("space"),
                SetInt("nestedFitsWidth", 400),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "removed control clears focus and resets tab",
            vec![
                Focus("gone"),
                Key("space"),
                SetBool("removed", true),
                Key("space"),
                SetBool("removed", false),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "control hiding itself on press clears focus",
            vec![
                Focus("selfHide"),
                Key("space"),
                Key("space"),
                SetBool("selfHide", false),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "control fading itself on press clears focus",
            vec![
                Focus("selfFade"),
                Key("return"),
                Key("return"),
                SetBool("selfFade", false),
                Key("return"),
                Key("shift+tab"),
                Key("space"),
            ],
        ),
        (
            "control turning its own pager on press clears focus",
            vec![
                Focus("selfPage"),
                Key("space"),
                Key("space"),
                SetInt("selfPage", 0),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hiding another sibling keeps focus and skips hidden sibling on tab",
            vec![
                Focus("nestWide"),
                SetBool("siblingHidden", true),
                Key("space"),
                Key("tab"),
                Key("space"),
                SetBool("siblingHidden", false),
                Focus("nestWide"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden toggle clears focus and stops toggling",
            vec![
                Focus("toggle"),
                Key("space"),
                SetBool("toggleHidden", true),
                Key("space"),
                SetBool("toggleHidden", false),
                Key("space"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden slider clears focus and stops adjusting",
            vec![
                Focus("slider"),
                Key("right"),
                SetBool("sliderHidden", true),
                Key("right"),
                Key("left"),
                SetBool("sliderHidden", false),
                Key("right"),
                Key("tab"),
                Key("space"),
            ],
        ),
    ];

    assert_parity_matrix("parity-controls", source, &["log", "on", "level"], &cases);
}

#[test]
fn hiding_fields_matches_runtime_page_across_all_hiding_mechanisms() {
    use ParityStep::*;
    let source = r#"state words = "ab"
state route = ""
state log = ""
state banner = ""
state appeared = false
state ownHidden = false
state parentHidden = false
state ownOpacity = 1.0
state parentOpacity = 1.0
state page = 0
state loopPage = 0
state loopPages = ["lp0", "lp1"]
state fitsWidth = 400
state searchHidden = false
state tokenHidden = false
state timeHidden = false
state siblingHidden = false
state selfHideOnTap = false
state selfFadeOnTap = false
state selfRemoveOnTap = false
state mainRemoved = false
state selfPageOnTap = 0
state selfHideOnFocus = false
state blurHidesNext = false
state blurFadesNext = false
state blurPagesNext = false
state nextHidden = false
state nextOpacity = 1.0
state nextPage = 0

VStack(spacing: 2) {
    Text(focusedField).id("active")
    if banner == "closed" {
        Text("Closed").onAppear { appeared = true }
    }
    Button("First") { log += "first;" }.frame(width: 100, height: 18).id("first")
    VStack {
        if !mainRemoved {
            TextField("Main", text: $words).id("main").hidden(ownHidden).opacity(ownOpacity)
                .onFocus {
                    route += focused ? "main+;" : "main-;"
                    if !focused { banner = "closed" }
                    if focused && selfHideOnFocus { ownHidden = true }
                }
                .onTap {
                    log += "mainTap;"
                    if selfHideOnTap { ownHidden = true }
                    if selfFadeOnTap { ownOpacity = 0.0 }
                    if selfRemoveOnTap { mainRemoved = true }
                }
        }
    }.hidden(parentHidden).opacity(parentOpacity)
    Pager(selection: page) {
        TextField("Page0", text: $words).id("page0")
            .onFocus { route += focused ? "page0+;" : "page0-;" }
            .onTap {
                log += "page0Tap;"
                if selfPageOnTap > 0 { page = selfPageOnTap }
            }
        TextField("Page1", text: $words).id("page1")
            .onFocus { route += focused ? "page1+;" : "page1-;" }
            .onTap { log += "page1Tap;" }
    }.frame(width: 300, height: 24)
    Pager(selection: loopPage) {
        for item in loopPages key item {
            TextField(item, text: $words).id(item)
                .onFocus { route += item + (focused ? "+;" : "-;") }
        }
    }.frame(width: 300, height: 24)
    ViewThatFits {
        TextField("Wide", text: $words).frame(width: 360, height: 24).id("wideField")
            .onFocus { route += focused ? "wide+;" : "wide-;" }
            .onTap { log += "wideTap;" }
        TextField("Short", text: $words).frame(width: 100, height: 24).id("shortField")
            .onFocus { route += focused ? "short+;" : "short-;" }
            .onTap { log += "shortTap;" }
    }.frame(width: fitsWidth, height: 24)
    SearchField("Find", text: $words).id("search").hidden(searchHidden)
        .onFocus { route += focused ? "search+;" : "search-;" }
    TokenField("Person", text: $words, tokens: []).id("token").hidden(tokenHidden)
        .onFocus { route += focused ? "token+;" : "token-;" }
    TimePicker(time: ["hours": 9, "minutes": 5]).id("time").hidden(timeHidden).onChange { }
    Button("AfterTime") { log += "afterTime;" }.frame(width: 100, height: 18).id("afterTime")
    TextField("Sibling", text: $words).id("sibling").hidden(siblingHidden)
        .onFocus { route += focused ? "sib+;" : "sib-;" }
    TextField("From", text: $words).id("from")
        .onFocus {
            route += focused ? "from+;" : "from-;"
            if !focused {
                if blurHidesNext { nextHidden = true }
                if blurFadesNext { nextOpacity = 0.0 }
                if blurPagesNext { nextPage = 1 }
            }
        }
    Pager(selection: nextPage) {
        TextField("To", text: $words).id("to").hidden(nextHidden).opacity(nextOpacity)
            .onFocus { route += focused ? "to+;" : "to-;" }
        TextField("ToOther", text: $words).id("toOther")
            .onFocus { route += focused ? "toOther+;" : "toOther-;" }
    }.frame(width: 300, height: 24)
    Button("Last") { log += "last;" }.frame(width: 100, height: 18).id("last")
}
"#;

    let cases: Vec<(&str, Vec<ParityStep>)> = vec![
        (
            "hidden self field clears focusedField fires blur once and updates state",
            vec![
                Focus("main"),
                SetBool("ownHidden", true),
                SetBool("ownHidden", false),
                Key("return"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden parent field fires blur once and clears focusedField",
            vec![
                Focus("main"),
                SetBool("parentHidden", true),
                SetBool("parentHidden", false),
                Key("return"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "opacity zero self field fires blur once",
            vec![
                Focus("main"),
                SetDouble("ownOpacity", 0.0),
                SetDouble("ownOpacity", 1.0),
                Key("return"),
            ],
        ),
        (
            "opacity zero parent field fires blur once",
            vec![
                Focus("main"),
                SetDouble("parentOpacity", 0.0),
                SetDouble("parentOpacity", 1.0),
                Key("return"),
            ],
        ),
        (
            "positive opacity field keeps focus",
            vec![
                Focus("main"),
                SetDouble("ownOpacity", 0.05),
                Key("return"),
            ],
        ),
        (
            "pager page 0 to 1 blurs field once and stops submit",
            vec![
                Focus("page0"),
                SetInt("page", 1),
                Key("return"),
                SetInt("page", 0),
                Key("return"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "pager page 1 to 0 blurs field once",
            vec![
                SetInt("page", 1),
                Focus("page1"),
                SetInt("page", 0),
                Key("return"),
                SetInt("page", 1),
                Key("return"),
            ],
        ),
        (
            "pager with foreach blurs field once on turn",
            vec![
                Focus("lp0"),
                SetInt("loopPage", 1),
                SetInt("loopPage", 0),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "viewThatFits wide to short blurs field once and stops submit",
            vec![
                Focus("wideField"),
                SetInt("fitsWidth", 320),
                Key("return"),
                SetInt("fitsWidth", 400),
                Key("return"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "viewThatFits short to wide blurs field once",
            vec![
                SetInt("fitsWidth", 320),
                Focus("shortField"),
                SetInt("fitsWidth", 400),
                Key("return"),
                SetInt("fitsWidth", 320),
                Key("return"),
            ],
        ),
        (
            "viewThatFits keeps field focus when same branch fits",
            vec![
                Focus("wideField"),
                SetInt("fitsWidth", 380),
                Key("return"),
            ],
        ),
        (
            "hidden search field leaves focus once",
            vec![
                Focus("search"),
                SetBool("searchHidden", true),
                SetBool("searchHidden", false),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden token field leaves focus once",
            vec![
                Focus("token"),
                SetBool("tokenHidden", true),
                SetBool("tokenHidden", false),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hidden time picker leaves focus and resets tab order",
            vec![
                Focus("time"),
                SetBool("timeHidden", true),
                SetBool("timeHidden", false),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "field hiding itself on return fires blur once",
            vec![
                SetBool("selfHideOnTap", true),
                Focus("main"),
                Key("return"),
                Key("return"),
                SetBool("ownHidden", false),
                Key("return"),
            ],
        ),
        (
            "field fading itself on return fires blur once",
            vec![
                SetBool("selfFadeOnTap", true),
                Focus("main"),
                Key("return"),
                Key("return"),
                SetDouble("ownOpacity", 1.0),
                Key("return"),
            ],
        ),
        (
            "field removing itself on return fires blur once and clears focusedField",
            vec![
                SetBool("selfRemoveOnTap", true),
                Focus("main"),
                Key("return"),
                Key("return"),
                SetBool("mainRemoved", false),
                Key("return"),
            ],
        ),
        (
            "field turning its own pager on return fires blur once",
            vec![
                SetInt("selfPageOnTap", 1),
                Focus("page0"),
                Key("return"),
                Key("return"),
                SetInt("page", 0),
                Key("return"),
            ],
        ),
        (
            "field hiding itself inside onFocus true blurs itself once",
            vec![
                SetBool("selfHideOnFocus", true),
                Focus("main"),
                Key("return"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "blur handler hiding next field during tab blurs next once",
            vec![
                SetBool("blurHidesNext", true),
                Focus("from"),
                Key("tab"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "blur handler fading next field during tab blurs next once",
            vec![
                SetBool("blurFadesNext", true),
                Focus("from"),
                Key("tab"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "blur handler turning pager away from next field blurs next once",
            vec![
                SetBool("blurPagesNext", true),
                Focus("from"),
                Key("tab"),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "hiding sibling field keeps focus on active field",
            vec![
                Focus("main"),
                SetBool("siblingHidden", true),
                Key("return"),
            ],
        ),
    ];

    assert_parity_matrix(
        "parity-fields",
        source,
        &["route", "log", "banner", "appeared", "$focusedField"],
        &cases,
    );
}

#[test]
fn hiding_without_focused_field_slot_matches_runtime_page() {
    use ParityStep::*;
    let source = r#"state words = "ab"
state route = ""
state log = ""
state hide = false
state fade = false
state page = 0
state fitsWidth = 400
state showSecond = true

VStack(spacing: 2) {
    Button("First") { log += "first;" }.frame(width: 100, height: 18).id("first")
    TextField("One", text: $words).id("one").hidden(hide).opacity(fade ? 0.0 : 1.0)
        .onFocus { route += focused ? "one+;" : "one-;" }
        .onTap { log += "oneTap;" }
    if showSecond {
        TextField("Two", text: $words).id("two")
            .onFocus { route += focused ? "two+;" : "two-;" }
            .onTap { log += "twoTap;" }
    }
    Pager(selection: page) {
        TextField("P0", text: $words).id("p0").onFocus { route += focused ? "p0+;" : "p0-;" }
        TextField("P1", text: $words).id("p1").onFocus { route += focused ? "p1+;" : "p1-;" }
    }.frame(width: 300, height: 24)
    ViewThatFits {
        TextField("Wide", text: $words).frame(width: 360, height: 24).id("wide").onFocus { route += focused ? "wide+;" : "wide-;" }
        TextField("Short", text: $words).frame(width: 100, height: 24).id("short").onFocus { route += focused ? "short+;" : "short-;" }
    }.frame(width: fitsWidth, height: 24)
}
"#;

    let cases: Vec<(&str, Vec<ParityStep>)> = vec![
        (
            "no focusedField slot hidden self blurs once",
            vec![Focus("one"), SetBool("hide", true), Key("return")],
        ),
        (
            "no focusedField slot opacity zero blurs once",
            vec![Focus("one"), SetBool("fade", true), Key("return")],
        ),
        (
            "no focusedField slot pager turn blurs once",
            vec![Focus("p0"), SetInt("page", 1), Key("tab"), Key("space")],
        ),
        (
            "no focusedField slot fits switch blurs once",
            vec![
                Focus("wide"),
                SetInt("fitsWidth", 320),
                Key("tab"),
                Key("space"),
            ],
        ),
        (
            "no focusedField slot removing second focused field blurs second not first",
            vec![
                Focus("one"),
                Focus("two"),
                SetBool("showSecond", false),
                Key("return"),
            ],
        ),
    ];

    assert_parity_matrix("parity-no-slot", source, &["route", "log"], &cases);
}

#[test]
fn hiding_a_focused_field_stops_editing_and_prevents_unnotified_blur() {
    let dir = temp_dir("hidden-editing-and-reactive");
    let path = dir.join("fields.loom");
    fs::write(
        &path,
        r#"import ui
state words = "ab"
state hide = false
state fade = false
state parentHide = false
state page = 0
state fitsWidth = 400
state reactiveHide = false
state reactiveFade = false
state reactivePage = false
state reactiveRemove = false
state hideInFieldKey = false
state route = ""
state keys = []
state submits = 0

on fieldKey(name, id, send, modifiers) {
    if hideInFieldKey {
        hide = true
        ui.pass()
    } else {
        ui.pass()
    }
}

on key(name, modifiers, repeated) {
    if focusedField != "" {
        ui.pass()
    } else {
        keys = keys + [name]
    }
}

VStack {
    Text("Active: \(focusedField)").id("active")
    TextField("First", text: $words).id("first")
        .onFocus { route += focused ? "first+" : "first-" }
    VStack {
        TextField("Main", text: $words).id("main").lineLimit(3)
            .hidden(hide)
            .opacity(fade ? 0 : 1)
            .onFocus { route += focused ? "main+" : "main-" }
            .onTap { submits += 1 }
    }.hidden(parentHide)
    Pager(selection: reactivePage && focusedField == "paged" ? 1 : page) {
        TextField("Paged", text: $words).id("paged")
            .onFocus { route += focused ? "paged+" : "paged-" }
            .onTap { submits += 1 }
        TextField("Other", text: $words).id("other")
    }.frame(width: 300, height: 24)
    ViewThatFits {
        TextField("Wide", text: $words).frame(width: 360, height: 24).id("wide")
            .onFocus { route += focused ? "wide+" : "wide-" }
            .onTap { submits += 1 }
        TextField("Short", text: $words).frame(width: 100, height: 24).id("short")
    }.frame(width: fitsWidth, height: 24)
    TextField("ReactHide", text: $words).id("reactHide")
        .hidden(reactiveHide && focusedField == "reactHide")
        .onFocus { route += focused ? "rh+" : "rh-" }
    TextField("ReactFade", text: $words).id("reactFade")
        .opacity(reactiveFade && focusedField == "reactFade" ? 0 : 1)
        .onFocus { route += focused ? "rf+" : "rf-" }
    if !(reactiveRemove && focusedField == "reactRemove") {
        TextField("ReactRemove", text: $words).id("reactRemove")
            .onFocus { route += focused ? "rr+" : "rr-" }
    }
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "hidden field stops editing keys and passes keys to page" {
    focus("main")
    set(hide: true)
    key("end")
    key("delete")
    key("return")
    expect(words == "ab" && submits == 0 && element("active").text == "Active: ")
    expect(route == "main+main-")
    expect(keys == ["end", "delete", "return"])
    set(hide: false)
    key("delete")
    expect(words == "ab")
    focus("main")
    key("end")
    key("delete")
    key("return")
    expect(words == "a" && submits == 1 && route == "main+main-main+")
}
test "faded and parent hidden fields stop editing keys" {
    focus("main")
    set(fade: true)
    key("end")
    key("delete")
    key("shift+return")
    expect(words == "ab" && route == "main+main-")
    set(fade: false)
    focus("main")
    set(parentHide: true)
    key("end")
    key("delete")
    expect(words == "ab" && route == "main+main-main+main-")
}
test "pager turn stops editing keys and re-turning keeps unfocused" {
    focus("paged")
    set(page: 1)
    key("end")
    key("delete")
    key("return")
    expect(words == "ab" && submits == 0 && route == "paged+paged-")
    set(page: 0)
    key("delete")
    expect(words == "ab")
}
test "viewThatFits switch stops editing keys" {
    focus("wide")
    set(fitsWidth: 320)
    key("end")
    key("delete")
    key("return")
    expect(words == "ab" && submits == 0 && route == "wide+wide-")
    set(fitsWidth: 400)
    key("delete")
    expect(words == "ab")
}
test "reactive hidden without disabled never fires blur for rejected field" {
    set(reactiveHide: true)
    focus("reactHide")
    expect(element("active").text == "Active: " && route == "")
    focus("first")
    focus("reactHide")
    expect(element("active").text == "Active: " && route == "first+first-")
}
test "reactive opacity zero without disabled never fires blur for rejected field" {
    set(reactiveFade: true)
    focus("reactFade")
    expect(element("active").text == "Active: " && route == "")
    focus("first")
    focus("reactFade")
    expect(element("active").text == "Active: " && route == "first+first-")
}
test "reactive pager turn without disabled never fires blur for rejected field" {
    set(reactivePage: true)
    focus("paged")
    expect(element("active").text == "Active: " && route == "")
    focus("first")
    focus("paged")
    expect(element("active").text == "Active: " && route == "first+first-")
}
test "reactive removal never double blurs previous or unnotified field" {
    set(reactiveRemove: true)
    focus("reactRemove")
    expect(element("active").text == "Active: " && route == "")
    focus("first")
    focus("reactRemove")
    expect(element("active").text == "Active: " && route == "first+first-")
}
test "fieldKey hiding the focused field and passing stops editing and blurs once" {
    focus("main")
    set(hideInFieldKey: true)
    key("delete")
    expect(words == "ab" && route == "main+main-" && element("active").text == "Active: ")
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &env_with_ui(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "9 passed, 0 failed", "{}", report.json());
}


#[test]
fn typed_text_follows_the_rules_of_the_field() {
    let dir = temp_dir("typed-rules");
    let path = dir.join("typed.loom");
    fs::write(
        &path,
        r#"state name = ""
state note = ""
state query = ""
state code = ""
state digits = ""
state changes = 0
state length = 0
state rich = ""
state short = ""
state numbers = ""
state counted = ""
state searches = 0
VStack {
    TextField("Name", text: $name).id("name")
    TextField("Note", text: $note).id("note").lineLimit(3)
    SearchField("Search", text: $query).id("search")
    SearchField("Short", text: $short).id("short").limit(3)
    SearchField("Numbers", text: $numbers).id("numbers").allow("[0-9]+")
    SearchField("Counted", text: $counted).id("counted").onChange { searches += 1 }
    TextField("Code", text: $code).id("code").limit(4)
    TextField("Digits", text: $digits).id("digits").allow("[0-9]").onChange { changes += 1 }
    TextField("Pin").secretField("auth.pin").onChange { length = newValue.length }.id("pin")
    TextField("Rich", text: $rich).id("rich").rich(["transforms": false])
}
"#,
    )
    .unwrap();
    fs::write(
        path.with_extension("test.loom"),
        r#"test "one line drops line breaks" {
    type("name", "a\nb\nc")
    expect(name == "abc")
    type("search", "d\ne")
    expect(query == "d e")
}
test "a search field trims its value and keeps the typed text" {
    type("search", " ")
    expect(query == "")
    type("search", " b ")
    expect(query == "b")
    type("search", "c\n")
    expect(query == "b c")
}
test "a search field cuts and rejects after joining the lines" {
    type("short", "a\nbcd")
    expect(short == "a b")
    type("numbers", "1\n2")
    expect(numbers == "")
}
test "delete edits the typed text of a search field" {
    type("counted", "b ")
    focus("counted")
    key("delete")
    expect(counted == "b" && searches == 1)
}
test "typing after delete keeps what delete left" {
    type("counted", "b ")
    focus("counted")
    key("delete")
    type("counted", "c")
    expect(counted == "bc" && searches == 2)
}
test "delete after two types keeps the space" {
    type("counted", "b ")
    type("counted", "c")
    focus("counted")
    key("delete")
    expect(counted == "b" && searches == 3)
    type("counted", "d")
    expect(counted == "b d")
}
test "arrows move over the trailing space" {
    type("counted", "b ")
    focus("counted")
    key("left")
    key("forwardDelete")
    expect(counted == "b" && searches == 1)
    type("counted", "c")
    expect(counted == "bc")
}
test "delete before the trailing space" {
    type("counted", "b ")
    focus("counted")
    key("left")
    key("delete")
    expect(counted == "" && searches == 2)
}
test "delete in an empty search field does nothing" {
    focus("counted")
    key("delete")
    type("counted", " ")
    key("delete")
    expect(counted == "" && searches == 0)
}
test "several lines keep one break for each" {
    type("note", "a\nb\nc")
    expect(note == "a\nb\nc")
}
test "a rich field is left to the host editor" {
    type("rich", "a\nb")
    expect(rich == "a\nb")
}
test "limit cuts the text" {
    type("code", "123456")
    expect(code == "1234")
    type("code", "7")
    expect(code == "1234")
}
test "rejected text changes nothing" {
    type("digits", "12")
    type("digits", "x")
    expect(digits == "12" && changes == 1)
}
test "a secret field counts what the field keeps" {
    type("pin", "12\n34")
    expect(length == 4)
}
"#,
    )
    .unwrap();
    let report = runner::run(&dir, &env_with_ui(), None, None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(report.summary(), "14 passed, 0 failed", "{}", report.json());
}
