use crate::page::*;
use loom_compiler::{ActionOp, PropKey, Value, libraries::Libraries};
use loom_runtime::{environment::Environment, model::Trust, session::Event};

fn page(source: &str, trust: Trust) -> Page {
    Page::open(&compiled(source, &Libraries::standard()).unwrap().document, trust, &[], &[], Environment::default())
}

fn run(source: &str) -> Page {
    let mut page = page(&format!("{source}\nText(\"x\")"), Trust::App);
    page.handle("go", &[]);
    page
}

fn field(value: &Value, name: &str) -> Value {
    value.as_record().unwrap().get(name).cloned().unwrap_or(Value::Null)
}

fn item(value: &Value, index: usize) -> Value {
    value.as_list().unwrap()[index].clone()
}

#[test]
fn a_call_in_an_action_takes_a_trailing_comma() {
    let page = run(r#"state items = ["a", "b"]
state rec = ["list": [1, 2]]
on go() {
    items.append(
        "c",
    )
    items.remove(at: 0,)
    rec.list.append(3,)
    rec.list.remove(at: 0,)
    emit(
        "saved",
        count(items),
    )
    emit("done",)
}"#);
    assert_eq!(page.value("items"), list(["b", "c"]));
    assert_eq!(page.value("rec"), record([("list", list([2, 3]))]));
    assert_eq!(page.emitted(), [("saved".into(), vec![2.into()]), ("done".into(), vec![])]);
    assert_eq!(refusal("on go() { emit(\"saved\", 1,,) }\nText(\"\")"), "expected an expression");
}

#[test]
fn indexed_and_field_targets_take_every_change() {
    let page = run(r#"state items = [["id": 1, "n": 1, "on": false, "tags": ["a"]], ["id": 2, "n": 5, "on": true, "tags": []]]
state rec = ["on": false, "list": [1, 2], "total": 10]
state grid = [[1, 2], [3]]
on go() {
    items[0].n += 2
    items[0].n -= 1
    items[0].n *= 3
    items[1].on.toggle()
    items[0].on.toggle()
    items[0].tags.append("b")
    items[1].tags.append("x")
    items[0].tags.remove(at: 0)
    items[1].missing.append(7)
    rec.on.toggle()
    rec.total += 5
    rec.list.append(3)
    rec.list.remove(at: 0)
    grid[0].append(9)
    grid[1].remove(at: 0)
    items[0].tags.remove(at: 9)
}"#);
    let first = record([("id", 1.into()), ("n", 6.into()), ("on", true.into()), ("tags", list(["b"]))]);
    let second = record([("id", 2.into()), ("missing", list([7])), ("n", 5.into()), ("on", false.into()), ("tags", list(["x"]))]);
    assert_eq!(page.value("items"), list([first, second]));
    assert_eq!(page.value("rec"), record([("on", true.into()), ("list", list([2, 3])), ("total", 15.into())]));
    assert_eq!(page.value("grid"), list([list([1, 2, 9]), Value::list(vec![])]));
}

#[test]
fn indexed_targets_work_inside_action_functions_at_every_trust() {
    for trust in [Trust::App, Trust::User, Trust::Untrusted] {
        let mut page = page(
            r#"state sections = [["id": "a", "on": true, "exceptions": [["id": 1]]]]
func at(id) = findIndex(sections, s => s.id == id)
func add(id, rec) {
    let i = at(id)
    sections[i].exceptions.append(rec)
    sections[i].on.toggle()
}
on go() { add("a", ["id": 2]) }
Text("x")"#,
            trust,
        );
        page.handle("go", &[]);
        let section = item(&page.value("sections"), 0);
        assert_eq!(field(&section, "on"), false.into(), "{trust:?}");
        assert_eq!(field(&section, "exceptions"), list([1, 2].map(|id| record([("id", id.into())]))), "{trust:?}");
    }
}

#[test]
fn a_field_of_a_record_key_changes_that_entry_alone() {
    let page = run(r#"state rows = ["a": ["on": false, "n": 1], "b": ["on": false, "n": 5]]
on go() {
    rows["a"].on.toggle()
    rows["b"].n += 2
}"#);
    let row = |on: bool, n: i64| record([("on", on.into()), ("n", n.into())]);
    assert_eq!(page.value("rows"), record([("a", row(true, 1)), ("b", row(false, 7))]));
}

#[test]
fn a_missing_index_never_writes_to_the_whole_record() {
    let page = run(r#"state rows = ["a": ["on": false]]
state key = null
state list = [["on": false]]
state rec = ["on": false]
on go() {
    rows[key].on = true
    rows[null].on = true
    list[key].on = true
    list[null].on = true
    rec.on = true
}"#);
    let on = |on: bool| record([("on", on.into())]);
    assert_eq!(page.value("rows"), record([("a", on(false))]));
    assert_eq!(page.value("list"), list([on(false)]));
    assert_eq!(page.value("rec"), on(true));
}

#[test]
fn a_missing_index_reads_and_writes_the_empty_key() {
    let page = run(r#"state rows = ["": ["n": 1], "a": ["n": 7]]
state key = null
state read = 0
on go() {
    read = rows[key].n
    rows[key].n += 2
    rows[null].n += 4
    rows[""].n += 8
}"#);
    assert_eq!(page.value("read"), 1.into());
    let n = |n: i64| record([("n", n.into())]);
    assert_eq!(page.value("rows"), record([("", n(15)), ("a", n(7))]));
}

#[test]
fn an_awaited_value_is_written_to_a_field_and_to_the_empty_key() {
    let mut page = run(r#"import time
state rows = ["": ["on": false], "ready": false]
on go() {
    rows[null].on = await time.sleep(0)
    rows.ready = await time.sleep(0)
}"#);
    for now in 1..4 {
        page.session.step(&[Event::Clock(f64::from(now))]).unwrap();
    }
    assert_eq!(page.session.pending_awaits().len(), 0);
    assert_eq!(page.value("rows"), record([("", record([("on", true.into())])), ("ready", true.into())]));
}

#[test]
fn plain_targets_keep_their_own_operations() {
    let document = compile(
        r#"state n = 0
state flag = false
state list = [1]
state items = [["n": 1]]
state rec = ["a": 1]
Button("x") {
    n = 1
    n += 1
    flag.toggle()
    list.append(2)
    list.remove(at: 0)
    list[0] = 5
    items[0].n = 2
    rec.a = 3
}"#,
    );
    let count = |wanted: fn(&ActionOp) -> bool| document.actions.iter().flat_map(|action| &action.ops).filter(|op| wanted(op)).count();
    assert_eq!(count(|op| matches!(op, ActionOp::Toggle { .. })), 1);
    assert_eq!(count(|op| matches!(op, ActionOp::Append { .. })), 1);
    assert_eq!(count(|op| matches!(op, ActionOp::Remove { .. })), 1);
    assert_eq!(count(|op| matches!(op, ActionOp::SetIndex { .. })), 1);
    assert_eq!(count(|op| matches!(op, ActionOp::SetField { .. })), 2);
}

#[test]
fn an_item_is_removed_only_from_a_list_that_has_it() {
    let page = run("state out = []
on go() { out = [removeAt([1, 2, 3], 1), removeAt([1, 2], 5), removeAt([1, 2], -1), removeAt(\"ab\", 0), [4, 5].removeAt(0)] }");
    assert_eq!(page.value("out"), list([list([1, 3]), list([1, 2]), list([1, 2]), "ab".into(), list([5])]));
    let page = run("state items = [\"a\", \"b\", \"c\"]\non go() {\n    let at = 1\n    items.remove(at)\n}");
    assert_eq!(page.value("items"), list(["a", "c"]));
}

#[test]
fn own_functions_named_like_helpers_do_not_change_a_spread_or_a_removal() {
    let page = run(r#"state user = ["name": "Ann"]
state cart = [["id": 7, "notes": ["a", "b"]]]
func mergeRecord(base, patch) = [...base, ...patch]
func removeAt(list, id) = filter(list, x => x.id != id)
on go() {
    user = [...user, "age": 3]
    cart[0].notes.remove(at: 0)
}"#);
    assert_eq!(page.value("user"), record([("name", "Ann".into()), ("age", 3.into())]));
    assert_eq!(field(&item(&page.value("cart"), 0), "notes"), list(["b"]));
}

#[test]
fn a_local_variable_hides_the_state_of_the_same_name_from_every_change() {
    for change in ["flag.toggle()", "items.append(1)", "items.remove(0)", "items[0] = 1", "rows[0].on = true"] {
        for suspension in ["", "await time.sleep(1)\n"] {
            let message = refusal(&format!(
                r#"import time
state flag = false
state items = [0]
state rows = [["on": false]]
Button("Go") {{
    var flag = false
    var items = [2]
    var rows = [["on": false]]
    {suspension}{change}
}}"#
            ));
            assert!(message.contains("is a local var here"), "{change}: {message}");
        }
    }
}

#[test]
fn a_constant_that_hides_a_slot_cannot_be_changed() {
    let check = |source: String, expected: &str| {
        let message = refusal(&source);
        assert!(message.contains(expected), "{source}: {message}");
    };
    for change in ["x = 1", "x += 1", "x.toggle()", "x.append(1)", "x.remove(at: 0)", "x[0] = 1", "x.f = 1"] {
        for action in ["", "for i in [1] { emit(\"tick\") }\n "] {
            check(format!("state x = []\nButton(\"Go\") {{ {action}let x = x\n {change} }}"), "x is a let");
        }
    }
    check("state x = 0\nVStack {\n let x = 1\n Button(\"Go\") { x = 2 }\n}".into(), "x is a let");
    for change in ["x = 1", "x.append(1)"] {
        check(format!("state x = []\ncomponent Row(x) {{ Button(\"Go\") {{ {change} }} }}\nRow(x: 1)"), "pass $slot");
    }
    for change in ["x = 1", "x += 1", "x.append(1)", "x[0] = 1", "x.f = 1"] {
        for body in [
            format!("Button(\"Go\") {{ for x in [1] {{ {change} }} }}"),
            format!("Button(\"Go\") {{ for i, x in [1] {{ {change} }} }}"),
            format!("Button(\"Go\") {{ try {{ await time.sleep(1) }} catch x {{ {change} }} }}"),
            format!("func apply(x) {{ {change} }}\nButton(\"Go\") {{ apply(1) }}"),
        ] {
            check(format!("import time\nstate x = []\n{body}"), "x is a let");
        }
    }
    check("state progress = 0\nRect().onSwipeDrag { let progress = 1\n progress = 2 }".into(), "progress is a let");
}

#[test]
fn the_values_of_a_swipe_can_be_stored_in_slots_of_the_same_name() {
    for tick in ["", "for i in [1] { ticks += i }\n    "] {
        let mut page = Page::new(&format!(
            r#"state progress = 0
state phase = ""
state ticks = 0
Rect().onSwipeDrag(trailing: true) {{
    {tick}phase = phase
    progress = progress
    if phase == "ended" {{ progress *= 2 }}
}}"#
        ));
        let drag = record([("phase", "ended".into()), ("progress", (-0.25).into()), ("velocity", 0.0.into()), ("translation", (-20.0).into())]);
        page.session.step(&[Event::ActivateWith { instance: 0, property: PropKey::OnReveal as u16, arguments: &[input(&drag)] }]).unwrap();
        assert_eq!(page.value("phase"), "ended".into(), "{tick}");
        assert_eq!(page.value("progress"), (-0.5).into(), "{tick}");
    }
}

#[test]
fn slots_named_like_action_words_can_be_changed_and_the_words_still_act() {
    let page = run(r#"state animate = false
state emit = 1
state send = [1, 2]
state withAnimation = ["on": false]
state try = 2
on go() {
    animate.toggle()
    emit = 5
    send[0] += 3
    withAnimation.on = true
    try *= 4
}"#);
    let shown = ["animate", "emit", "send", "withAnimation", "try"].map(|name| page.value(name));
    assert_eq!(shown, [true.into(), 5.into(), list([4, 2]), record([("on", true.into())]), 8.into()]);
    let page = run(r#"state animate = 0
state failed = false
on go() {
    animate(0.2) { animate += 1 }
    withAnimation { animate += 1 }
    try { animate += 1 } catch { failed = true }
    emit("done", animate)
}"#);
    assert_eq!(page.value("animate"), 3.into());
    assert_eq!(page.value("failed"), false.into());
    assert_eq!(page.emitted(), [("done".into(), vec![3.into()])]);
}
