#![forbid(unsafe_code)]

use loom_compiler::{
    Document, Instr, NodeKind, Options, PropKey, PropValue, Trust, check, compile, libraries::Libraries,
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    host::PureHost,
    model::{SlotId, Trust as Allowed, Value},
    session::{Event, Input, Session},
    values::{Result, Values},
};
use loom_tools::runner::values::export;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const START: &str = r#"import text
state n = 1
state shown = true
func previous(rows, i) = last(filter(slice(rows, 0, i), x => x.hidden != true))
func second(rows) = rows[1].t
component Part(rows, k) {
    VStack {
        Text(str(rows) + str(k)).onTap { n = n + 1; n = rows[0].t + k }
        Text("a")
        Text("b")
        Text("c")
    }
}
"#;

const LIST: &str = "[[t: n], [t: n + 1, hidden: n > 3], [t: 7], [t: n * 2]]";

fn options<'a>(trust: Trust, libraries: &'a Libraries) -> Options<'a> {
    Options { trust, prelude: None, libraries, resolver: None, source_id: None, lints: true, pixels: false }
}

fn compiled(page: &str, trust: Trust) -> Document {
    let result = compile(&format!("{START}{page}"), &options(trust, &Libraries::standard()));
    result.map_err(|e| format!("{page}: {e}")).unwrap().document
}

fn warnings(page: &str, trust: Trust) -> Vec<String> {
    let result = check(&format!("{START}{page}"), &options(trust, &Libraries::standard()), &mut || {});
    result.unwrap().warnings.iter().map(|warning| warning.to_string()).collect()
}

fn page(parameters: &str, body: &str, arguments: &str) -> String {
    format!("component Page({parameters}) {{ VStack {{ {body} }} }}\nPage({arguments})")
}

fn loop_page(body: &str) -> String {
    page("rows", &format!("inline for r, i in rows {{ {body} }}"), &format!("rows: {LIST}"))
}

fn lists_built(document: &Document) -> usize {
    document.exprs.iter().filter(|e| e.code.iter().any(|i| matches!(i, Instr::MakeList(4)))).count()
}

fn binds(document: &Document) -> usize {
    document.nodes.iter().filter(|node| node.kind == NodeKind::Bind).count()
}

fn shape(document: &Document, nodes: &[i32]) -> String {
    let nodes = nodes.iter().map(|&at| {
        let node = &document.nodes[at as usize];
        let inside = shape(document, &node.children);
        if node.kind == NodeKind::Bind { inside } else { format!("{:?}({inside})", node.kind) }
    });
    nodes.collect::<Vec<_>>().join(" ")
}

fn open(bytes: &[u8], trust: Trust) -> Session<'_> {
    if trust == Trust::App {
        Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Allowed::App).unwrap()
    } else {
        Session::open_restricted(bytes, Allowed::Untrusted, &[], &[]).unwrap()
    }
}

fn shown(page: &Session<'_>) -> Vec<String> {
    let mut out = Vec::new();
    for instance in page.instances().iter().filter(|i| i.kind != NodeKind::Bind as u8) {
        for property in instance.properties.slice(page.properties()).unwrap() {
            out.push(format!("{} {} {:?}", instance.kind, property.key, export(page.values(), property.value)));
        }
    }
    out
}

fn states(page: &Session<'_>) -> Vec<String> {
    page.state().iter().map(|&value| format!("{:?}", export(page.values(), value))).collect()
}

fn taps(page: &Session<'_>) -> Vec<u32> {
    let instances = page.instances().iter().enumerate();
    instances
        .filter(|(_, i)| i.properties.slice(page.properties()).unwrap().iter().any(|p| p.key == PropKey::OnTap as u16))
        .map(|(at, _)| at as u32)
        .collect()
}

fn story(source: &str, trust: Trust) -> Vec<Vec<String>> {
    let bytes = compiled(source, trust).encoded().unwrap();
    let mut page = open(&bytes, trust);
    let mut out = vec![shown(&page)];
    for (slot, value) in [
        (0, Input::Int(5)),
        (1, Input::Bool(false)),
        (0, Input::Null),
        (1, Input::Bool(true)),
        (0, Input::Double(-0.0)),
        (0, Input::Int(2)),
    ] {
        page.step(&[Event::Set(SlotId(slot), value)]).unwrap();
        out.push(shown(&page));
    }
    for instance in taps(&page) {
        page.step(&[Event::Activate { instance, property: PropKey::OnTap as u16 }]).unwrap();
        out.push(states(&page));
        out.push(shown(&page));
        page.step(&[Event::Set(SlotId(0), Input::Int(2))]).unwrap();
    }
    out
}

