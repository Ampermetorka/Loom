use crate::page::*;
use loom_compiler::{Document, NodeKind, PropKey, Value, json, libraries::Libraries};
use loom_runtime::{
    environment::Environment,
    host::{Effect, Kind},
    model::{SlotId, Trust},
    session::{Event, Input, ListOp},
    values::Error,
};

const SORTING: &str = "state result = []\non sortRows(rows, key) { result = sort(rows, key) }\nText(\"\")";

#[test]
fn sorting_without_case_gives_the_recorded_order_of_any_alphabet() {
    let mut page = Page::trusted(SORTING);
    let mut check = |items: &[Value], name: &str, order: &[Value]| {
        page.handle("sortRows", &[Value::list(items.to_vec()), name.into()]);
        let expected = order.iter().map(|at| items[at.as_int().unwrap() as usize].clone()).collect::<Vec<_>>();
        assert_eq!(format!("{:?}", page.value("result")), format!("{:?}", Value::list(expected)), "{name}");
    };
    for line in include_str!("sorted_texts.txt").lines() {
        let recorded = json::read(line.as_bytes(), 1 << 10, 4, true).unwrap();
        let [items, upper, lower] = recorded.as_list().unwrap() else { panic!("{line}") };
        let items = items.as_list().unwrap();
        check(items, "upper", upper.as_list().unwrap());
        check(items, "lower", lower.as_list().unwrap());
    }
    let long = "Ж".repeat(100_000);
    let items = [&format!("{long}б"), &format!("{long}А"), "я", &format!("{long}а"), "А"].map(Value::from);
    for name in ["upper", "lower"] {
        check(&items, name, &[4, 1, 3, 0, 2].map(Value::Int));
    }
}

