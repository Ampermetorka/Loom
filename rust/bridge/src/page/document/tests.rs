use super::*;
use loom_compiler::{
    Document as Source, Node, NodeKind, Options, Prop, PropValue, Trust, Value, compile,
    libraries::Libraries,
};
use std::collections::BTreeSet;

const ROWS: &str = r#"
state rows = [1, 2, 3]
state n = 1
List {
    for r in rows key r {
        Text("\(r)").sticky(true)
        HStack {
            Text("\(n)").contentTransition("numeric")
            Image("a").crossfade(0.2)
            VStack { Text("x") }.contentTransition("fade").opacity(0.5)
        }.zIndex(1).padding(4)
    }
}
"#;

const HANDLED: &str = r#"
state rows = [1, 2, 3]
state shown = 0
component Cell(title) {
    VStack {
        Text(title).tooltip("whole title")
        Rect().onAppear { shown = shown + 1 }
    }
}
VStack {
    List { for r in rows key r { Cell(title: "\(r)") } }
    List { for r in rows key r { Text("\(r)") } }
    List { for r in rows key r { if r > 1 { HStack { Text("\(r)").onDisappear { shown = shown - 1 } } } } }
}
"#;

fn compiled(source: &str) -> Source {
    let options = Options {
        trust: Trust::Untrusted,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document
}

fn node(kind: NodeKind, props: Vec<Prop>, children: &[i32]) -> Node {
    Node::new(kind, props, children.to_vec())
}

struct Answers {
    tooltips: BTreeSet<usize>,
    handles: Vec<bool>,
}

fn counted(nodes: &[Node], root: i32) -> Vec<u32> {
    let mut document = compiled(HANDLED);
    document.nodes = nodes.to_vec();
    document.root = root;
    let bytes = document.encoded().unwrap();
    super::node_facts::nodes(&decode(&bytes, DecodeProfile::Bundled).unwrap())
}

fn using(nodes: &[Node], fact: u32) -> Vec<i32> {
    let flags = counted(nodes, 0);
    (0..flags.len()).filter(|&at| flags[at] & fact != 0).map(|at| at as i32).collect()
}

fn answers(nodes: &[Node], root: i32) -> Answers {
    let flags = counted(nodes, root);
    Answers {
        tooltips: (0..flags.len()).filter(|&at| flags[at] & super::node_facts::HOLDS_TOOLTIP != 0).collect(),
        handles: flags.iter().map(|flag| flag & super::node_facts::HOLDS_APPEARANCE != 0).collect(),
    }
}

fn holds(nodes: &[Node], start: usize, keys: &[PropKey]) -> bool {
    fn visit(nodes: &[Node], at: usize, keys: &[PropKey], seen: &mut BTreeSet<usize>) -> bool {
        at < nodes.len()
            && seen.insert(at)
            && (keys.iter().any(|&key| nodes[at].prop(key).is_some())
                || nodes[at]
                    .children
                    .iter()
                    .any(|&child| visit(nodes, child as usize, keys, seen)))
    }
    visit(nodes, start, keys, &mut BTreeSet::new())
}

#[test]
fn every_counted_modifier_has_the_answer_of_a_walk_over_the_nodes() {
    use super::node_facts::{ANIMATES, CUBE, MATCHES_GEOMETRY, TILTS, TIMED};
    use PropKey::*;
    let nodes = compiled(concat!(
        "state on = false\n",
        "VStack { Text(\"a\").animation(on) Text(\"b\").matchedGeometry(\"m\") Rect().cube() ",
        "Rect().pointerTransform() Text(\"c\") Image(\"d\").speed(2) }"
    ))
    .nodes;
    let facts: [(u32, &[PropKey]); 5] = [
        (ANIMATES, &[Animation, ColorAnimation, Keyframes, MatchedGeometry]),
        (MATCHES_GEOMETRY, &[MatchedGeometry]),
        (TIMED, &[Speed, TimeOffset, BeginTime]),
        (CUBE, &[Cube]),
        (TILTS, &[PointerTransform]),
    ];
    for (fact, keys) in facts {
        let expected: Vec<i32> = (0..nodes.len() as i32)
            .filter(|&at| keys.iter().any(|&key| nodes[at as usize].prop(key).is_some()))
            .collect();
        assert_eq!(using(&nodes, fact), expected, "{keys:?}");
    }
}

#[test]
fn a_document_says_which_properties_it_sets_and_which_text_has_its_own_font() {
    use super::node_facts::STYLED_TEXT;
    let marked = |source: &str| {
        let document = compiled(source);
        let bytes = document.encoded().unwrap();
        let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let words = super::tables::tail(&decoded);
        let set: BTreeSet<u16> = (0..(words.len() - 2) as u16 * 32)
            .filter(|&key| words[2 + usize::from(key / 32)] & 1 << (key % 32) != 0)
            .collect();
        let walked: BTreeSet<u16> =
            document.nodes.iter().flat_map(|node| node.props.iter().map(|prop| prop.key as u16)).collect();
        assert_eq!(set, walked, "{source}");
        super::node_facts::nodes(&decoded).iter().filter(|&&facts| facts & STYLED_TEXT != 0).count()
    };
    assert_eq!(marked("VStack { Text(\"a\") Image(\"b\").font(.title).onTap { } }"), 0);
    assert_eq!(marked("VStack { Text(\"a\").font(.title) Text(\"b\").fontWeight(.bold) Text(\"c\") }"), 2);
}

#[test]
fn a_secure_field_marks_the_slot_it_writes() {
    let document = compiled(concat!(
        "state password = \"\"\nstate name = \"\"\nstate hidden = true\n",
        "VStack { TextField(\"\", text: $password).secure(hidden) TextField(\"\", text: $name).secure(false) }"
    ));
    let bytes = document.encoded().unwrap();
    let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    assert_eq!(super::node_facts::secrets(&decoded), [true, false, false]);
}

#[test]
fn appearance_and_tooltip_answers_match_a_walk() {
    use PropKey::{OnAppear, OnDisappear, Tooltip};
    let assert_walked = |nodes: &[Node], root: i32| {
        let found = answers(nodes, root);
        for (at, node) in nodes.iter().enumerate() {
            let under = node
                .children
                .iter()
                .any(|&child| holds(nodes, child as usize, &[OnAppear, OnDisappear]));
            assert_eq!(found.handles[at], under, "{at}");
            assert_eq!(
                found.tooltips.contains(&at),
                holds(nodes, at, &[Tooltip]),
                "{at}"
            );
        }
        found
    };
    let source = compiled(HANDLED);
    let found = assert_walked(&source.nodes, source.root);
    let lists = source
        .nodes
        .iter()
        .zip(&found.handles)
        .filter(|(node, _)| node.kind == NodeKind::List);
    let handled: Vec<bool> = lists.map(|(_, &handles)| handles).collect();
    assert_eq!(handled, [true, false, true]);
    let mut edited = source.nodes;
    for node in &mut edited {
        node.props
            .retain(|prop| ![OnAppear, Tooltip].contains(&prop.key));
    }
    let found = assert_walked(&edited, source.root);
    assert!(found.tooltips.is_empty());
    assert!(found.handles.contains(&true));
}

#[test]
fn a_modifier_of_appearance_marks_the_page_and_a_tap_does_not() {
    for (modifier, expected) in [("onAppear", true), ("onDisappear", true), ("onTap", false)] {
        let source = compiled(&format!(
            "state n = 0\nVStack {{ Text(\"a\").{modifier} {{ n = 1 }} }}"
        ));
        assert_eq!(
            answers(&source.nodes, source.root).handles[source.root as usize],
            expected,
            "{modifier}"
        );
    }
}

#[test]
fn nodes_tell_what_lists_and_scroll_areas_need_from_a_host() {
    use super::node_facts::{HOLDS_SCROLLS, LIVE_SCROLL_STYLE, ROW_KEY_IS_LOCAL, ROWS_SIZED};
    let flags = |source: &str| {
        let document = compiled(source);
        let bytes = document.encoded().unwrap();
        super::node_facts::nodes(&decode(&bytes, DecodeProfile::Bundled).unwrap())
            .into_iter()
            .zip(document.nodes.iter().map(|node| node.kind))
            .collect::<Vec<_>>()
    };
    let areas = flags("VStack { HStack { Text(\"a\") } Group { if true { ScrollView(.horizontal) { Text(\"b\") } } } }");
    for (facts, kind) in &areas {
        let holds = matches!(kind, NodeKind::Vstack | NodeKind::Group | NodeKind::Conditional);
        assert_eq!(facts & HOLDS_SCROLLS != 0, holds, "{kind:?}");
        assert_eq!(facts & LIVE_SCROLL_STYLE, 0);
    }
    let list = |source: &str| {
        flags(source)
            .into_iter()
            .find(|(_, kind)| *kind == NodeKind::ForEach)
            .map(|(facts, _)| facts & (ROWS_SIZED | ROW_KEY_IS_LOCAL))
    };
    let items = "state items = [1]\nstate base = 2\non go { base = 3 }\n";
    assert_eq!(list(&format!("{items}VStack {{ for i in items key i {{ Text(i) }} }}")), Some(ROW_KEY_IS_LOCAL));
    assert_eq!(list(&format!("{items}VStack {{ for i in items key i + base {{ Text(i) }} }}")), Some(0));
    assert_eq!(
        list(&format!("{items}ScrollView {{ LazyVStack {{ for i in items key i {{ Text(i) }}.rowHeight(20) }} }}")),
        Some(ROWS_SIZED | ROW_KEY_IS_LOCAL)
    );
}

#[test]
fn the_decoder_answers_which_kinds_the_nodes_of_a_document_have() {
    let document = compiled("VStack { Text(\"a\") if true { HStack { Rect() } } }");
    let bytes = document.encoded().unwrap();
    let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let words = super::tables::tail(&decoded);
    let kinds = u64::from(words[0]) | u64::from(words[1]) << 32;
    for node in &document.nodes {
        assert!(kinds & 1 << node.kind as u8 != 0, "{:?}", node.kind);
    }
    assert_eq!(kinds.count_ones(), document.nodes.iter().map(|node| node.kind as u8).collect::<BTreeSet<_>>().len() as u32);
}

#[test]
fn a_node_says_whether_its_node3d_names_a_model_file() {
    use super::node_facts::HOLDS_MODEL;
    let record = |pairs: &[(&str, &str)]| {
        Value::Record(loom_compiler::Record::from_pairs(
            pairs.iter().map(|&(key, value)| (key.into(), Value::string(value))),
        ))
    };
    let held = |value: PropValue, expression: Option<&[(&str, &str)]>| {
        let mut document = compiled("VStack { Rect() }");
        if let Some(pairs) = expression {
            let mut code: Vec<_> = pairs.iter().map(|&(_, value)| loom_compiler::Instr::Push(Value::string(value))).collect();
            code.push(loom_compiler::Instr::MakeRecord(pairs.iter().map(|&(key, _)| key.into()).collect()));
            document.exprs = vec![loom_compiler::Expr::new(code)];
        }
        document.nodes[1].props.push(Prop::new(PropKey::Node3d, value));
        let bytes = document.encoded().unwrap();
        let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
        super::node_facts::nodes(&decoded).iter().any(|facts| facts & HOLDS_MODEL != 0)
    };
    assert!(held(PropValue::Constant(record(&[("kind", "model")])), None));
    assert!(!held(PropValue::Constant(record(&[("kind", "box"), ("asset", "a")])), None));
    assert!(!held(PropValue::Constant(Value::string("model")), None));
    assert!(held(PropValue::Expr(0), Some(&[("kind", "box"), ("asset", "a")])));
    assert!(!held(PropValue::Expr(0), Some(&[("kind", "model")])));
}
