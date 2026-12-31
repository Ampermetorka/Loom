use crate::page::*;
use loom_compiler::{Document, NodeKind, PropKey, PropValue, Value};
use std::collections::BTreeSet;

const CARD: &str = r#"component Card(title, note = "", open = false) {
  VStack(spacing: 4) {
    HStack { Image("star") Text(title).bold() }
    if open { Text(note) } else { Rect().frame(height: 1) }
    Text(title + note)
  }
}"#;

fn document(source: &str) -> Document {
    built(source, None, &[]).unwrap_or_else(|error| panic!("{}: {source}", error.message)).0.document
}

fn same_as_separate(component: &str, view: &str, before: &str) {
    let name = component.split([' ', '(']).nth(1).unwrap();
    let use_of = format!("{name}(");
    let parts: Vec<_> = view.split(&use_of).collect();
    assert!(parts.len() > 2, "{view}");
    let twins: String = (1..parts.len()).map(|n| component.replace(&format!("component {name}("), &format!("component {name}{n}(")) + "\n").collect();
    let source = format!("{before}\n{component}\n{twins}\n");
    let separate: String = parts.iter().enumerate().map(|(n, part)| if n == 0 { part.to_string() } else { format!("{name}{n}({part}") }).collect();
    let [repeated, separate] = [view, &separate].map(|view| document(&format!("{source}{view}")));
    assert_eq!(repeated.nodes, separate.nodes, "{view}");
    assert_eq!(repeated.exprs, separate.exprs, "{view}");
    assert_eq!(repeated.actions, separate.actions, "{view}");
    assert_eq!((repeated.root, &repeated.meta), (separate.root, &separate.meta), "{view}");
}

