use crate::page::*;
use loom_compiler::{NodeKind, PropKey, PropValue, Value};

#[test]
fn a_field_is_read_from_the_slot_the_local_the_argument_or_the_module_that_is_meant() {
    let prelude = "let item = [\"title\": \"Prelude\"]\ncomponent Caption() { Text(item.title) }";
    let source = r#"import shared from "./shared.loom"
state item = ["title": "State"]
component Row(item) { Text(item.title) }
VStack {
    Text(item.title)
    Text(shared.title)
    Row(["title": "First", "title": "Last"])
    Row(item)
    Caption()
    VStack {
        let item = ["title": "Local"]
        let shared = item
        Text(item.title)
        Text(shared.title)
        Row(shared)
        Caption()
    }
}"#;
    let document = built(source, Some(prelude), &[("./shared.loom", "let title = \"Module\"")]).unwrap().0.document;
    let mut page = Page::of(&document);
    assert_eq!(page.texts(), ["State", "Module", "Last", "State", "Prelude", "Local", "Local", "Local", "Prelude"]);
    page.set("item", record([("title", "Changed".into())]));
    assert_eq!(page.texts(), ["Changed", "Module", "Last", "Changed", "Prelude", "Local", "Local", "Local", "Prelude"]);
}

#[test]
fn constant_arguments_fold_through_components_without_freezing_the_state() {
    let prelude = "let inset = 14\ncomponent Entry(title, tag = .plain) {\n    Text(title).id(tag).frame(width: inset)\n}";
    let source = r#"state name = "Before"
component Pair(label) {
    VStack(alignment: .leading) {
        Entry("Fixed")
        Entry(label, tag: .live)
    }
}
Pair(name)"#;
    let document = built(source, Some(prelude), &[]).unwrap().0.document;
    let constant = |value: &str| PropValue::Constant(value.into());
    let stack = &document.nodes[document.root as usize];
    assert_eq!(stack.prop(PropKey::Align), Some(&constant("leading")));
    let rows: Vec<_> = stack.children.iter().map(|&child| &document.nodes[child as usize]).collect();
    for (row, tag) in rows.iter().zip(["plain", "live"]) {
        assert_eq!(row.prop(PropKey::Id), Some(&constant(tag)));
        assert_eq!(row.prop(PropKey::Width), Some(&PropValue::Constant(14.into())));
    }
    assert_eq!(rows[0].prop(PropKey::Text), Some(&constant("Fixed")));
    assert!(matches!(rows[1].prop(PropKey::Text), Some(PropValue::Expr(_))));
    let mut page = Page::of(&document);
    assert_eq!(page.texts(), ["Fixed", "Before"]);
    page.set("name", "After");
    assert_eq!(page.texts(), ["Fixed", "After"]);
}

#[test]
fn equal_letters_of_another_spelling_stay_as_written() {
    let (short, long) = ("é", "e\u{301}");
    let [both, turned] = [format!("{short}{long}"), format!("{long}{short}")];
    let values = [short, long, long, short, &both, &turned, "K", "\u{212A}"];
    let rows: String = values
        .iter()
        .map(|value| {
            format!(
                r#"    Text("{value}")
    Text(utf16(prefix + "{value}"))
    Text(prefix + "{value}")
    let nested = ["title": ["{value}"]]
    Text(prefix + nested.title[0])
"#
            )
        })
        .collect();
    let mut page = Page::new(&format!("state prefix = \"\"\non update() {{ prefix = \"!\" }}\nVStack {{\n{rows}}}"));
    for prefix in ["", "!"] {
        if !prefix.is_empty() {
            page.handle("update", &[]);
        }
        let expected = values.iter().flat_map(|value| {
            let shown = format!("{prefix}{value}");
            [value.to_string(), shown.encode_utf16().count().to_string(), shown.clone(), shown]
        });
        assert_eq!(page.texts(), expected.collect::<Vec<_>>());
    }
}

#[test]
fn repeated_reads_of_a_field_and_of_a_case_use_their_first_expression() {
    let document = compile(
        r#"enum Status { idle, busy }
state item = ["title": "First", "label": "Second"]
state choice = "idle"
on update() { item = ["title": "Next", "label": "Other"]; choice = "busy" }
VStack {
    Text(item.title)
    Text(item.label)
    Text(item.title)
    Text(Status.from(choice))
    Text(Status.from(choice))
}"#,
    );
    let texts = document.nodes.iter().filter(|node| node.kind == NodeKind::Text);
    let indices: Vec<_> = texts.filter_map(|node| if let Some(PropValue::Expr(index)) = node.prop(PropKey::Text) { Some(*index) } else { None }).collect();
    let first = |at: usize| indices.iter().position(|index| *index == indices[at]).unwrap();
    assert_eq!([0, 1, 2, 3, 4].map(first), [0, 1, 0, 3, 3]);
    let mut page = Page::of(&document);
    assert_eq!(page.texts(), ["First", "Second", "First", "idle", "idle"]);
    page.handle("update", &[]);
    assert_eq!(page.texts(), ["Next", "Other", "Next", "busy", "busy"]);
}