#[test]
fn a_list_that_every_copy_passes_to_a_function_is_built_once() {
    let call = "let p = previous(rows, i)\n Text(str(r.t)).hidden(p == nil)";
    for (source, copies) in [
        (loop_page(call), 4),
        (loop_page(&format!("let t = r.t\n {call}.id(t)")), 4),
        (loop_page(&format!("{call}.onTap {{ n = 2 }}")), 4),
        (loop_page(&format!("{call}\n inline for q, i in rows {{ let p = previous(rows, i)\n Text(str(p)) }}")), 4),
        (format!("component Inner(rows) {{ inline for r, i in rows {{ {call} }} }}\n{}", loop_page(&format!("{call}\n Inner(rows: rows)"))), 4),
    ] {
        let (once, copied) = (compiled(&source, Trust::App), compiled(&source, Trust::Untrusted));
        assert_eq!((lists_built(&once), lists_built(&copied)), (1, copies), "{source}");
        assert_eq!(binds(&once), binds(&copied) + 1, "{source}");
    }
}

#[test]
fn a_page_shows_and_does_the_same_as_with_a_list_in_every_copy() {
    let previous = "let p = previous(rows, i)\n";
    for source in [
        loop_page(&format!("{previous} Text(str([r.t, p, count(rows), rows[1].t]))")),
        loop_page(&format!("{previous} Text(str(map([1, 2], v => [v, count(rows), rows[1].t, p])))")),
        loop_page("let rows = previous(rows, i)\n Text(str([r.t, rows]))"),
        loop_page(&format!("{previous} Text(str(p)).onTap {{ n = n + 10; let k = rows; n = k[0].t + 100 }}")),
        loop_page(&format!("{previous} Text(str(p)).onTap {{ n = n + 10; n = previous(rows, 1).t + 100 }}")),
        loop_page(&format!("{previous} Part(rows: rows, k: i)")),
        loop_page(&format!("{previous} inline for rows in [[t: n + 5]] {{ Text(str([rows, p])) }}")),
        page(
            "rows, more",
            &format!("inline for r, i in rows {{ {previous} Part(rows: rows, k: 1) }}\n inline for r, i in more {{ let p = previous(more, i)\n Part(rows: rows, k: 1)\n Text(str(p)) }}"),
            &format!("rows: {LIST}, more: [[t: n * 3], [t: 4]]"),
        ),
        page(
            "rows, more",
            &format!("inline for r, i in rows {{ {previous} inline for m, j in more {{ let q = previous(more, j)\n Part(rows: rows, k: 1)\n Text(str([p, q])) }} }}\n inline for m, j in more {{ let p = previous(more, j)\n inline for r, i in rows {{ let q = previous(rows, i)\n Part(rows: rows, k: 1)\n Text(str([p, q])) }} }}"),
            &format!("rows: {LIST}, more: [[t: n * 3], [t: 4]]"),
        ),
        page(
            "rows",
            &format!("if shown {{ inline for r, i in rows {{ {previous} Text(str([r.t, p])) }} }}"),
            &format!("rows: {LIST}"),
        ),
        page(
            "rows",
            &format!("inline for r, i in rows {{ {previous} inline for r, i in slice(rows, 0, 2) {{ {previous} Text(str([r.t, p])) }} }}"),
            &format!("rows: {LIST}"),
        ),
        format!(
            "component Page(rows) {{ VStack {{ inline for r, i in rows {{ {previous} Text(str([r, p])) }} }} }}\ncomponent Outer(part) {{ Page(rows: [[t: n, k: part.missing], [t: 2, k: part.t]]) }}\nOuter(part: [t: 5])"
        ),
        format!("component Page(rows) {{ inline for r, i in rows {{ {previous} Text(str([r.t, p])) }} }}\nPage(rows: {LIST})"),
        format!(
            "component Page(rows) {{ inline for r, i in rows {{ {previous} Text(str([r.t, p])) }} }}\nif false {{ Page(rows: {LIST}) }}\nPage(rows: {LIST})"
        ),
        format!("component Page(rows) {{ inline for r, i in rows {{ {previous} Text(str([r.t, p])) }} }}\nPage(rows: {LIST}).padding(4)"),
        format!("component Page(rows) {{ inline for r, i in rows {{ {previous} if i == 1 {{ Text(str([r.t, p])) }} }} }}\nPage(rows: {LIST})"),
        format!(
            "component Page(rows) {{ VStack {{ inline for r, i in rows {{ {previous} Part(rows: rows, k: 1) }} }} }}\nVStack {{ Page(rows: {LIST})\n Page(rows: [[t: n * 7], [t: 3]])\n Page(rows: {LIST}) }}"
        ),
        format!(
            "component Page(rows) {{ VStack {{ inline for r, i in rows {{ {previous} Text(str([r.t, p]))\n slot row(rows) }} }} }}\nfor v in [1, n, 3] {{ let rows = v + n\n Page(rows: [[t: v], [t: rows], [t: n]]) {{ slot row(all) {{ Text(str([all, rows, v])) }} }} }}"
        ),
    ] {
        let (once, copied) = (compiled(&source, Trust::App), compiled(&source, Trust::Untrusted));
        assert!(binds(&once) > binds(&copied), "{source}");
        assert_eq!(shape(&once, &[once.root]), shape(&copied, &[copied.root]), "{source}");
        assert_eq!(warnings(&source, Trust::App), warnings(&source, Trust::Untrusted), "{source}");
        assert_eq!(story(&source, Trust::App), story(&source, Trust::Untrusted), "{source}");
    }
}

