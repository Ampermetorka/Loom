use crate::page::*;
use loom_compiler::{Document, NodeKind, Value};
use loom_runtime::identity::InstanceId;

const ROWS: &str = r#"type KitRow { kind: string, id: string, title: string?, on: bool?, value: any?, hidden: bool? }
component Rows(rows: [KitRow]) {
    VStack(spacing: 0) {
        inline for r, i in rows {
            if r.hidden != true {
                if any(slice(rows, 0, i), x => x.hidden != true) { Divider() }
                if r.kind == "switch" {
                    if r.value == nil { Toggle(value: r.on ?? false).id(r.id) } else { BoundSwitch(value: r.value, id: r.id) }
                } else if r.kind == "text" {
                    Text(r.title).id(r.id)
                } else {
                    slot row(r) { }
                }
            }
        }
    }
}
component BoundSwitch(value, id) { HStack { Toggle(value: value) }.onTap { value = !value }.id(id) }"#;

fn kit(source: &str, prelude: &str) -> Document {
    built(source, Some(prelude), &[]).unwrap_or_else(|error| panic!("{}", error.message)).0.document
}

fn leaves(page: &Page) -> Vec<u8> {
    let instances = page.session.instances();
    let is_leaf = |at: usize| instances.iter().all(|other| other.parent != Some(at as u32));
    (0..instances.len()).filter(|&at| is_leaf(at) && instances[at].kind != NodeKind::Conditional as u8).map(|at| instances[at].kind).collect()
}

const TEXT: u8 = NodeKind::Text as u8;
const DIVIDER: u8 = NodeKind::Divider as u8;

#[test]
fn rows_unrolled_by_the_compiler_are_the_same_as_rows_written_out() {
    let unrolled = kit(
        r#"state flag = true
Rows(rows: [["kind": "switch", "id": "a", "on": flag], ["kind": "text", "id": "b", "title": "B"], ["kind": "text", "id": "c", "title": "C"]])"#,
        ROWS,
    );
    let written = kit(
        r#"state flag = true
VStack(spacing: 0) {
    Toggle(value: flag ?? false).id("a")
    Divider()
    Text("B").id("b")
    Divider()
    Text("C").id("c")
}"#,
        ROWS,
    );
    assert_eq!((unrolled.nodes.len(), unrolled.exprs.len()), (written.nodes.len(), written.exprs.len()));
    assert_eq!(unrolled.encoded().unwrap(), written.encoded().unwrap());
}