#[test]
fn a_function_of_a_module_that_is_one_call_is_linked() {
    let modules = [
        ("./base.loom", "func shout(value) { upper(value) }"),
        ("./size.loom", "func size(value) { fixed(value, 1) }"),
        ("./parts.loom", "import \"./base.loom\"\nfunc heading(value) { shout(value) }\ncomponent Tile { Text(heading(\"component\")) }"),
        ("./actions.loom", "func save(value) { store(value) }"),
    ];
    let source = "import parts from \"./parts.loom\"\nimport \"./size.loom\"\nfunc total(value) { size(value) }
VStack { parts.Tile(); Text(parts.heading(\"direct\")); Text(total(1.26)) }";
    let (compiled, _) = built(source, None, &modules).unwrap();
    assert_eq!(Page::of(&compiled.document).texts(), ["COMPONENT", "DIRECT", "1.3"]);
    let error = built("import actions from \"./actions.loom\"\nText(actions.save(\"entry\"))", None, &modules).err().unwrap();
    assert!(error.message.contains("actions.save is not a function actions exports"), "{}", error.message);
}

#[test]
fn lets_before_one_action_call_make_an_action_function() {
    let source = r#"import scroll
enum Edit { none, append(string) }
state items = ["a", "b"]
state open = false
state job = "4"
state sizes = []
func add(title) {
    let item = trim(title)
    items.append(item)
}
func addTwice(title) {
    let doubled = title + title
    add(doubled)
}
func addOnce(title) { addTwice(title) }
func drop(title) {
    let index = indexOf(items, title)
    items.remove(at: index)
}
func flip(count) {
    let times = count
    open.toggle()
}
func stop(id) {
    let row = "row-\(id)"
    job.cancel()
}
func jump(id) {
    let row = "row-\(id)"
    scroll.to(row)
}
func report(kilobytes) {
    let bytes = kilobytes * 1024
    emit("measured", bytes)
}
func shown(bytes) {
    let whole = round(bytes)
    fixed(whole, 1)
}
func caption(bytes) {
    let size = shown(bytes)
    bracketed(size)
}
func bracketed(text) = "[" + text + "]"
func edit(title) {
    let item = trim(title)
    Edit.append(item)
}
on go() { add(" c "); addOnce("d"); drop("a"); flip(1); stop(1); jump(1); report(2) }
VStack { Text(caption(1536)); Text(match(edit(" x "), Edit.append, title => title, "none")) }"#;
    let libraries = Libraries::standard();
    let document = compiled(source, &libraries).unwrap().document;
    let bindings: Vec<_> =
        document.functions.iter().map(|name| binding(name.to_string().leak(), Kind::Action, Trust::Untrusted, [0, 3])).collect();
    let mut page = Page::open(&document, Trust::App, &[], &bindings, Environment::default());
    assert_eq!(page.texts(), ["[1536.0]", "x"]);
    page.handle("go", &[]);
    assert_eq!(page.value("items"), list(["b", "c", "dd"]));
    assert_eq!(page.value("open"), true.into());
    assert_eq!(page.performed(), [("scroll.to".to_owned(), vec!["row-1".into()])]);
    assert_eq!(page.emitted(), [("measured".to_owned(), vec![2048.into()])]);
}

#[test]
fn a_timer_a_debounce_and_a_cancelled_interval_run_once_or_never() {
    let mut page = Page::new(
        "state count = 0
on start {
    let clock = every(0.02) { count += 100 }
    clock.cancel()
    after(0.02) { count += 1 }
    debounce(\"search\", 0.03) { count += 1000 }
    debounce(\"search\", 0.03) { count += 10 }
}
Text(count)",
    );
    page.handle("start", &[]);
    page.clock(1.);
    assert_eq!(page.value("count"), 11.into());

    let mut page = Page::new(
        "state count = 0
on schedule(amount) {
    var local = amount
    throttle(\"key\", 1) { count += 100 }
    after(0.02) { count += local }
    local = 999
}
Text(count)",
    );
    page.handle("schedule", &[4.into()]);
    page.handle("schedule", &[5.into()]);
    page.clock(0.5);
    assert_eq!(page.value("count"), 109.into());
}

fn stopped(page: &mut Page, handler: &str) -> Vec<&'static str> {
    let document = page.session.document();
    let handler = document.handlers.iter().find(|found| document.constants.string(found.name) == Some(handler)).unwrap();
    let action = handler.action;
    page.session.step(&[Event::ActionFor(action, &[], "")]).unwrap();
    let effects = page.session.effects().iter();
    effects.filter_map(|effect| if let Effect::ActionStopped(reason) = effect { Some(*reason) } else { None }).collect()
}

#[test]
fn a_page_that_is_not_the_apps_has_few_timers_and_short_ones() {
    let schedules = vec!["after(0.03) { count += 1 }"; 33].join("\n");
    let source = format!("state count = 0\non start {{ {schedules} }}\nText(count)");
    for (trust, limit) in [(Trust::User, 32), (Trust::Untrusted, 8)] {
        let mut page = Page::open(&compile(&source), trust, &[], &[], Environment::default());
        assert_eq!(stopped(&mut page, "start"), ["timer limit"]);
        page.clock(1.);
        assert_eq!(page.value("count"), limit.into());
    }

    let mut page = Page::new(
        "state result = \"\"
state rejected = \"previous handle\"
on schedule {
    debounce(\"search\", 0.02) { result = \"valid\" }
    rejected = debounce(\"search\", 301) { result = \"invalid\" }
}
Text(result)",
    );
    assert_eq!(stopped(&mut page, "schedule"), ["timer limit"]);
    assert_eq!(page.value("rejected"), "previous handle".into());
    page.clock(1.);
    assert_eq!(page.value("result"), "valid".into());
}

#[test]
fn a_page_with_a_timer_and_a_hash_keeps_its_seventh_format() {
    let source = "state input = \"abc\"\nstate output = \"\"\non run { after(0.5) { output = sha256(input) } }\nText(output)";
    let bytes = compile(source).encoded().unwrap();
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        "4c4f4f4d0700050005696e70757403616263066f75747075740372756e0000020105020305000003010101010004000000000000e03f02010009330101010c00010000010001020103000100010000000104000000070000"
    );
    let mut older = bytes;
    older[4] = 6;
    assert!(loom_runtime::document::decode(&older, loom_runtime::binary::DecodeProfile::Standard).is_err());
}

#[test]
fn a_hot_expression_answers_like_a_cold_one() {
    let mut page = Page::trusted(
        "state out = nil\nfunc sumTo(n) = n <= 0 ? 0 : n + sumTo(n - 1)\non total(n) { out = map([n], x => sumTo(x)) }\nText(\"depth\")",
    );
    for _ in 0..20 {
        page.handle("total", &[0.into()]);
        page.handle("total", &[31.into()]);
        assert_eq!(page.value("out"), list([496]));
    }

    let mut page = Page::trusted(
        "state ents = map(range(50), i => [\"x\": i, \"v\": i % 3])
state total = 0
on frame(dt) {
    ents = map(ents, e => [\"x\": e.x + e.v * dt, \"v\": e.v])
    total = sum(ents, e => e.x)
}
Text(\"\\(total)\")",
    );
    for _ in 0..40 {
        page.handle("frame", &[0.5.into()]);
    }
    let entities = page.value("ents");
    assert_eq!(entities.as_list().unwrap()[3..5], [record([("x", 3.0.into()), ("v", 0.into())]), record([("x", 24.0.into()), ("v", 1.into())])]);
    let expected: i64 = (0..50).map(|index| index + index % 3 * 20).sum();
    assert_eq!(page.value("total"), (expected as f64).into());

    let mut page = Page::new("state n = 0\nstate out = 0\non collect(n) { out = reduce(range(n), [], (list, i) => list + [i]) }\nText(\"steps\")");
    page.handle("collect", &[1.into()]);
    for warm in [0, 20] {
        for _ in 0..warm {
            page.handle("collect", &[1.into()]);
        }
        let refused = page.session.step(&[Event::Handler("collect", &[Input::Int(600)])]);
        assert!(matches!(refused, Err(Error::Limit("instruction limit"))), "{refused:?}");
        assert_eq!(page.value("out"), list([0]));
    }
}

#[test]
fn the_least_the_greatest_and_a_search_take_any_value() {
    let page = Page::trusted("state out = [min(nil, 2), min(2, nil), max(nil, 2), min([nil, 3, 2]), max([nil, 2, 3])]\nText(\"x\")");
    assert_eq!(page.value("out"), list([2, 2, 2, 2, 3]));
    let numbers = [0, 1, -3, (1 << 53) + 1].map(Value::Int).into_iter();
    let doubles = [1., -0., 2.5, f64::NAN, f64::INFINITY, 9_007_199_254_740_992.].map(Value::Double);
    let others = [Value::Null, true.into(), false.into(), "1".into(), "b".into(), "".into(), list([1])];
    let values: Vec<_> = numbers.chain(doubles).chain(others).collect();
    let mut page = Page::trusted("state pair = nil\nstate longer = nil\non run(a, b) { pair = [min(a, b), max(a, b)]; longer = [min(a, b, nil), max(a, b, nil)] }\nText(\"x\")");
    for a in &values {
        for b in &values {
            page.handle("run", &[a.clone(), b.clone()]);
            assert_eq!(format!("{:?}", page.value("pair")), format!("{:?}", page.value("longer")), "{a:?} {b:?}");
        }
    }
    let row = |last: Value| Value::list(vec![Value::Int(4); 31].into_iter().chain([last]).collect());
    let (hit, miss) = (row(7.0.into()), row(8.into()));
    let mut page = Page::trusted("state out = nil\non run(rows) { out = filter(rows, row => contains(row, 7)) }\nText(\"x\")");
    let rows: Vec<_> = vec![hit.clone(); 32].into_iter().chain([miss.clone(), hit.clone(), miss]).collect();
    page.handle("run", &[Value::list(rows)]);
    assert_eq!(page.value("out"), Value::list(vec![hit; 33]));
}

#[test]
fn modules_functions_and_closures_work_together() {
    let math = "let base = 10\nlet doubled = base * 2\nfunc addBase(x: int) -> int = x + doubled";
    let source = "import math from \"./math.loom\"
state input = 5
func applyTwice(x: int, f: fn) -> int = f(f(x))
VStack {
    let bump = n => n + 1
    Text(str(math.addBase(input)))
    Text(str(applyTwice(input, bump)))
    Text(str(reduce([1, 2, 3], 0, (acc, n) => acc + n)))
    Text(str(bump(10)))
}";
    let (compiled, _) = built(source, None, &[("./math.loom", math)]).unwrap();
    assert_eq!(Page::of(&compiled.document).texts(), ["25", "7", "6", "11"]);
    let shown = texts(
        r#"enum Status { idle, busy(string) }
type Entry { id: int, status: Status, tags: [string], meta: [string: int]? }
state raw = "{\"id\": 7, \"status\": {\"$enum\": \"Status\", \"$case\": \"busy\", \"$payload\": \"sync\"}, \"tags\": [\"a\"], \"meta\": {\"n\": 2}}"
state parsed = "idle"
VStack {
    let direct = Status.busy("work")
    let fromIdle = Status.from(parsed)
    let fromBad = Status.from("other")
    let decoded = jsonDecode(raw, Entry)
    Text(match(direct, Status.busy, msg => msg, "none"))
    Text(fromIdle ?? "nil")
    Text(fromBad ?? "nil")
    Text(decoded == nil ? "bad" : str(decoded.id))
}"#,
    );
    assert_eq!(shown, ["work", "idle", "nil", "7"]);
    let masked = "type Box { x: int }
component MaskedBox() {
    Rectangle().frame(width: 20, height: 20).mask {
        let b: Box = [\"x\": 1]
        Rectangle().frame(width: b.x, height: 10)
    }
}";
    built("import m from \"./box.loom\"\nm.MaskedBox()", None, &[("./box.loom", masked)]).unwrap();
}

fn shown(page: &Page) -> Vec<Vec<(u16, Value)>> {
    let session = &page.session;
    let properties = |at: usize| session.instances()[at].properties.slice(session.properties()).unwrap();
    page.kinds(NodeKind::Text).into_iter().map(|at| properties(at).iter().map(|property| (property.key, read(session.values(), property.value))).collect()).collect()
}

#[test]
fn rows_follow_every_value_outside_of_them() {
    let document = compile(
        "state rows = []
state first = 0
state second = 0
VStack {
    let a = first * 2
    let b = second + 1
    for row in rows key row.id {
        Text(row.title + \":\" + str(a))
        Text(str(b) + row.title)
        Text(str(a + b) + str(max(a, b)))
        Text(join(map(range(2), i => str(a + i)), \",\"))
        Text(row.title).opacity(clamp(b / 50, 0, 1)).offset(x: cos(a) * 4, y: b)
        for tag in row.tags {
            let c = a + 1
            Text(tag + str(a))
            Text(tag + str(b))
            Text(tag + str(c) + row.title)
        }
    }
    Text(str(a) + str(b))
}",
    );
    let rows = |title: &str| {
        list(["x", "y", "z"].map(|id| record([("id", id.into()), ("title", format!("{title}{id}").as_str().into()), ("tags", list(["one", "two"]))])))
    };
    let changes: [&[(&str, Value)]; 10] = [
        &[("first", 1.into())],
        &[("first", 2.into())],
        &[("second", 5.into())],
        &[("second", 6.into())],
        &[("first", 3.into()), ("second", 7.into())],
        &[("first", 4.into())],
        &[("rows", rows("B"))],
        &[("second", 8.into()), ("rows", rows("C"))],
        &[("first", 5.into())],
        &[("second", 9.into())],
    ];
    for trust in [Trust::App, Trust::Untrusted] {
        let mut state = [("rows", rows("A")), ("first", 0.into()), ("second", 0.into())];
        let open = |state: &[(&str, Value)]| Page::open(&document, trust, state, &[], Environment::default());
        let mut page = open(&state);
        for (step, change) in std::iter::repeat_n(&changes, 3).flatten().enumerate() {
            for (name, value) in *change {
                let value = value.as_int().map_or(value.clone(), |value| (value + step as i64).into());
                state.iter_mut().find(|(slot, _)| slot == name).unwrap().1 = value.clone();
                page.set(name, value);
            }
            let fresh = open(&state);
            assert_eq!(page.texts(), fresh.texts(), "step {step}");
            assert_eq!(shown(&page), shown(&fresh), "step {step}");
        }
    }
}

#[test]
fn a_known_condition_leaves_the_same_nodes_as_the_shown_branch_alone() {
    let (shown, hidden) = ("Text(\"a\") HStack { Text(\"b\") Text(\"c\") }", "ScrollView { Text(\"d\") Text(\"e\") }");
    let page = |inner: &str| compile(&format!("VStack {{ Text(\"first\") {inner} Text(\"last\") }}"));
    let expected = page(shown);
    for branches in [format!("if true {{ {shown} }} else {{ {hidden} }}"), format!("if false {{ {hidden} }} else {{ {shown} }}")] {
        let document = page(&branches);
        assert_eq!((document.nodes, document.root), (expected.nodes.clone(), expected.root));
    }
}

#[test]
fn a_change_written_at_a_call_stays_on_the_root_around_a_field() {
    let mut page = Page::new(
        "state query = \"\"
state page = 0
state open = false
state seen = []
component Finder(text) { VStack { if open { TextField(\"Find\", text: text).id(\"input\") }; Text(\"Results\") } }
Finder(text: $query).id(\"finder\").onChange(of: page) { seen.append(newValue) }",
    );
    assert_eq!(page.find("finder"), Some(0));
    page.set("page", 1);
    page.set("open", true);
    let fields = page.kinds(NodeKind::TextField);
    assert_eq!(fields.iter().map(|&at| page.property(at, PropKey::Id)).collect::<Vec<_>>(), [Some("input".into())]);
    page.set("page", 2);
    assert_eq!(page.value("seen"), list([1, 2]));
}

#[test]
fn white_space_splits_and_combining_letters_stay_in_a_text() {
    let inputs = [
        ("  Hello\tWorld ", "hello world"),
        ("a\r\nb", "a b"),
        ("x\u{85}y", "x y"),
        ("a\u{a0}b", "a b"),
        ("a\u{2028}b", "a b"),
        ("a\u{3000}b", "a b"),
        ("a\u{200b}b", "a\u{200b}b"),
        ("a\u{feff}b", "a\u{feff}b"),
        ("İstanbul", "i\u{307}stanbul"),
        ("ПРИВЕТ  мир", "привет мир"),
        ("", ""),
        ("   ", ""),
        ("a\u{180e}b", "a\u{180e}b"),
        ("a\u{1680}b\u{202f}c\u{205f}d\u{2000}e\u{200a}f\u{2029}g\u{0b}h\u{0c}i", "a b c d e f g h i"),
        ("e\u{301} \u{301}x", "e\u{301} x"),
    ];
    let mut page = Page::new("state inputs = []\nstate out = []\non run { out = map(inputs, v => lower(join(splitWhitespace(v), \" \"))) }\nText(\"\")");
    page.set("inputs", list(inputs.map(|input| input.0)));
    page.handle("run", &[]);
    let out = page.value("out");
    for (value, (input, expected)) in out.as_list().unwrap().iter().zip(inputs) {
        assert_eq!(value.text(), expected, "{input:?}");
    }
    let page = Page::new(
        "state tones = [\"🏻\", \"🏽🏿\", \"\u{301}x\", \"\u{fe0f}\"]\nstate word = \"caf\u{65}\u{301}\"\nText(\"\u{fe0f}\" + \"🏽\")",
    );
    assert_eq!(page.value("tones"), list(["🏻", "🏽🏿", "\u{301}x", "\u{fe0f}"]));
    assert_eq!((page.value("word"), page.texts()), ("caf\u{65}\u{301}".into(), vec!["\u{fe0f}🏽".to_owned()]));
    let long = "x".repeat(600);
    assert_eq!(Page::new(&format!("state tone = \"🏽\"\nstate pad = \"{long}\"\nText(tone)")).value("tone"), "🏽".into());
}

const PROBE: &str = r#"{"name":"host","functions":[{"name":"host.now","parameters":[],"kind":"pure","access":"public","returnType":"double"}]}"#;

fn clocked(source: &str) -> (Vec<String>, Document) {
    let libraries = declared(&[PROBE]);
    let source = format!("import time\n{source}");
    let compiled = loom_compiler::compile(&source, &loom_compiler::Options { lints: true, ..options(&libraries) }).unwrap();
    (compiled.warnings.into_iter().map(|warning| warning.message).collect(), compiled.document)
}

fn has_clock(document: &Document, shows: &[bool]) -> bool {
    let bytes = document.encoded().unwrap();
    let document = loom_runtime::document::decode(&bytes, loom_runtime::binary::DecodeProfile::Bundled).unwrap();
    let mut session = loom_runtime::session::Session::open_with_host(document, Trust::App, &[], &[]).unwrap();
    session.set_clock(500., Some(1_766_620_800.)).unwrap();
    session.activate_sources().unwrap();
    for show in shows {
        session.step(&[Event::Handler("show", &[Input::Bool(*show)])]).unwrap();
    }
    session.next_deadline().is_some()
}

#[test]
fn the_advice_about_a_clock_that_nothing_reads_works() {
    for call in ["time.now(1000, open)", "time.tick(1000, 0, 0, open)"] {
        let (warnings, page) = clocked(&format!(
            "state open = false\nstate clock = 0 from {call}\nstate at = 0\non show(value) {{ open = value }}\non save() {{ at = clock }}\nText(\"\\(at)\")"
        ));
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!([&[][..], &[true], &[true, false]].map(|shows| has_clock(&page, shows)), [false, true, false], "{call}");
    }
    for call in ["time.now(1000, true)", "time.tick(1000, 0, 0, true)"] {
        let (warnings, page) = clocked(&format!("state clock = 0 from {call}\nstate at = 0\non save() {{ at = clock }}\nText(\"\\(at)\")"));
        assert_eq!((warnings, has_clock(&page, &[])), (vec![], true), "{call}");
    }
    for read in ["host.now()", "time.media()"] {
        let (warnings, page) = clocked(&format!("import host\nstate at = 0\non save() {{ at = {read} }}\nText(\"\\(at)\")"));
        assert_eq!((warnings, has_clock(&page, &[])), (vec![], false), "{read}");
    }
    let running = |call: &str| clocked(&format!("state open = false\nstate clock = 0 from {call}\nText(\"a\")")).1;
    let labelled = running("time.tick(1000, running: open)");
    assert_eq!(labelled.encoded().unwrap(), running("time.tick(1000, open)").encoded().unwrap());
    assert!(has_clock(&labelled, &[]));
}

#[test]
fn edits_of_a_list_find_their_row_by_any_kind_of_key() {
    let mut page = Page::trusted(
        "state names: [string] = [\"a\", \"b\"]
state nested: [any] = []
state composed: [any] = []
state panel = [\"title\": \"one\", \"rows\": []]
VStack {
    List { for x in names key x { Text(x) } }
    List { for x in nested key x.meta.id { Text(x.label) } }
    List { for x in composed key x.a + \":\" + x.b { Text(x.label) } }
    List { for x in panel.rows key x.id { Text(x.label) } }
}",
    );
    fn edit(page: &mut Page, slot: u32, field: Option<&str>, ops: &[ListOp<'_>]) {
        page.session.step(&[Event::ListOps { slot: SlotId(slot), field, generation: None, ops }]).unwrap();
    }
    edit(&mut page, 0, None, &[ListOp::Remove { key: Input::Text("a"), at: None }, ListOp::Insert { at: 1, record: Input::Text("c") }]);
    assert_eq!(page.value("names"), list(["b", "c"]));

    let nested = |id: &str, label: &str| record([("meta", record([("id", id.into())])), ("label", label.into())]);
    page.set("nested", list([nested("k1", "L1"), nested("k2", "L2")]));
    let changed = nested("k2", "L2-new");
    edit(&mut page, 1, None, &[ListOp::Update { key: Input::Text("k2"), record: input(&changed), at: None }]);
    assert_eq!(page.value("nested"), list([nested("k1", "L1"), changed]));

    let composed = |a: &str, b: &str| record([("a", a.into()), ("b", b.into()), ("label", "C".into())]);
    page.set("composed", list([composed("x", "1"), composed("y", "2")]));
    edit(&mut page, 2, None, &[ListOp::Remove { key: Input::Text("x:1"), at: None }]);
    assert_eq!(page.value("composed"), list([composed("y", "2")]));

    let row = |id: i64| record([("id", id.into()), ("label", format!("R{id}").as_str().into())]);
    let panel = |title: &str, ids: &[i64]| record([("title", title.into()), ("rows", list(ids.iter().map(|&id| row(id))))]);
    page.set("panel", panel("one", &[1, 2]));
    edit(&mut page, 3, Some("rows"), &[ListOp::Insert { at: 2, record: input(&row(3)) }]);
    assert_eq!(page.value("panel"), panel("one", &[1, 2, 3]));
    page.set("panel", panel("two", &[1, 2, 3]));
    edit(&mut page, 3, Some("rows"), &[ListOp::Remove { key: Input::Int(2), at: None }]);
    assert_eq!(page.value("panel"), panel("two", &[1, 3]));
    page.set("panel", panel("three", &[1]));
    assert_eq!(page.value("panel"), panel("three", &[1]));
}