#[test]
fn a_picture_without_a_size_still_gets_its_warning() {
    let source = format!(
        "component Page(rows) {{ VStack {{ inline for r, i in rows {{ let p = previous(rows, i)\n Image(\"photo:42\").hidden(p == nil) }} }}.frame(width: 90, height: 90) }}\nPage(rows: {LIST})"
    );
    let found = warnings(&source, Trust::App);
    assert!(found.iter().any(|warning| warning.contains("a picture without a size")), "{found:?}");
    assert_eq!(found, warnings(&source, Trust::Untrusted));
}

#[test]
fn an_action_reads_the_list_after_its_own_change() {
    for read in ["let k = rows; n = k[0].t + 100", "n = previous(rows, 1).t + 100"] {
        let source = loop_page(&format!("let p = previous(rows, i)\n Text(str(p)).onTap {{ n = n + 10; {read} }}"));
        let bytes = compiled(&source, Trust::App).encoded().unwrap();
        let mut page = open(&bytes, Trust::App);
        page.step(&[Event::Set(SlotId(0), Input::Int(2))]).unwrap();
        let instance = taps(&page)[0];
        page.step(&[Event::Activate { instance, property: PropKey::OnTap as u16 }]).unwrap();
        assert_eq!(page.state()[0], Value::Int(112), "{read}");
    }
}

#[test]
fn a_list_that_is_not_certain_to_be_needed_stays_in_the_copies() {
    let rows = |body: &str, list: &str| {
        page("rows", &format!("inline for r, i in rows {{ {body} }}"), &format!("rows: {list}"))
    };
    let call = "let p = previous(rows, i)\n Text(str(p))";
    for source in [
        rows(call, "[[t: n]]"),
        rows(call, "[[t: 1], [t: 2]]"),
        page("rows", &format!("inline for rows, i in rows {{ {call} }}"), &format!("rows: {LIST}")),
        page("rows", &format!("inline for r, rows in rows {{ let i = 1\n {call} }}"), &format!("rows: {LIST}")),
        loop_page(&format!("let rows = r.t\n {call}")),
        loop_page("let p = shown ? previous(rows, i) : nil\n Text(str(p))"),
        loop_page("if shown { let p = previous(rows, i)\n Text(str(p)) }"),
        loop_page("let p = previous(slice(rows, 0, 2), i)\n Text(str(p))"),
        loop_page("let t = r.t\n Text(str([t, count(rows)]))"),
        loop_page("let c = count(rows)\n Text(str(c))"),
        loop_page("Text(\"first\")\n let p = previous(rows, i)\n Text(str(p))"),
        format!(
            "component Page(rows) {{ VStack {{ inline for r, i in rows {{ let p = previous(rows, i)\n if p == nil {{ Text(\"first\") }} else {{ Text(\"other\") }} }} }} }}\ncomponent Outer(list) {{ Page(rows: [[t: list.count], [t: list.count]]) }}\nOuter(list: [n, n + 1])"
        ),
        loop_page("let t = second(rows)\n Text(str(t))"),
        loop_page("let p = previous(rows, i)\n if r.missing != nil { Text(str(p)) }"),
    ] {
        let (once, copied) = (compiled(&source, Trust::App), compiled(&source, Trust::Untrusted));
        assert_eq!((binds(&once), lists_built(&once)), (binds(&copied), lists_built(&copied)), "{source}");
        assert_eq!(story(&source, Trust::App), story(&source, Trust::Untrusted), "{source}");
    }
}