#[test]
fn a_field_of_a_record_carries_a_binding() {
    let mut page = Page::of(&kit(r#"state flag = true
Rows(rows: [["kind": "switch", "id": "a", "value": $flag]])"#, ROWS));
    page.tap("a");
    assert_eq!(page.value("flag"), false.into());
}

#[test]
fn the_locals_of_a_folded_branch_end_with_the_branch() {
    let mut page = Page::new(
        r#"state total = 0
VStack {
    inline for item in [["big": true]] {
        Button("Go") {
            if item.big {
                let step = 10
                total += step
            }
            let extra = 1
            total += extra
        }.id("go")
    }
}"#,
    );
    page.tap("go");
    assert_eq!(page.value("total"), 11.into());
}

#[test]
fn a_folded_branch_may_call_an_action_function() {
    let mut page = Page::new(
        r#"state flag = false
state log = []
func note(text) { log.append(text) }
component Row(value, id) {
    Button("Go") {
        if value != nil {
            let before = value
            value = !value
            note("\(id) was \(before)")
        } else {
            note("\(id) has no value")
        }
        let last = "after \(id)"
        log.append(last)
    }.id(id)
}
VStack {
    inline for r in [["id": "a", "value": $flag], ["id": "b"]] { Row(value: r.value, id: r.id) }
}"#,
    );
    page.tap("a");
    page.tap("b");
    assert_eq!(page.value("flag"), true.into());
    assert_eq!(page.value("log"), list(["a was false", "after a", "b has no value", "after b"]));
}

#[test]
fn separators_follow_the_rows_hidden_while_the_page_runs() {
    let mut page = Page::of(&kit(
        r#"state showFirst = false
Rows(rows: [["kind": "text", "id": "a", "title": "A", "hidden": !showFirst], ["kind": "text", "id": "b", "title": "B"], ["kind": "text", "id": "c", "title": "C"]])"#,
        ROWS,
    ));
    assert_eq!(leaves(&page), [TEXT, DIVIDER, TEXT]);
    page.set("showFirst", true);
    assert_eq!(leaves(&page), [TEXT, DIVIDER, TEXT, DIVIDER, TEXT]);
}

#[test]
fn a_custom_row_reaches_the_slot_of_the_caller() {
    let page = Page::of(&kit(
        r#"Rows(rows: [["kind": "text", "id": "a", "title": "A"], ["kind": "custom", "id": "b"]]) {
    slot row(r) { if r.id == "b" { Text("custom").id("custom") } }
}"#,
        ROWS,
    ));
    assert!(page.find("custom").is_some());
    assert_eq!(leaves(&page), [TEXT, DIVIDER, TEXT]);
}

#[test]
fn an_optional_field_takes_a_choice_with_nil() {
    let source = "state named = false\nRows(rows: [[\"kind\": \"text\", \"id\": \"a\", \"title\": named ? \"Named\" : nil]])";
    assert!(Page::of(&kit(source, ROWS)).find("a").is_some());
}

#[test]
fn types_of_the_prelude_leave_other_documents_unchanged() {
    let inset = "component Inset() { VStack(spacing: 0) { content } }";
    let source = r#"state count = 2
component Pair(a, b) { HStack { Text(a); Text(b.title) } }
Inset { Pair(a: "x", b: ["title": "y"]); Text(count > 1 ? "many" : "one") }"#;
    let [typed, untyped] = [&format!("{ROWS}\n{inset}"), inset].map(|prelude| kit(source, prelude).encoded().unwrap());
    assert_eq!(typed, untyped);
}

fn rows(page: &Page) -> Vec<(InstanceId, Value)> {
    let parent = page.kinds(NodeKind::ForEach)[0] as u32;
    let rows = page.session.instances().iter().filter(|instance| instance.parent == Some(parent));
    rows.map(|row| (row.identity, read(page.session.values(), row.row_key.unwrap()))).collect()
}

fn keys(rows: &[(InstanceId, Value)]) -> Vec<Value> {
    rows.iter().map(|(_, key)| key.clone()).collect()
}

fn mark(fields: &[(&str, Value)]) -> Value {
    Value::Record(loom_compiler::Record::from_pairs(fields.iter().map(|(key, value)| ((*key).into(), value.clone()))))
}

#[test]
fn a_record_with_an_id_keeps_its_row_when_other_fields_change() {
    let mut page = Page::trusted("state marks = []\nZStack { for m in marks { Rect().frame(width: 4, height: 4).offset(x: m.x, y: 0).animation(0.2) } }");
    let marks = |marks: [(i64, f64); 2]| list(marks.map(|(id, x)| mark(&[("id", id.into()), ("x", x.into())])));
    page.set("marks", marks([(7, 1.0), (9, 2.0)]));
    let before = rows(&page);
    assert_eq!(keys(&before), [7.into(), 9.into()]);
    page.set("marks", marks([(9, 5.0), (7, 3.0)]));
    assert_eq!(rows(&page), [before[1].clone(), before[0].clone()]);
}

#[test]
fn moved_rows_take_repeated_keys_in_their_first_order() {
    let mut page = Page::trusted("state items = []\nVStack { for item in items key item { Text(item) } }");
    let mut update = |items: &[i64]| {
        page.set("items", list(items.iter().copied()));
        let rows = rows(&page);
        assert_eq!(keys(&rows), items.iter().map(|&item| item.into()).collect::<Vec<_>>());
        rows.into_iter().map(|(identity, _)| identity).collect::<Vec<_>>()
    };
    let original = update(&[9, 1, 2, 1, 3, 1, 2]);
    let moved = update(&[9, 2, 1, 1, 2, 2]);
    assert_eq!(moved[..5], [0, 2, 1, 3, 6].map(|old| original[old]));
    assert!(!original.contains(&moved[5]));
    let appended = update(&[9, 2, 1, 1, 2, 2, 7]);
    assert_eq!(appended[..6], moved);
    assert_eq!(update(&[9]), original[..1]);
}

#[test]
fn rows_without_an_id_are_known_by_their_place() {
    let mut page = Page::trusted("state marks = []\nZStack { for m in marks { Image(m.n).frame(width: 4, height: 4).offset(x: m.x, y: m.y) } }");
    page.set("marks", list([mark(&[("n", "a".into()), ("x", 1.0.into()), ("y", 0.0.into())])]));
    let before = rows(&page);
    assert_eq!(keys(&before), [0.into()]);
    page.set("marks", list([mark(&[("n", "a".into()), ("x", 10.0.into()), ("y", 4.0.into())])]));
    assert_eq!(rows(&page), before);
    let mut page = Page::trusted("state names = []\nVStack { for name in names { Text(name) } }");
    page.set("names", list(["a", "b"]));
    let before = rows(&page);
    page.set("names", list(["c", "b"]));
    assert_eq!(rows(&page), before);
    assert_eq!(keys(&before), [0.into(), 1.into()]);
}

#[test]
fn rows_that_can_be_moved_are_known_by_their_value() {
    let mut page = Page::trusted("state tabs = []\nHStack { for t in tabs { Text(t.title) }.onMove { tabs = tabs } }");
    page.set("tabs", list(["A", "B"].map(|title| mark(&[("title", title.into())]))));
    let before = rows(&page);
    page.set("tabs", list(["B", "A"].map(|title| mark(&[("title", title.into())]))));
    assert_eq!(rows(&page), [before[1].clone(), before[0].clone()]);
}

#[test]
fn a_loop_over_a_record_needs_no_key_and_keeps_its_rows() {
    for kind in ["Counts", "record", "[string: int]"] {
        let source = format!(
            "type Counts {{ a: int, b: int }}\nstate counts: {kind} = [\"a\": 1, \"b\": 2]\nVStack {{ for entry in counts {{ Text(\"\\(entry.value)\").transition(.opacity) }} }}"
        );
        let warnings = built(&source, None, &[]).unwrap().0.warnings;
        assert!(!warnings.iter().any(|warning| warning.message.contains("without an id field")), "{kind}");
    }
    let mut page = Page::new(
        r#"type Message { title: string }
state messages: [string: Message] = ["b": ["title": "Bee"]]
on add() { messages["a"] = ["title": "Ant"] }
VStack { for entry in messages { Text(entry.value.title) } }"#,
    );
    let bee = rows(&page)[0].0;
    page.handle("add", &[]);
    assert_eq!(page.texts(), ["Ant", "Bee"]);
    assert_eq!(rows(&page)[1].0, bee);
}

#[test]
fn an_action_loops_at_the_limit_of_its_locals_and_may_be_named_entries() {
    let locals: String = (0..252).map(|n| format!("let a{n} = {n}\n")).collect();
    let mut page = Page::new(&format!("state out = 0\non run() {{\n{locals}for i in [1, 2] {{ out += i }}\n}}\nText(\"\\(out)\")"));
    page.handle("run", &[]);
    assert_eq!(page.texts(), ["3"]);
    let mut page = Page::new("state out = 0\nfunc entries(value) { out = value }\non run() { entries(3) }\nText(\"\\(out)\")");
    page.handle("run", &[]);
    assert_eq!(page.texts(), ["3"]);
}

#[test]
fn a_changed_value_needs_an_action_and_is_no_tap() {
    let page = Page::trusted("state a = 0\nText(\"x\").onChange(of: a) { a = 0 }");
    let instance = page.session.instances()[page.kinds(NodeKind::Text)[0]];
    let properties = instance.properties.slice(page.session.properties()).unwrap();
    assert!(properties.iter().all(|property| property.key != loom_compiler::PropKey::OnTap as u16));
    refusal("state a = 0\nText(\"x\").onChange(of: a)");
}

#[test]
fn rows_take_the_first_free_row_of_their_key_through_random_edits() {
    let mut seed = 7_u64;
    let mut below = |bound: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % bound
    };
    for key in ["r", "r.id", "[r.id, 1]"] {
        let mut page = Page::trusted(&format!("state items = []\nVStack {{ for r in items key {key} {{ Text(r.label) }} }}"));
        let mut items: Vec<Value> = vec![];
        let mut before = vec![];
        for step in 0..400 {
            for _ in 0..=below(3) {
                let at = below(items.len() + 1);
                match below(4) {
                    0 if at < items.len() => drop(items.remove(at)),
                    1 if at < items.len() => {
                        let moved = items.remove(at);
                        items.insert(below(items.len() + 1), moved);
                    }
                    _ if items.len() < 12 => items.insert(at, mark(&[("id", (below(6) as i64).into()), ("label", ["a", "b"][below(2)].into())])),
                    _ => items.truncate(at),
                }
            }
            page.set("items", Value::list(items.clone()));
            let after = rows(&page);
            assert_eq!(after.len(), items.len(), "{key} {step}");
            let mut free: Vec<(InstanceId, Value)> = before;
            for (identity, key_of_row) in &after {
                match free.iter().position(|(_, known)| known == key_of_row) {
                    Some(at) => assert_eq!(free.remove(at).0, *identity, "{key} {step}"),
                    None => assert!(free.iter().all(|(other, _)| other != identity), "{key} {step}"),
                }
            }
            before = after;
        }
    }
}