#[test]
fn fixed_and_living_texts_follow_an_action() {
    let source = r#"enum Status { idle, busy(string) }
state amount = 2
state status: Status = Status.busy("working")
on update(next) { amount = next; status = Status.idle }
VStack {
    Text("Fixed")
    Text("Count: \(amount + 1)")
    Text(match(status, Status.busy, label => label, "Waiting"))
}"#;
    let (compiled, map) = built(source, None, &[]).unwrap();
    assert_eq!(map.len(), 4);
    let mut page = Page::of(&compiled.document);
    assert_eq!(page.texts(), ["Fixed", "Count: 3", "working"]);
    page.handle("update", &[5.into()]);
    assert_eq!(page.texts(), ["Fixed", "Count: 6", "Waiting"]);
}

#[test]
fn the_count_of_a_long_list_of_records_is_the_same_in_every_text() {
    let source = r#"VStack {
    Text("\(count(map(range(20000), i => ["id": i])))")
    Text("\(count(map(range(20000), i => ["id": i])))")
    Text("After")
}"#;
    assert_eq!(Page::trusted(source).texts(), ["20000", "20000", "After"]);
}

#[test]
fn a_local_of_a_branch_hides_the_one_around_it() {
    let source = r#"state name = "First"
state visible = true
state rows = [["score": 2], ["score": 5]]
VStack {
    let label = name + "!"
    let scores = map(rows, row => row.score)
    let countAbove = count(scores, score => score > 2)
    let show = visible && countAbove > 0
    if show {
        let label = label + "?"
        Text(label)
        if any(scores, score => score > 4) { Text("High") }
    } else {
        Text("Off")
    }
    if true { Text(label) }
    if false { Text("Never") }
}"#;
    let mut page = Page::new(source);
    assert_eq!(page.texts(), ["First!?", "High", "First!"]);
    page.set("rows", list([record([("score", 3.into())])]));
    assert_eq!(page.texts(), ["First!?", "First!"]);
    page.set("visible", false);
    assert_eq!(page.texts(), ["Off", "First!"]);
}

#[test]
fn a_match_in_a_local_and_in_a_condition_shares_nothing_by_mistake() {
    let source = r#"enum Result { empty, ok(int) }
state value: Result = Result.ok(3)
on change(n) { value = n == nil ? Result.empty : Result.ok(n) }
VStack {
    let score = match(value, Result.ok, n => n, 0)
    if match(value, Result.ok, n => n > 0, false) {
        Text(score)
    }
}"#;
    let still = source.replace("on change(n) { value = n == nil ? Result.empty : Result.ok(n) }\n", "");
    let compiled = compiled_with_symbols(&still, true);
    assert_eq!(compiled.document.exprs.len(), 8);
    let symbols: Vec<_> = compiled.symbols.unwrap().expressions.into_keys().collect();
    assert_eq!(symbols, [0, 1, 4, 5, 6]);
    let mut page = Page::new(source);
    assert_eq!(page.texts(), ["3"]);
    page.handle("change", &[7.into()]);
    assert_eq!(page.texts(), ["7"]);
    page.handle("change", &[Value::Null]);
    assert!(page.texts().is_empty());
}

#[test]
fn a_type_and_an_enum_of_a_module_keep_their_scope() {
    let shown = |source: &str, modules: &[(&str, &str)]| {
        let (compiled, _) = built(source, None, modules).unwrap_or_else(|error| panic!("{source}: {error}"));
        Page::of(&compiled.document).texts()
    };
    let schema = "type Ticket { title: string }";
    let tools = "import \"./schema.loom\"\nfunc title(payload) = jsonDecode(payload, Ticket)?.title ?? \"Invalid\"";
    let files = [("./schema.loom", schema), ("./tools.loom", tools)];
    let sample = r#"Text(jsonDecode("{\"title\":\"Ready\"}", Ticket)?.title ?? "Invalid")"#;
    for source in [
        format!("{schema}\n{sample}"),
        format!("import \"./schema.loom\"\n{sample}"),
        format!("import schema from \"./schema.loom\"\n{}", sample.replace("Ticket", "schema.Ticket")),
        r#"import tools from "./tools.loom"; Text(tools.title("{\"title\":\"Ready\"}"))"#.into(),
    ] {
        assert_eq!(shown(&source, &files), ["Ready"], "{source}");
    }
    let statuses = [("./ui.loom", "export enum Status { idle, done(string) }")];
    for source in [
        "state status: Status = Status.done(\"ok\")\nText(match(status, Status.done, value => value, \"fallback\"))",
        "func label(status: Status) -> string = match(status, Status.done, value => value, \"fallback\")\nText(label(Status.done(\"ok\")))",
        "type Job { status: Status }\nstate job: Job = [\"status\": Status.done(\"ok\")]\nText(match(job.status, Status.done, value => value, \"fallback\"))",
        "type Job { status: Status }\nstate job: Job = [\"status\": Status.done(\"ok\")]\nText(jsonDecode(jsonEncode(job) ?? \"\", Job) == job ? \"ok\" : \"rejected\")",
    ] {
        assert_eq!(shown(&format!("import \"./ui.loom\"\n{source}"), &statuses), ["ok"], "{source}");
        let named = source.replace("Status", "ui.Status");
        assert_eq!(shown(&format!("import ui from \"./ui.loom\"\n{named}"), &statuses), ["ok"], "{named}");
    }
}