#[test]
fn a_hidden_loop_does_not_build_its_list() {
    let source = page(
        "rows",
        "if shown { inline for r, i in rows { let p = previous(rows, i)\n Text(str(p)) } }",
        &format!("rows: {LIST}"),
    );
    let document = compiled(&source, Trust::App);
    let builds = |node: &loom_compiler::Node| {
        node.kind == NodeKind::Bind
            && node.props.iter().any(|p| match p.value {
                PropValue::Expr(e) => document.exprs[e as usize].code.contains(&Instr::MakeList(4)),
                _ => false,
            })
    };
    let conditional = document.nodes.iter().find(|node| node.kind == NodeKind::Conditional).unwrap();
    let group = &document.nodes[conditional.children[0] as usize];
    assert_eq!(group.children.len(), 1);
    assert!(builds(&document.nodes[group.children[0] as usize]));
    assert_eq!(document.nodes.iter().filter(|node| builds(node)).count(), 1);
}

#[test]
fn known_parts_of_the_list_are_still_known_when_compiling() {
    let source = page(
        "rows",
        "inline for r, i in rows { let p = previous(rows, i)\n Text(rows[0].title)\n Text(str(p))\n if any(slice(rows, 0, i), x => x.title == \"b\") { Text(\"after b\") } }",
        "rows: [[title: \"a\", t: n], [title: \"b\", t: n], [title: \"c\", t: n]]",
    );
    let texts = |trust| {
        let document = compiled(&source, trust);
        assert!(document.nodes.iter().all(|node| node.kind != NodeKind::Conditional));
        let known = document.nodes.iter().filter(|node| node.kind == NodeKind::Text).flat_map(|node| &node.props);
        known.filter(|p| matches!(p.value, PropValue::Constant(_))).cloned().collect::<Vec<_>>()
    };
    assert_eq!(texts(Trust::App).len(), 4);
    assert_eq!(texts(Trust::App), texts(Trust::Untrusted));
}

#[test]
fn a_page_with_254_locals_or_60_stacks_around_the_loop_still_opens() {
    let body = "let p = previous(rows, i)\n Text(str(p))";
    let lets: String = (0..254).map(|i| format!("let a{i} = n + {i}\n")).collect();
    let component = page("rows", &format!("inline for r, i in rows {{ {body} }}"), &format!("rows: {LIST}"));
    let (component, call) = component.rsplit_once('\n').unwrap();
    let full = format!("{component}\nVStack {{ {lets} {call} }}");
    let deep = format!("{component}\n{}{call}{}", "VStack { ".repeat(60), " }".repeat(60));
    std::thread::scope(|scope| {
        let check = || {
            for source in [&full, &deep] {
                assert_eq!(story(source, Trust::App), story(source, Trust::Untrusted));
            }
        };
        std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(scope, check).unwrap().join().unwrap();
    });
}

struct Letters(AtomicUsize);

impl PureHost for Letters {
    fn text_size(&self, _: &str, _: f64, _: i64) -> Option<([f64; 2], i64)> {
        Some(([1., self.0.load(Relaxed) as f64], 1))
    }

    fn reply(&self, _: &str, _: Values<'_>, _: &[Value]) -> Result<Option<Input<'_>>> {
        Ok(None)
    }
}

#[test]
fn a_refresh_asks_the_app_again_for_the_answers_in_the_list() {
    let letters = Letters(AtomicUsize::new(16));
    let source = page(
        "rows",
        "inline for r, i in rows { let p = previous(rows, i)\n Rect().height(p.size[1] ?? 1) }",
        "rows: [[size: text.measure(\"a\", 13)], [size: text.measure(str(n), 13)]]",
    );
    let once = compiled(&source, Trust::App);
    assert_eq!(binds(&once), binds(&compiled(&source, Trust::Untrusted)) + 1);
    let bytes = once.encoded().unwrap();
    let environment = Environment::default().with_pure_host(&letters);
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let mut page = Session::open_with_environment(document, Allowed::App, &[], &[], environment).unwrap();
    let heights = |page: &Session<'_>| -> Vec<_> {
        page.properties().iter().filter(|p| p.key == PropKey::Height as u16).map(|p| page.values().double(p.value)).collect()
    };
    assert_eq!(heights(&page), [Some(1.), Some(16.)]);
    letters.0.store(20, Relaxed);
    page.step(&[Event::Refresh]).unwrap();
    assert_eq!(heights(&page), [Some(1.), Some(20.)]);
}
