#![forbid(unsafe_code)]

#[path = "../../runtime/tests/layout_support/cells.rs"]
mod cells;
#[path = "../../runtime/tests/layout_support/mod.rs"]
pub mod layout_support;
mod page_source;

use page_source::{compile_page, realize_all};

use cells::Cells;
use layout_support::open;
use loom_runtime::{
    identity::InstanceId,
    layout::{box_model::Size, page::PageLayout, tree::Kind},
    model::{SlotId, Trust, Value},
    session::{Event, Input, Instance, ListOp, Session},
};

fn loops(session: &Session<'_>) -> Vec<(u32, InstanceId)> {
    let mut loops: Vec<_> = session
        .instances()
        .iter()
        .enumerate()
        .filter(|(_, instance)| instance.kind == Kind::ForEach as u8)
        .map(|(index, instance)| (instance.node, index as u32, instance.identity))
        .collect();
    loops.sort_by_key(|item| item.0.0);
    loops
        .into_iter()
        .map(|(_, index, id)| (index, id))
        .collect()
}

fn rows<'a>(session: &'a Session<'_>, parent: u32) -> Vec<(usize, &'a Instance)> {
    session
        .instances()
        .iter()
        .enumerate()
        .filter(|(_, row)| row.parent == Some(parent))
        .collect()
}

fn items<'a>(
    title: &'a str,
    key: &'a str,
    id: Option<Input<'static>>,
) -> Vec<(&'static str, Input<'a>)> {
    let mut fields = vec![("key", Input::Text(key)), ("title", Input::Text(title))];
    if let Some(id) = id {
        fields.push(("id", id));
    }
    fields
}

fn show_items(session: &mut Session<'_>, a: &[(&str, Input<'_>)], b: &[(&str, Input<'_>)]) {
    session
        .step(&[Event::Set(
            SlotId(0),
            Input::List(&[Input::Record(a), Input::Record(b)]),
        )])
        .unwrap();
}

fn text_keys(session: &Session<'_>) -> Vec<String> {
    rows(session, loops(session)[0].0)
        .iter()
        .map(|(_, row)| session.values().text(row.row_key.unwrap()).unwrap())
        .collect()
}

#[test]
fn missing_optional_id_uses_key() {
    let data = compile_page(OPTIONAL_ID);
    let mut session = open(&data, &[], Trust::App);
    let a = items("A", "a", Some(Input::Null));
    let b = items("B", "b", Some(Input::Null));
    show_items(&mut session, &a, &b);
    assert_eq!(text_keys(&session), ["a", "b"]);
    let ids = |session: &Session<'_>| {
        rows(session, loops(session)[0].0)
            .iter()
            .map(|(_, row)| row.identity)
            .collect::<Vec<_>>()
    };
    let before = ids(&session);
    show_items(&mut session, &b, &a);
    assert_eq!(text_keys(&session), ["b", "a"]);
    assert_eq!(ids(&session), [before[1], before[0]]);
}

#[test]
fn present_optional_id_wins() {
    let data = compile_page(OPTIONAL_ID);
    let mut session = open(&data, &[], Trust::App);
    show_items(
        &mut session,
        &items("A", "a", Some(Input::Int(7))),
        &items("B", "b", None),
    );
    assert_eq!(text_keys(&session), ["7", "b"]);
    assert_eq!(
        rows(&session, loops(&session)[0].0)[0].1.row_key,
        Some(Value::Int(7))
    );
}

#[test]
fn reorderable_rows_use_key_fallback() {
    let data = compile_page(OPTIONAL_REORDER);
    let mut session = open(&data, &[], Trust::App);
    show_items(
        &mut session,
        &items("A", "a", Some(Input::Null)),
        &items("B", "b", Some(Input::Int(3))),
    );
    assert_eq!(text_keys(&session), ["a", "3"]);
    assert_eq!(
        rows(&session, loops(&session)[0].0)[1].1.row_key,
        Some(Value::Int(3))
    );
}

fn realize_loops(session: &mut Session<'_>, lazy: bool) {
    for (_, id) in loops(session) {
        assert_eq!(session.lazy_rows(id).is_some(), lazy);
        if lazy {
            realize_all(session, id, 2);
        }
    }
}

fn loop_rows(session: &Session<'_>, page: &PageLayout) -> Vec<Vec<(InstanceId, Value, u32)>> {
    loops(session)
        .iter()
        .map(|&(parent, _)| {
            rows(session, parent)
                .iter()
                .enumerate()
                .map(|(position, &(at, row))| {
                    let scroll = session
                        .instances()
                        .iter()
                        .enumerate()
                        .find(|(_, instance)| {
                            instance.parent == Some(at as u32)
                                && instance.kind == Kind::HScroll as u8
                        })
                        .unwrap()
                        .0;
                    if let Some(index) = row.row_index {
                        assert_eq!(index as usize, position);
                        if session
                            .lazy_rows(session.instances()[parent as usize].identity)
                            .is_some()
                        {
                            assert_eq!(page.layout.n(page.element(at).unwrap()).row, index);
                        }
                        assert_eq!(
                            session.instance_locals(at as u32).unwrap().last(),
                            Some(&Value::Int(index.into()))
                        );
                    }
                    (
                        row.identity,
                        row.row_key.unwrap(),
                        page.element(scroll).unwrap(),
                    )
                })
                .collect()
        })
        .collect()
}

