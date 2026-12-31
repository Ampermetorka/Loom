use loom_svg::{
    Content, Limits, compile,
    vector::{
        Node, Verb,
        Verb::{Close, Cubic, Line, Move, Quad},
    },
};

fn content(verbs: &[u8], scalar_count: u8) -> Content {
    Content {
        verbs: verbs.to_vec(),
        points: (0..scalar_count).map(f32::from).collect(),
        ..Content::default()
    }
}

fn assert_steps(content: &Content, node: &Node, expected: &[(Verb, &[f32])]) {
    let mut expected = expected.iter().copied();
    content.steps(node, |verb, points| {
        assert_eq!(Some((verb, points)), expected.next());
    });
    assert_eq!(expected.next(), None);
}

#[test]
fn every_verb_takes_its_own_points() {
    let drawing = content(&[0, 1, 2, 3, 4, 1], 16);
    let node = Node {
        verb_count: 6,
        ..Node::default()
    };
    assert_steps(
        &drawing,
        &node,
        &[
            (Move, &[0., 1.]),
            (Line, &[2., 3.]),
            (Quad, &[4., 5., 6., 7.]),
            (Cubic, &[8., 9., 10., 11., 12., 13.]),
            (Close, &[]),
            (Line, &[14., 15.]),
        ],
    );
}

#[test]
fn a_shape_reads_only_its_own_verbs_and_points() {
    let drawing = content(&[0, 1, 0, 1, 4, 0], 10);
    let node = Node {
        verb_start: 2,
        verb_count: 3,
        point_start: 4,
        ..Node::default()
    };
    assert_steps(
        &drawing,
        &node,
        &[(Move, &[4., 5.]), (Line, &[6., 7.]), (Close, &[])],
    );
    assert_steps(
        &drawing,
        &Node {
            verb_start: 3,
            verb_count: 0,
            ..node
        },
        &[],
    );
}

#[test]
fn a_damaged_shape_stops_before_the_first_bad_step() {
    let node = Node {
        verb_count: 3,
        ..Node::default()
    };
    assert_steps(&content(&[0, 3, 4], 6), &node, &[(Move, &[0., 1.])]);
    assert_steps(
        &content(&[0, 4], 2),
        &Node {
            verb_count: 4,
            ..node
        },
        &[(Move, &[0., 1.]), (Close, &[])],
    );
    assert_steps(&content(&[0, 9, 1], 6), &node, &[(Move, &[0., 1.])]);
}

#[test]
fn compiled_svg_steps_start_at_the_node_offsets() {
    let drawing = compile(
        r#"<svg viewBox="0 0 64 64">
          <path d="M60 60 L61 61"/>
          <path d="M1 2 L3 4 Q5 6 7 8 C9 10 11 12 13 14 Z M15 16"/>
        </svg>"#,
        &Limits::APP,
    )
    .unwrap()
    .vector;
    let node = drawing.nodes.last().unwrap();
    assert!(node.verb_start > 0 && node.point_start > 0);
    assert_steps(
        &drawing,
        node,
        &[
            (Move, &[1., 2.]),
            (Line, &[3., 4.]),
            (Quad, &[5., 6., 7., 8.]),
            (Cubic, &[9., 10., 11., 12., 13., 14.]),
            (Close, &[]),
            (Move, &[15., 16.]),
        ],
    );
}
