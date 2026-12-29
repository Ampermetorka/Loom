#![forbid(unsafe_code)]

#[path = "../../runtime/tests/layout_support/mod.rs"]
pub mod layout_support;
mod page_source;

#[path = "page_source/dice.rs"]
mod dice;
use dice::Dice;
use loom_compiler::PropKey;
use loom_tools::runner::values::export;
use page_source::{compile_page, realize_all, visible_indices};

use layout_support::{open, property};
use loom_runtime::{
    identity::InstanceId,
    layout::tree::Kind,
    model::{SlotId, Trust, Value},
    session::{Event, HostRows, Input, ListOp, Session},
};

fn test_selectors(code: &str, check: impl FnOnce(&mut Session<'_>, InstanceId)) {
    let data = compile_page(code);
    let items: Vec<_> = (0..14).map(|id| (id, id)).collect();
    let mut session = item_inputs(&items, |inputs| {
        open(
            &data,
            &[
                (SlotId(0), Input::List(inputs)),
                (SlotId(1), Input::List(&inputs[..4])),
            ],
            Trust::App,
        )
    });
    let list = session
        .instances()
        .iter()
        .find(|i| session.lazy_rows(i.identity).is_some())
        .unwrap()
        .identity;
    check(&mut session, list);
}

fn hidden(session: &Session<'_>, list: InstanceId, index: u32) -> bool {
    let instances = session.instances();
    let parent = instances.iter().position(|i| i.identity == list).unwrap();
    let row = instances
        .iter()
        .position(|i| i.parent == Some(parent as u32) && i.row_index == Some(index))
        .unwrap();
    let child = instances
        .iter()
        .position(|i| i.parent == Some(row as u32))
        .unwrap();
    property(session, child, PropKey::Hidden as u16) == Some(Value::Bool(true))
}

fn between(
    session: &mut Session<'_>,
    list: InstanceId,
    slot: SlotId,
    before: Input<'_>,
    after: Input<'_>,
) {
    session.step(&[Event::Rows(list, 0..1)]).unwrap();
    session.step(&[Event::Set(slot, before)]).unwrap();
    session.step(&[Event::RowsWith(list, 0..1, &[9])]).unwrap();
    assert!(hidden(session, list, 9));
    session.step(&[Event::Set(slot, after)]).unwrap();
    assert!(!hidden(session, list, 9));
}

#[test]
fn row_built_between_two_values() {
    for last in [2, 3] {
        test_selectors(
            &selector_page("Rect().hidden(pick == it.id)"),
            |session, list| {
                between(session, list, SlotId(2), Input::Int(9), Input::Int(last));
            },
        );
    }
}

#[test]
fn row_built_between_two_lists() {
    test_selectors(
        &selector_page("Rect().hidden(chosen.contains(it.id))"),
        |session, list| {
            between(
                session,
                list,
                SlotId(8),
                Input::List(&[Input::Int(9)]),
                Input::List(&[]),
            );
        },
    );
}

#[test]
fn environment_refresh_preserves_final_selection() {
    test_selectors(
        &selector_page("Rect().hidden(pick == it.id)"),
        |session, list| {
            realize_all(session, list, 14);
            session
                .step(&[Event::Set(SlotId(2), Input::Int(9))])
                .unwrap();
            session.refresh_environment(Default::default()).unwrap();
            session
                .step(&[Event::Set(SlotId(2), Input::Int(2))])
                .unwrap();
            assert_eq!(
                (0..14)
                    .filter(|&i| hidden(session, list, i))
                    .collect::<Vec<_>>(),
                [2]
            );
        },
    );
}

#[test]
fn reorder_realizes_display_items() {
    let data = compile_page(REORDERED_ITEMS);
    let mut session = open(&data, &[], Trust::Untrusted);
    let (at, id) = session
        .instances()
        .iter()
        .enumerate()
        .find_map(|(at, item)| {
            session.lazy_rows(item.identity).map(|(count, _)| {
                assert_eq!(count, 100);
                (at as u32, item.identity)
            })
        })
        .unwrap();
    for (from, to) in [(0, 5), (99, 0)] {
        session
            .step(&[Event::Move {
                instance: at,
                from,
                to,
            }])
            .unwrap();
    }
    let order = [0, 1, 4, 5, 6, 99];
    for end in 1..=order.len() {
        session
            .step(&[Event::RowsWith(id, 0..0, &order[..end])])
            .unwrap();
    }
    for (row, item) in [(0, 99), (1, 1), (5, 5), (6, 0), (99, 98)] {
        let index = session
            .instances()
            .iter()
            .position(|i| i.parent == Some(at) && i.row_index == Some(row))
            .unwrap();
        let locals = session.instance_locals(index as u32).unwrap();
        assert_eq!(
            &locals[locals.len() - 2..],
            &[Value::Int(item), Value::Int(row.into())]
        );
    }
    session
        .step(&[Event::RowsWith(id, 0..2, &[4, 6, 99])])
        .unwrap();
    session
        .step(&[Event::RowsWith(id, 1..2, &[4, 6, 99])])
        .unwrap();
    assert_eq!(visible_indices(&session, at as usize), [1, 4, 6, 99]);
    assert!(
        session
            .step(&[Event::Move {
                instance: at,
                from: 0,
                to: 100
            }])
            .is_err()
    );
}

const WORDS: [&str; 5] = ["w0", "w1", "w2", "w3", "w4"];
const SELECTORS: [u32; 7] = [2, 3, 4, 5, 6, 7, 8];

fn item_inputs<R>(items: &[(i64, i64)], test: impl FnOnce(&[Input<'_>]) -> R) -> R {
    let cells: Vec<_> = items
        .iter()
        .map(|&(id, _)| {
            std::array::from_fn::<_, 3, _>(|offset| [("id", Input::Int((id + offset as i64) % 14))])
        })
        .collect();
    let lists: Vec<_> = cells
        .iter()
        .map(|cells| cells.each_ref().map(|cell| Input::Record(cell)))
        .collect();
    let rows: Vec<_> = items
        .iter()
        .zip(&lists)
        .map(|(&(id, tag), cells)| {
            [
                ("id", Input::Int(id)),
                ("tag", Input::Int(tag)),
                ("word", Input::Text(WORDS[id as usize % 5])),
                ("ratio", Input::Double((id % 6) as f64 / 2.0)),
                ("flag", Input::Bool(id % 2 == 0)),
                ("cells", Input::List(cells)),
            ]
        })
        .collect();
    let values: Vec<_> = rows.iter().map(|row| Input::Record(row)).collect();
    test(&values)
}

fn row_list(session: &Session<'_>) -> (usize, InstanceId, u32) {
    session
        .instances()
        .iter()
        .enumerate()
        .find_map(|(at, i)| {
            let parent = &session.instances()[i.parent? as usize];
            if parent.kind != Kind::List as u8 {
                return None;
            }
            let (count, _) = session.lazy_rows(i.identity)?;
            Some((at, i.identity, count))
        })
        .unwrap()
}

fn nested_cells(session: &mut Session<'_>) {
    let lists: Vec<_> = session
        .instances()
        .iter()
        .filter_map(|i| {
            let parent = &session.instances()[i.parent? as usize];
            (parent.kind == Kind::HList as u8)
                .then(|| (i.identity, session.lazy_rows(i.identity).unwrap().0))
        })
        .collect();
    for (id, count) in lists {
        realize_all(session, id, count);
    }
}

#[derive(Debug, PartialEq)]
struct Element {
    kind: u8,
    row: Option<u32>,
    style: [Option<loom_compiler::Value>; 4],
    children: usize,
}

fn subtree(session: &Session<'_>, at: usize, shape: &mut Vec<Element>) {
    let mut children: Vec<_> = session
        .instances()
        .iter()
        .enumerate()
        .filter(|(_, item)| item.parent == Some(at as u32))
        .collect();
    if session
        .lazy_rows(session.instances()[at].identity)
        .is_some()
    {
        children.sort_by_key(|(_, row)| row.row_index);
    }
    let instance = &session.instances()[at];
    let style = [
        PropKey::Text,
        PropKey::Hidden,
        PropKey::Opacity,
        PropKey::ZIndex,
    ]
    .map(|key| property(session, at, key as u16).map(|v| export(session.values(), v).unwrap()));
    shape.push(Element {
        kind: instance.kind,
        row: instance.row_index,
        style,
        children: children.len(),
    });
    for (child, _) in children {
        subtree(session, child, shape);
    }
}

fn row_shape(session: &Session<'_>, at: usize, index: u32) -> Vec<Element> {
    let row = session
        .instances()
        .iter()
        .position(|i| i.parent == Some(at as u32) && i.row_index == Some(index))
        .unwrap();
    let mut result = Vec::new();
    subtree(session, row, &mut result);
    result
}

fn edit_list(session: &mut Session<'_>, op: ListOp<'_>) {
    assert!(session.apply_list_ops(SlotId(0), None, &[op]).unwrap());
}

fn selectors_match_fresh(code: &[u8], number: usize, seed: usize) {
    let state_cells: Vec<_> = (0..4).map(|id| (id, id)).collect();
    let mut items: Vec<_> = (0..14).map(|id| (id, id)).collect();
    let mut live = item_inputs(&state_cells, |cells| {
        item_inputs(&items, |items| {
            open(
                code,
                &[
                    (SlotId(0), Input::List(items)),
                    (SlotId(1), Input::List(cells)),
                ],
                Trust::App,
            )
        })
    });
    live.project_changes(&[]).unwrap();
    let mut next_id = 14;
    let mut dice = Dice((number * 1_000_003 + seed) as u64);
    for _ in 0..80 {
        let index = dice.next(14);
        let (parent, _, count) = row_list(&live);
        let operation = dice.next(if seed.is_multiple_of(2) { 18 } else { 14 });
        match operation {
            0..=2 => {
                for _ in 0..=dice.next(4) {
                    live.step(&[Event::Set(SlotId(2), Input::Int(dice.next(14) as i64))])
                        .unwrap();
                }
            }
            3 | 4 => {
                let slot = SELECTORS[dice.next(SELECTORS.len())];
                let chosen: Vec<_> = (0..index % 4)
                    .map(|at| Input::Int(((index + at * 3) % 14) as i64))
                    .collect();
                let input = match slot {
                    5 => Input::Text(WORDS[index % 5]),
                    6 if index.is_multiple_of(2) => Input::Int((index % 3) as i64),
                    6 => Input::Double((index % 6) as f64 / 2.0),
                    7 => Input::Bool(index.is_multiple_of(2)),
                    8 => Input::List(&chosen),
                    _ => Input::Int(index as i64),
                };
                live.step(&[Event::Set(SlotId(slot), input)]).unwrap();
            }
            5..=10 if index < count as usize => {
                let mut retained = visible_indices(&live, parent);
                if operation <= 8 {
                    if !retained.contains(&(index as u32)) {
                        retained.push(index as u32);
                        retained.sort_unstable();
                    }
                } else {
                    retained.retain(|&row| row != index as u32);
                }
                let node = live.instances()[parent].node.0;
                let rows = HostRows::sparse(node, retained).unwrap();
                live.project_changes(&[rows]).unwrap();
            }
            11 => {
                live.project_changes(&[]).unwrap();
                nested_cells(&mut live);
            }
            12 => live.project_changes(&[]).unwrap(),
            13 if index < 4 => live.refresh_environment(Default::default()).unwrap(),
            13 => live.project_changes(&[]).unwrap(),
            14 => {
                items = (0..14)
                    .map(|id| {
                        (
                            id,
                            (id + index as i64) % if index.is_multiple_of(2) { 3 } else { 14 },
                        )
                    })
                    .collect();
                item_inputs(&items, |items| {
                    live.step(&[Event::Set(SlotId(0), Input::List(items))])
                })
                .unwrap();
            }
            15 => {
                let at = index.min(items.len());
                item_inputs(&[(next_id, next_id)], |rows| {
                    edit_list(
                        &mut live,
                        ListOp::Insert {
                            at: at as i64,
                            record: rows[0],
                        },
                    )
                });
                items.insert(at, (next_id, next_id));
                next_id += 1;
            }
            16 if items.len() > 6 => {
                let at = index % items.len();
                let (id, _) = items.remove(at);
                edit_list(
                    &mut live,
                    ListOp::Remove {
                        key: Input::Int(id),
                        at: None,
                    },
                );
            }
            17 if !items.is_empty() => {
                let at = index % items.len();
                let to = dice.next(items.len());
                let row = items.remove(at);
                let op = ListOp::Move {
                    key: Input::Int(row.0),
                    to: to as i64,
                    from: None,
                };
                let changed = live.apply_list_ops(SlotId(0), None, &[op]).unwrap();
                assert!(changed || at == to);
                items.insert(to, row);
            }
            _ => {}
        }
        if seed % 3 == 1 {
            live.project_changes(&[]).unwrap();
        }
    }
    live.project_changes(&[]).unwrap();
    nested_cells(&mut live);
    live.finish_project_changes().unwrap();
    let values = live.values();
    let Value::List(records) = live.state()[0] else {
        panic!("expected items")
    };
    let records = values.list(records).unwrap();
    assert_eq!(records.len(), items.len());
    for (&record, &(id, tag)) in records.iter().zip(&items) {
        assert_eq!(values.lookup(record, "id").unwrap(), Value::Int(id));
        assert_eq!(values.lookup(record, "tag").unwrap(), Value::Int(tag));
    }
    let word = values.text(live.state()[5]).unwrap();
    let chosen = match live.state()[8] {
        Value::List(items) => values
            .list(items)
            .unwrap()
            .iter()
            .map(|&v| Input::Int(values.integer(v).unwrap()))
            .collect::<Vec<_>>(),
        value => panic!("expected selection list, got {value:?}"),
    };
    let scalar = |slot: usize| match live.state()[slot] {
        Value::Int(v) => Input::Int(v),
        Value::Double(v) => Input::Double(v),
        Value::Bool(v) => Input::Bool(v),
        value => panic!("expected scalar selector, got {value:?}"),
    };
    let mut fresh = item_inputs(&state_cells, |cells| {
        item_inputs(&items, |items| {
            let state = [
                (SlotId(0), Input::List(items)),
                (SlotId(1), Input::List(cells)),
                (SlotId(2), scalar(2)),
                (SlotId(3), scalar(3)),
                (SlotId(4), scalar(4)),
                (SlotId(5), Input::Text(&word)),
                (SlotId(6), scalar(6)),
                (SlotId(7), scalar(7)),
                (SlotId(8), Input::List(&chosen)),
            ];
            open(code, &state, Trust::App)
        })
    });
    let (parent, _, count) = row_list(&live);
    let (fresh_parent, fresh_id, fresh_count) = row_list(&fresh);
    assert_eq!(count, fresh_count);
    let indices = visible_indices(&live, parent);
    for (at, &index) in indices.iter().enumerate() {
        fresh
            .step(&[Event::RowsWith(fresh_id, 0..0, &indices[..=at])])
            .unwrap();
        nested_cells(&mut fresh);
        assert_eq!(
            row_shape(&live, parent, index),
            row_shape(&fresh, fresh_parent, index),
            "template {number}, seed {seed}, row {index}"
        );
    }
}

#[test]
fn selector_rows_match_fresh_after_many_edits() {
    std::thread::scope(|scope| {
        for start in 0..3 {
            scope.spawn(move || {
                for number in (start..ROWS.len()).step_by(3) {
                    let data = compile_page(&selector_page(ROWS[number]));
                    for seed in 0..60 {
                        selectors_match_fresh(&data, number, seed);
                    }
                }
            });
        }
    });
}

fn selector_page(row: &str) -> String {
    format!(
        r#"component Card(rowId, chosen) {{
    HStack {{ Text(chosen ? "on" : "off")
        Rect().hidden(pick == rowId) }}
}}
state items = []
state cells = []
state pick = 3
state hovered = 1
state playing = 2
state word = "w1"
state ratio = 1.5
state flag = false
state chosen = []
ScrollView {{ List {{ for it, i in items key it.id {{ {row} }} }} }}"#
    )
}

const ROWS: [&str; 21] = [
    r#"Rect().hidden(pick == it.id)"#,
    r#"Rect().hidden(it.id != pick)"#,
    r#"Rect().hidden(pick == i)"#,
    r#"Rect().hidden(pick == it.tag).opacity(pick == i ? 0.5 : 1)"#,
    r#"Text("a").opacity(pick == it.id ? 0.5 : 1).hidden(hovered == it.id).zIndex(playing == it.tag ? 1 : 0)"#,
    r#"Rect().hidden(word == it.word).opacity(ratio == it.ratio ? 0.5 : 1).zIndex(flag == it.flag ? 1 : 0)"#,
    r#"if pick == it.id { Text("on") } else { Text("off") }"#,
    r#"if it.id > 5 { Rect().hidden(pick == it.id) } else { Text("t").hidden(hovered == it.id) }"#,
    r#"let on = pick == it.id
Text(on ? "on" : "off").hidden(hovered == it.id)"#,
    r#"Card(rowId: it.id, chosen: pick == it.id)"#,
    r#"VStack { for c in cells key c.id { Rect().hidden(pick == c.id) } }"#,
    r#"VStack { for c in cells key c.id { Rect().hidden(word == c.word).opacity(ratio == c.ratio ? 0.5 : 1) } }"#,
    r#"VStack { for c in cells key c.id { Rect().hidden(pick == c.id).opacity(pick == it.id ? 0.5 : 1) } }"#,
    r#"VStack { for c in cells key c.id { if hovered == c.id { Text("x") } Rect().hidden(pick == it.id) } }"#,
    r#"VStack { for c in cells key c.id { HStack { for d in cells key d.id { Rect().hidden(pick == d.id).opacity(hovered == c.id ? 0.5 : 1) } } } }"#,
    r#"ScrollView(axis: .horizontal) { HList { for c in cells key c.id { Rect().hidden(pick == c.id) } } }"#,
    r#"ScrollView(axis: .horizontal) { HList { for c in it.cells key c.id { Rect().hidden(pick == c.id).opacity(hovered == it.id ? 0.5 : 1) } } }"#,
    r#"Rect().hidden(chosen.contains(it.id))"#,
    r#"Rect().hidden(chosen.contains(it.tag))"#,
    r#"Rect().hidden(!chosen.contains(it.id)).opacity(pick == it.id ? 0.5 : 1)"#,
    r#"VStack { for c in cells key c.id { Rect().hidden(chosen.contains(c.id)).opacity(chosen.contains(it.id) ? 0.5 : 1) } }"#,
];

const REORDERED_ITEMS: &str = r#"state rows = 100
state selected = -1
ScrollView { List { for i in range(rows) { HStack { Text("Row \(i)"); if selected == i { Text("✓") } }.padding(8) } } }"#;