#[test]
fn every_use_of_a_component_gives_the_nodes_of_its_own_copy() {
    let pair = "component Pair(value) {\n  let sum = value + count\n  Text(sum)\n  Text(sum * 2)\n  Text(\"end\")\n  Text(\"more\")\n}";
    let named = "component Named(title) {\n  VStack { Text(title) Text(\"label\") TextField(text: $name) }\n}";
    let reader = "component Reader(title) { VStack { Text(title) Text(item) Text(\"end\") Text(\"more\") } }";
    let picker = "component Picker(value, label) {\n  VStack { Toggle(value: $value) Text(label(1)) Text(label(2)) Rect().frame(height: 1) }\n}";
    let frame = "component Frame(title) { VStack { Text(title) Text(\"line\") content Text(\"end\") } }";
    let counter = r#"component Counter(title) {
  VStack { Text(title) Text("b") Text("tap").onTap(exclusive: true) { count += 1 } Text("loop").onTap { for step in [1, count] { count += step } } }
}"#;
    let outer = "component Outer(title) { Card(title).padding(2) }";
    for (component, view, before) in [
        (CARD, r#"VStack { Card("a") Card("a") Card("a", note: "b") Card("a", note: "b", open: true) }"#, ""),
        (CARD, r#"VStack { Card("a").padding(8).opacity(0.5) Card("a") Card("a").margin(3) }"#, ""),
        (outer, r#"VStack { Outer("a").opacity(0.5) Outer("a") Card("a") Outer("a") }"#, CARD),
        (
            pair,
            "VStack {
  Pair(count).padding(8) Pair(count) Pair(count).padding(2)
  for item in [1, count] { VStack { Pair(count) Pair(item) for other in [2, count] { Pair(count) Pair(item) } } }
}",
            "state count = 1",
        ),
        (
            named,
            r#"VStack { Named("a").onChange { count += 1 } Named("a") Named("a").onFocus { count = 0 } }"#,
            "state name = \"\"\nstate count = 0",
        ),
        (
            CARD,
            "VStack {
  for item in items { VStack { Card(item.title) Card(item.title) } }
  for item in items { let note = item.note Card(item.title, note: note) }
  for other in items { for item in items { Card(item.title) } }
  for row, item in items { Card(item.title) }
}",
            r#"state items = [["title": "a", "note": "b"]]"#,
        ),
        (
            reader,
            r#"VStack {
  for item in items { VStack { Reader("a") Reader("a") } }
  for first, second in items { let item = second VStack { Reader("a") } }
  for item in items { let first = item + "b" VStack { Reader("a") Text(first) } }
  Reader("a")
}"#,
            "state items = [\"a\"]\nstate item = \"state\"",
        ),
        (CARD, r#"VStack { Card(1) Card("1") Card(1.0) Card(true) Card(null) Card("e\u{301}") Card("\u{e9}") }"#, ""),
        (
            picker,
            "VStack {
  Picker($first, label: x => x + count)
  Picker($first, label: y => y + count)
  Picker($second, label: y => y + count)
  Picker($first, label: y => y + y)
}",
            "state first = false\nstate second = true\nstate count = 1",
        ),
        (CARD, r#"VStack { Card("a") inline for item in ["a", "b", "a"] { Card(item) } Card("b") }"#, ""),
        (frame, r#"VStack { Frame("a") { Text("b") } Frame("a") { Text("c") } Frame("a") Frame("a") }"#, ""),
        (counter, r#"VStack { Counter("a") Counter("a") Counter("a") }"#, "state count = 0"),
    ] {
        same_as_separate(component, view, before);
    }
}

#[test]
fn a_component_of_a_module_works_at_another_depth_of_a_loop() {
    let module = r#"export component Pair(value) { let next = value + count("a") let sum = str(value) + "b" VStack { Text(next) Text(sum) Text("c") } }"#;
    let source = r#"import "./pair.loom"
state number = 1
VStack { Pair(number) for item in [number, 2] { VStack { Pair(number) for other in [number] { Pair(number) } } } }"#;
    let document = built(source, None, &[("./pair.loom", module)]).unwrap().0.document;
    let depths: Vec<_> = document.nodes.iter().filter(|node| node.kind == NodeKind::Bind).map(|node| node.locals).collect();
    assert_eq!(depths, [0, 2, 4]);
    let shown: std::collections::HashSet<_> = document.nodes.iter().filter(|node| node.kind == NodeKind::Text).filter_map(|node| node.prop(PropKey::Text)).collect();
    assert_eq!(shown.len(), 7);
}

#[test]
fn a_hidden_branch_that_only_holds_a_copy_still_reports_its_arguments() {
    for argument in ["title", "[title]", "str(title)", "title == \"b\"", "count([title])"] {
        let source = format!(
            r#"component Card(title) {{ VStack {{ Text(str(title)) Text("b") Text("c") }} }}
component Row(isOpen, title) {{ VStack {{ if isOpen {{ Card({argument}) }} else {{ Text("closed") }} }} }}
VStack {{ Card({}) Row(true, "a") "#,
            argument.replace("title", "\"a\"")
        );
        document(&format!("{source}Row(false, \"b\") }}"));
        let message = refusal(&format!("{source}Row(false, missing) }}"));
        assert!(message.contains("missing"), "{argument}: {message}");
    }
}

#[test]
fn long_arguments_that_differ_at_the_end_are_told_apart() {
    let long = |last: usize| {
        let numbers: Vec<_> = (0..1200).map(|n| n.to_string()).chain([format!("{last} + count")]).collect();
        format!("[{}]", numbers.join(", "))
    };
    let numbers = r#"component Numbers(items) { VStack { Text(items[1200]) Text("b") Text("c") Text(count(items)) } }"#;
    let [one, two] = [1, 2].map(long);
    same_as_separate(numbers, &format!("VStack {{ Numbers({one}) Numbers({two}) Numbers({one}) }}"), "state count = 1");
    let document = document(&format!(
        "state count = 1\n{numbers}\ncomponent Outer(items) {{ VStack {{ Numbers(items) Numbers(items) }} }}\nVStack {{ Outer({one}) Outer({two}) }}"
    ));
    let last: Vec<_> = [0, 5, 11, 16].iter().map(|&at| document.nodes[at].prop(PropKey::Text)).collect();
    assert!(matches!(last[0], Some(PropValue::Expr(_))));
    assert_eq!((last[0], last[2]), (last[1], last[3]));
    assert_ne!(last[0], last[2]);
}

#[test]
fn a_place_in_the_source_names_its_own_use() {
    let source = r#"component Title(text) { Text(text) }
component Card(title) {
  VStack { Title(title) Text("b") Text("c") Text("d") }
}
VStack {
  Card("a")
  Card("a")
}"#;
    let (compiled, map) = built(source, None, &[]).unwrap();
    let (document, symbols) = (compiled.document, compiled.symbols.unwrap());
    assert_eq!(document.nodes.len(), 11);
    let title = PropValue::Constant("a".into());
    let titles: Vec<_> = (0..11).filter(|&at| document.nodes[at as usize].props.iter().any(|prop| prop.value == title)).collect();
    let chains: Vec<Vec<_>> = titles
        .iter()
        .map(|node| {
            let calls = std::iter::successors(symbols.node_calls.get(node).copied(), |&at| symbols.calls[at as usize].parent);
            calls.map(|at| symbols.calls[at as usize].site.line).collect()
        })
        .collect();
    assert_eq!(chains, [[3, 6], [3, 7]]);
    assert_eq!(titles.iter().map(|node| symbols.node_sites[node].line).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(map.keys().copied().collect::<BTreeSet<_>>(), (0..11).collect());
    assert_eq!(map[&titles[0]], map[&titles[1]]);
}

#[test]
fn a_component_of_the_prelude_is_placed_at_its_uses() {
    let prelude = "component Title(text) { Text(text) }\ncomponent Card(title) { VStack { Title(title) Text(\"b\") Text(\"c\") Text(\"d\") } }";
    let source = "VStack {\n  Card(\"a\")\n  Card(\"a\")\n}";
    let (compiled, map) = built(source, Some(prelude), &[]).unwrap();
    assert_eq!(compiled.document.nodes.len(), 11);
    assert_eq!((0..10).map(|node| map[&node].start).collect::<Vec<_>>(), [[11; 5], [23; 5]].concat());
    assert!(source[23..].starts_with("Card("));
}

#[test]
fn a_warning_depends_on_the_place_of_the_use() {
    let source = r#"component Rows(items) { for item in items { VStack { Text(item) Text("b") Text("c") } } }
state names = ["a"]
on add(name) { names.append(name) }
VStack { ScrollView { List { Rows(names) } } VStack { Rows(names) } }"#;
    let warnings = built(source, None, &[]).unwrap().0.warnings;
    assert_eq!(warnings.iter().filter(|warning| warning.message.contains("builds every row at once")).count(), 1, "{warnings:?}");
}

#[test]
fn a_component_used_many_times_stays_within_the_limit() {
    let mut rows = String::from("component Row0(title) { VStack { Text(title) Text(\"b\") Text(\"c\") } }\n");
    for level in 0..18 {
        rows += &format!("component Row{}(title) {{ VStack {{ Row{level}(title) Row{level}(title) }} }}\n", level + 1);
    }
    let deep = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let message = refusal(&format!("{rows}Row18(\"a\")"));
        assert!(message.contains("expands the document to more than"), "{message}");
        assert_eq!(compile(&format!("{rows}Row10(\"a\")")).nodes.len(), 1024 * 4 + 1023);
    });
    deep.unwrap().join().unwrap();
}

#[test]
fn a_copied_component_passes_its_names_on_to_the_branch_around_it() {
    let components = r#"component Label(name) { VStack { Text(name).id(name) Text("1") Text("2") Text("3") } }
component Quiet(name, shown = false) { VStack { if shown { Text("0").id(name) } else { Text(name) } Text("1") Text("2") Text("3") } }
component Inner(name) { VStack { Label(name) Quiet(name) } }
component Deep(name) { VStack { Inner(name) } }
component Row(name, shown = false) { VStack { if shown { Label(name) } else { Text(name) } } }
component Line(name, shown = false) { VStack { if shown { Quiet(name) } else { Text(name) } } }
component Page(name, shown = false) { VStack { if shown { Inner(name) } else { Text(name) } } }
"#;
    for used in ["Row", "Line", "Page"] {
        for first in [r#"Deep("a")"#, r#"Deep("a") Deep("b")"#, r#"Deep("a") Label("b") Quiet("b")"#] {
            let source = format!("{components}VStack {{ {first} {used}(\"a\") {used}(\"b\") {used}(\"c\") }}");
            let names: BTreeSet<_> = document(&source).nodes.iter().filter_map(|node| match node.prop(PropKey::Id) {
                Some(PropValue::Constant(name)) => Some(name.text()),
                _ => None,
            }).collect();
            assert_eq!(names.into_iter().collect::<Vec<_>>(), ["a", "b", "c"], "{first} {used}");
        }
    }
}

#[test]
fn debug_symbols_stay_out_of_the_document() {
    let source = "func fact(k) = k <= 1 ? 1 : k * fact(k - 1)\nText(\"v \\(fact(6))\")";
    let (compiled, _) = built(source, None, &[]).unwrap();
    assert!(!compiled.symbols.unwrap().expressions.is_empty());
    let plain = compiled_with_symbols(source, false);
    assert!(plain.symbols.is_none());
    assert_eq!(plain.document.encoded().unwrap(), compiled.document.encoded().unwrap());
}

const PARTS: &str = r#"state rows = [["key": "a"], ["key": "b"]]
component Part(key) {
    let idp = key + "-p"
    let s = 3
    ZStack { Rect().frame(width: s, height: s).id(idp) }.id("part-" + key)
}
"#;

fn acted(source: &str, id: &str, key: PropKey, arguments: &[Value]) -> Vec<Value> {
    let mut page = Page::new(source);
    page.act(id, key, arguments);
    let emitted = page.emitted();
    assert_eq!(emitted.len(), 1, "{id}");
    emitted[0].1.clone()
}

#[test]
fn a_handler_on_a_component_reads_the_locals_of_the_caller_and_its_own_values() {
    let drag = format!(
        r#"{PARTS}VStack {{
    for row in rows key row.key {{
        let st = row.key + "!"
        Part(key: row.key).onDrag {{ emit("drag", row.key, st, dx, dy, ended) }}
    }}
}}"#
    );
    let arguments = [12.0.into(), (-7.0).into(), true.into(), 1.0.into(), 2.0.into()];
    assert_eq!(acted(&drag, "part-b", PropKey::OnDrag, &arguments), ["b".into(), "b!".into(), 12.0.into(), (-7.0).into(), true.into()]);
    let hover = format!("{PARTS}VStack {{ for row in rows key row.key {{ Part(key: row.key).onHover {{ emit(\"hover\", row.key, hovering) }} }} }}");
    assert_eq!(acted(&hover, "part-a", PropKey::OnHover, &[true.into()]), ["a".into(), true.into()]);
}

#[test]
fn the_locals_of_a_handler_keep_their_values_when_the_control_passes_one() {
    let source = r#"state draft = "  hello  "
state tab = 0
VStack {
    for row in ["a"] {
        TextField("Message", text: $draft).onTap {
            let text = trim(draft)
            if text != "" { let line = row + ": " + text; emit("send", text, line) }
        }.id("field")
        Segments(titles: ["One", "Two"], binding: $tab).onTap { let name = "tab"; emit("pick", name) }.id("tabs")
        Slider(value: $tab).onChange { let doubled = newValue * 2; emit("change", newValue, doubled) }.id("slider")
    }
}"#;
    assert_eq!(acted(source, "field", PropKey::OnTap, &["  hello  ".into()]), ["hello".into(), "a: hello".into()]);
    assert_eq!(acted(source, "tabs", PropKey::OnTap, &[1.into()]), ["tab".into()]);
    assert_eq!(acted(source, "slider", PropKey::OnChange, &[3.into()]), [3.into(), 6.into()]);
    let point = r#"VStack { Text("x").onTap { let across = x * 2; emit("tap", across, y) }.id("text") }"#;
    let arguments = [4.into(), 5.into(), 6.into(), 7.into(), Value::list(vec![])];
    assert_eq!(acted(point, "text", PropKey::OnTap, &arguments), [8.into(), 5.into()]);
}

#[test]
fn renaming_a_slot_keeps_the_arguments_of_a_scroll_in_order() {
    let source = r#"state phase = "screen"
VStack {
    for row in ["one"] {
        Rect().id("target")
            .onScroll { emit("scroll", row, [dx, dy, phase, momentum, x, y, t, precise, modifiers, inverted, momentumPhase]) }
            .onTap { emit("tap", row, phase) }
    }
}"#;
    let rename = record([("op", "rename".into()), ("from", "phase".into()), ("toName", "screenPhase".into())]);
    let renamed = loom_compiler::edit::apply(source, &[rename]).unwrap_or_else(|_| panic!("not renamed"));
    assert!(renamed.contains("state screenPhase = \"screen\""));
    let values = [
        3.into(),
        4.into(),
        "changed".into(),
        false.into(),
        10.into(),
        20.into(),
        50.into(),
        true.into(),
        list(["shift"]),
        false.into(),
        "none".into(),
    ];
    for text in [source, &renamed] {
        assert_eq!(acted(text, "target", PropKey::OnScroll, &values), ["one".into(), list(values.clone())]);
        assert_eq!(acted(text, "target", PropKey::OnTap, &[]), ["one".into(), "screen".into()]);
    }
}

#[test]
fn a_joint_on_a_component_keeps_the_joint_of_the_component() {
    let page = Page::new(
        "component Box(anchor) { Rect().frame(width: 4, height: 4).body(.dynamic).joint(anchor, kind: .rope) }\nVStack { Box(\"a\").joint(\"b\").id(\"box\") }",
    );
    let joints = page.property(page.find("box").unwrap(), PropKey::Joint).unwrap();
    let targets: Vec<_> = joints.as_list().unwrap().iter().map(|joint| joint.as_record().unwrap().get("to").unwrap().text()).collect();
    assert_eq!(targets, ["a", "b"]);
}

#[test]
fn an_action_of_a_module_writes_through_its_binding_beside_a_type_of_the_same_name() {
    let picker = r#"export type Pick { label: string }
component Picker(selected) {
    Button("pick") {
        let next: Pick = ["label": "A"]
        let all: [Pick] = [next]
        selected = all[0].label
    }.id("pick")
}"#;
    let source = "import ui from \"./ui.loom\"\ntype Pick { count: int }\nstate chosen = \"\"\nVStack { ui.Picker(selected: $chosen) }";
    let mut page = Page::of(&built(source, None, &[("./ui.loom", picker)]).unwrap().0.document);
    page.tap("pick");
    assert_eq!(page.value("chosen"), "A".into());
}

#[test]
fn a_second_component_of_the_same_name_is_refused_where_it_stands() {
    let source = "component Header { Text(\"First\") }\nexport component Header { Text(\"Second\") }\nHeader()";
    let error = built(source, None, &[]).err().unwrap();
    assert_eq!((error.message.as_str(), error.line, error.column), ("duplicate component Header", 2, 18));
}
