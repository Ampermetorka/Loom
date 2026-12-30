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

fn using(nodes: &[Node], keys: &[PropKey]) -> Vec<i32> {
    let mut fields = Vec::new();
    for node in nodes {
        fields.extend(node.props.iter().map(|prop| prop.key as u16));
        fields.push(u16::MAX);
    }
    let keys: Vec<u16> = keys.iter().map(|&key| key as u16).collect();
    let mut found = vec![0; nodes.len()];
    let count = matching(&fields, &keys, &mut found).unwrap();
    found.truncate(count);
    found
}

struct Answers {
    tooltips: BTreeSet<usize>,
    handles: Vec<bool>,
}

fn answers(nodes: &[Node], root: i32) -> Answers {
    let mut input = vec![root];
    for node in nodes {
        input.extend([node.kind as i32, node.props.len() as i32]);
        input.extend(node.props.iter().map(|prop| prop.key as i32));
        input.push(node.children.len() as i32);
        input.extend(&node.children);
    }
    let mut flags = vec![0; nodes.len()];
    assert!(branches(&input, &mut flags));
    Answers {
        tooltips: (0..flags.len()).filter(|&at| flags[at] & 1 != 0).collect(),
        handles: flags.iter().map(|flag| flag & 2 != 0).collect(),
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
fn every_modifier_has_the_answer_of_a_walk_over_the_nodes() {
    let nodes = compiled(ROWS).nodes;
    let walked: BTreeSet<PropKey> = nodes
        .iter()
        .flat_map(|node| node.props.iter().map(|prop| prop.key))
        .collect();
    use PropKey::*;
    for key in [Sticky, ContentTransition, Crossfade, ZIndex, Opacity] {
        assert!(walked.contains(&key), "{key:?}");
    }
    for &key in PropKey::ALL {
        let expected: Vec<i32> = (0..)
            .zip(&nodes)
            .filter(|(_, node)| node.prop(key).is_some())
            .map(|(at, _)| at)
            .collect();
        assert_eq!(using(&nodes, &[key]), expected, "{key:?}");
        assert_eq!(expected.is_empty(), !walked.contains(&key), "{key:?}");
    }
    assert!(!using(&nodes, &[Blend, ZIndex]).is_empty());
    assert!(using(&nodes, &[Blend, Mask]).is_empty());
    assert!(using(&nodes, &[]).is_empty());
}

#[test]
fn changed_nodes_answer_for_their_own_modifiers() {
    use PropKey::{Blend, ContentTransition};
    let old = compiled(ROWS).nodes;
    assert_eq!(
        (
            using(&old, &[Blend]).len(),
            using(&old, &[ContentTransition]).len()
        ),
        (0, 2)
    );
    let blend = compiled("Rect().blend(\"multiply\")").nodes;
    let blend = blend
        .iter()
        .find(|node| node.prop(Blend).is_some())
        .unwrap();
    let mut edited = old.clone();
    let at = edited
        .iter()
        .position(|node| node.kind == NodeKind::Text && node.prop(ContentTransition).is_some())
        .unwrap();
    edited[at]
        .props
        .retain(|prop| prop.key != ContentTransition);
    edited[at]
        .props
        .extend(blend.props.iter().filter(|prop| prop.key == Blend).cloned());
    assert_eq!(using(&edited, &[Blend]), [at as i32]);
    assert_eq!(using(&edited, &[ContentTransition]).len(), 1);

    let spacer = node(NodeKind::Spacer, vec![], &[]);
    assert!(using(std::slice::from_ref(&spacer), &[Blend]).is_empty());
    assert_eq!(using(&[spacer.clone(), blend.clone()], &[Blend]), [1]);
    assert!(using(&[spacer.clone(), node(blend.kind, vec![], &[])], &[Blend]).is_empty());
    assert_eq!(using(std::slice::from_ref(blend), &[Blend]), [0]);
    assert!(using(&[], &[Blend]).is_empty());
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
        let handlers = using(&source.nodes, &[PropKey::OnAppear, PropKey::OnDisappear]);
        assert_eq!(!handlers.is_empty(), expected, "{modifier}");
        assert_eq!(
            answers(&source.nodes, source.root).handles[source.root as usize],
            expected,
            "{modifier}"
        );
        assert!(using(&source.nodes, &[PropKey::RowPin]).is_empty());
    }
}

#[test]
fn a_node_that_contains_itself_ends_the_walk() {
    let tooltip = Prop::new(PropKey::Tooltip, PropValue::Constant(Value::string("a")));
    let appear = Prop::new(PropKey::OnAppear, PropValue::Action(0));
    let nodes = [
        node(NodeKind::List, vec![], &[1, 9]),
        node(NodeKind::Vstack, vec![], &[0, 1, 2]),
        node(NodeKind::Rect, vec![tooltip, appear], &[]),
    ];
    let found = answers(&nodes, 0);
    assert!(found.handles[0]);
    assert!(!found.handles[2]);
    assert_eq!(found.tooltips, [0, 1, 2].into());
}

#[test]
fn shared_and_detached_branches_follow_the_root() {
    let leaf = vec![
        Prop::new(PropKey::Tooltip, PropValue::Constant(Value::string("help"))),
        Prop::new(PropKey::OnDisappear, PropValue::Action(0)),
    ];
    let nodes = [
        node(NodeKind::Text, leaf, &[]),
        node(NodeKind::List, vec![], &[0]),
        node(NodeKind::Group, vec![], &[0]),
        node(NodeKind::Vstack, vec![], &[1, 2]),
    ];
    let found = answers(&nodes, 3);
    assert_eq!(found.tooltips, [0, 1, 2, 3].into());
    assert!(!found.handles[0]);
    let found = answers(&nodes, 1);
    assert_eq!(found.tooltips, [0, 1].into());
    assert!(found.handles[2]);
}

#[test]
fn a_binding_is_secret_until_its_field_is_not_secure_any_more() {
    let secret = |secure: [i32; 2]| {
        let field = [
            NodeKind::TextField as i32,
            2,
            PropKey::Binding as i32,
            1,
            0,
            PropKey::Secure as i32,
        ];
        let mut flags = [0; 1];
        assert!(secrets(&[&field[..], &secure].concat(), &mut flags));
        flags == [1]
    };
    assert!(secret([2, 0]));
    assert!(!secret([0, 0]));
}