fn check_loops(code: &str, lazy: bool, ranks: [i64; 2]) {
    let data = compile_page(code);
    let first = [("id", Input::Int(1)), ("rank", Input::Int(ranks[0]))];
    let second = [("id", Input::Int(2)), ("rank", Input::Int(ranks[1]))];
    let mut session = open(
        &data,
        &[(
            SlotId(0),
            Input::List(&[Input::Record(&first), Input::Record(&second)]),
        )],
        Trust::App,
    );
    let viewport = Size {
        width: 320.0,
        height: 240.0,
    };
    let mut page = PageLayout::default();
    page.layout(&session, &mut Cells, viewport).unwrap();
    realize_loops(&mut session, lazy);
    if lazy {
        page.layout(&session, &mut Cells, viewport).unwrap();
        for (index, _) in loops(&session) {
            assert!(
                page.layout
                    .tree
                    .rows(page.element(index as usize).unwrap())
                    .valid
            );
        }
    }
    let before = loop_rows(&session, &page);
    assert_eq!(before.len(), 2);
    let keys = [[1, 2], ranks];
    let offsets = [[10.0, 11.0], [20.0, 21.0]];
    for (index, rows) in before.iter().enumerate() {
        assert_eq!(
            rows.iter().map(|row| row.1).collect::<Vec<_>>(),
            keys[index].map(Value::Int)
        );
        for (&(_, _, scroll), offset) in rows.iter().zip(offsets[index]) {
            assert!(page.scroll_by(scroll, offset));
        }
    }
    let ops = [
        ListOp::Remove {
            key: Input::Int(1),
            at: None,
        },
        ListOp::Remove {
            key: Input::Int(2),
            at: None,
        },
        ListOp::Insert {
            at: 0,
            record: Input::Record(&second),
        },
        ListOp::Insert {
            at: 1,
            record: Input::Record(&first),
        },
    ];
    assert!(session.apply_list_ops(SlotId(0), None, &ops).unwrap());
    let Value::List(items) = session.state()[0] else {
        panic!("expected state rows")
    };
    let values = session.values();
    let inputs = values.list(items).unwrap();
    assert_eq!(inputs.len(), 2);
    for (&record, (id, rank)) in inputs.iter().zip([(2, ranks[1]), (1, ranks[0])]) {
        assert_eq!(values.lookup(record, "id").unwrap(), Value::Int(id));
        assert_eq!(values.lookup(record, "rank").unwrap(), Value::Int(rank));
    }
    realize_loops(&mut session, lazy);
    page.sync(&session).unwrap();
    let after = loop_rows(&session, &page);
    assert_eq!(after.len(), before.len());
    for (index, (now, old)) in after.iter().zip(&before).enumerate() {
        assert_eq!(now.len(), old.len());
        for (row, (new, prior)) in now.iter().zip(old.iter().rev()).enumerate() {
            assert_eq!(new.1, prior.1, "key in loop {index}, ranks {ranks:?}");
            assert_eq!(new.0, prior.0, "identity in loop {index}, ranks {ranks:?}");
            assert_eq!(page.layout.offset(new.2).x, offsets[index][1 - row]);
        }
    }
}

#[test]
fn eager_loops_keep_own_keys() {
    for ranks in [[101, 102], [2, 1]] {
        check_loops(LOOPS_EAGER, false, ranks);
    }
}

#[test]
fn lazy_loops_keep_own_keys() {
    for ranks in [[101, 102], [2, 1]] {
        check_loops(LOOPS_LAZY, true, ranks);
    }
}

#[test]
fn matching_loops_keep_their_own_keys() {
    for (code, lazy) in [(LOOPS_EAGER, false), (LOOPS_LAZY, true)] {
        check_loops(code, lazy, [1, 2]);
    }
}

const OPTIONAL_ID: &str = r#"type Item { id: int?, key: string, title: string }
state items: [Item] = []
VStack { for item in items { Text(item.title) } }"#;

const OPTIONAL_REORDER: &str = r#"type Item { id: int?, key: string, title: string }
state items: [Item] = []
VStack { for item in items { Text(item.title) }.onMove { items = items } }"#;

const LOOPS_EAGER: &str = r#"state rows = []
VStack {
    VStack { for row in rows key row.id { ScrollView(.horizontal) { Rect().frame(width: 900, height: 20) }.frame(height: 20) } }
    VStack { for row in rows key row.rank { ScrollView(.horizontal) { Rect().frame(width: 900, height: 20) }.frame(height: 20) } }
}"#;

const LOOPS_LAZY: &str = r#"state rows = []
VStack {
    ScrollView {
        List(spacing: 0) {
            for row in rows key row.id { ScrollView(.horizontal) { Rect().frame(width: 900, height: 20) }.frame(height: 20) }.rowHeight(20)
        }
    }.frame(height: 100)
    ScrollView {
        List(spacing: 0) {
            for row in rows key row.rank { ScrollView(.horizontal) { Rect().frame(width: 900, height: 20) }.frame(height: 20) }.rowHeight(20)
        }
    }.frame(height: 100)
}"#;
