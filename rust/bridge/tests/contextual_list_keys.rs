#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust, Value},
    session::{
        Event,
        Input::{self, Bool, Int, List, Record, Text},
        ListOp::{Move, Patch, Remove, Update},
        Session,
    },
};

fn document(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

fn open<'a>(bytes: &'a [u8], initial: &[(SlotId, Input<'_>)]) -> Session<'a> {
    Session::open_with_state(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App, initial).unwrap()
}

type Row<'a> = [(&'a str, Input<'a>); 2];

fn assert_rows(page: &Session<'_>, slot: SlotId, expected: &[Row<'_>]) {
    let values = page.values();
    let Value::List(range) = page.state()[slot.0 as usize] else { panic!("expected a list") };
    let rows = values.list(range).unwrap();
    assert_eq!(rows.len(), expected.len());
    for (index, (&row, fields)) in rows.iter().zip(expected).enumerate() {
        let Value::Record(id) = row else { panic!("row {index} is not a record") };
        assert_eq!(values.record(id).unwrap().0.len(), fields.len(), "row {index}");
        for &(key, want) in fields {
            let got = values.lookup(row, key).unwrap();
            match (got, want) {
                (Value::String(id), Text(text)) => assert_eq!(values.string(id).unwrap(), text, "row {index}.{key}"),
                (Value::Int(a), Int(b)) => assert_eq!(a, b, "row {index}.{key}"),
                (Value::Bool(a), Bool(b)) => assert_eq!(a, b, "row {index}.{key}"),
                _ => panic!("row {index}.{key}: got {got:?}, expected {want:?}"),
            }
        }
    }
}

#[test]
fn patches_follow_the_current_scope() {
    let bytes = document(
        r#"state scope = "draft/"
state rows = [["id": "one", "label": "First"], ["id": "two", "label": "Second"]]
ScrollView {
    List {
        for row in rows key scope + row.id {
            Text(row.label).id(row.id)
        }
    }
}"#,
    );
    let mut page = open(&bytes, &[]);
    let rows = SlotId(1);
    let patch = |key, fields| Patch { key: Text(key), fields, at: None };
    assert!(page.apply_list_ops(rows, None, &[patch("draft/one", &[("label", Text("Reviewed"))])]).unwrap());
    page.step(&[Event::Set(SlotId(0), Text("published/"))]).unwrap();
    assert!(!page.apply_list_ops(rows, None, &[patch("draft/two", &[("label", Text("Wrong"))])]).unwrap());
    assert!(page.apply_list_ops(rows, None, &[patch("published/two", &[("label", Text("Published"))])]).unwrap());
    assert_rows(
        &page,
        rows,
        &[[("id", Text("one")), ("label", Text("Reviewed"))], [("id", Text("two")), ("label", Text("Published"))]],
    );
}

#[test]
fn edits_use_the_first_loops_key() {
    let bytes = document(
        r#"state rows = [["id": 1, "name": "Ada"], ["id": 2, "name": "Bo"]]
VStack {
    VStack { for row in rows key row.id { Text(row.name) } }
    VStack { for row in rows key row.name { Text(row.name) } }
}"#,
    );
    for _ in 0..32 {
        let mut page = open(&bytes, &[]);
        assert!(page.apply_list_ops(SlotId(0), None, &[Remove { key: Int(1), at: None }]).unwrap());
        assert_rows(&page, SlotId(0), &[[("id", Int(2)), ("name", Text("Bo"))]]);
    }
}

#[test]
fn batches_bound_key_lookups_after_scope_changes() {
    let bytes = document(
        r#"state scope = "draft/"
state rows = []
ScrollView {
    List {
        for row in rows key scope + row.id {
            Text(row.label)
        }
    }
}"#,
    );
    let mut page = open(&bytes, &[]);
    let ids: Vec<_> = (0..128).map(|id| id.to_string()).collect();
    let rows: Vec<_> = ids.iter().map(|id| [("id", Text(id)), ("label", Text("Pending"))]).collect();
    let records: Vec<_> = rows.iter().map(|row| Record(row)).collect();
    page.step(&[Event::Set(SlotId(1), List(&records))]).unwrap();
    for scope in ["draft/", "review/"] {
        let start = page.evaluations();
        page.step(&[Event::Set(SlotId(0), Text(scope))]).unwrap();
        let keys: Vec<_> = (96..128).map(|i| format!("{scope}{i}")).collect();
        let fields = [("label", Text(scope))];
        let ops: Vec<_> = keys.iter().map(|key| Patch { key: Text(key), fields: &fields, at: None }).collect();
        assert!(page.apply_list_ops(SlotId(1), None, &ops).unwrap());
        let work = page.evaluations() - start;
        assert!(work < 4 * rows.len() as u64, "{scope} took {work} evaluations");
        let mut expected = rows.clone();
        for row in &mut expected[96..] {
            row[1] = ("label", Text(scope));
        }
        assert_rows(&page, SlotId(1), &expected);
    }
}

#[test]
fn batch_tracks_renames_and_uses_hints_for_duplicate_keys() {
    let bytes = document(
        r#"state scope = "draft/"
state rows = [["id": "a"], ["id": "b"], ["id": "b"]]
ScrollView {
    List {
        for row in rows key scope + row.id {
            Text(row.id)
        }
    }
}"#,
    );
    let mut page = open(&bytes, &[]);
    let patch = |key, fields, at| Patch { key: Text(key), fields, at };
    let ops = [
        patch("draft/missing", &[("bad", Bool(true))], None),
        patch("draft/absent", &[("bad", Bool(true))], None),
        patch("draft/a", &[("id", Text("c"))], None),
        patch("draft/a", &[("bad", Bool(true))], None),
        Update { key: Text("draft/c"), record: Record(&[("id", Text("d"))]), at: None },
        patch("draft/d", &[("found", Bool(true))], None),
        patch("draft/b", &[("hint", Bool(true))], Some(2)),
        patch("draft/b", &[("first", Bool(true))], Some(0)),
    ];
    assert!(page.apply_list_ops(SlotId(1), None, &ops).unwrap());
    assert_rows(
        &page,
        SlotId(1),
        &[
            [("id", Text("d")), ("found", Bool(true))],
            [("id", Text("b")), ("first", Bool(true))],
            [("id", Text("b")), ("hint", Bool(true))],
        ],
    );
}

#[test]
fn patch_by_position_sees_an_earlier_move() {
    let bytes = document(
        r#"state rows = [["id": "one", "label": "First"], ["id": "two", "label": "Second"]]
ScrollView {
    List {
        for row, position in rows key position {
            Text(row.label).id(row.id)
        }
    }
}"#,
    );
    let mut page = open(&bytes, &[]);
    let ops = [
        Move { key: Int(0), to: 1, from: None },
        Patch { key: Int(0), fields: &[("label", Text("Now first"))], at: None },
    ];
    assert!(page.apply_list_ops(SlotId(0), None, &ops).unwrap());
    assert_rows(
        &page,
        SlotId(0),
        &[[("id", Text("two")), ("label", Text("Now first"))], [("id", Text("one")), ("label", Text("First"))]],
    );
}

#[test]
fn snapshots_keep_survivor_order_across_scattered_edits() {
    let bytes = document(
        r#"state rows = []
ScrollView {
    List {
        for row in rows key row.id { Text(row.subject) }
    }
}"#,
    );
    let subjects: Vec<_> = (0..=3001).map(|id| format!("Ticket {id}")).collect();
    let ticket = |id: usize| [("id", Int(id as i64)), ("subject", Text(&subjects[id]))];
    let initial: Vec<_> = (0..2048).map(ticket).collect();
    let mut edited = initial.clone();
    edited.remove(1500);
    edited.remove(27);
    edited.insert(2, ticket(3000));
    edited.insert(edited.len() - 2, ticket(3001));
    let mut moved = edited.clone();
    let item = moved.remove(moved.len() - 5);
    moved.insert(5, item);

    let records: Vec<_> = initial.iter().map(|row| Record(row)).collect();
    let mut page = open(&bytes, &[(SlotId(0), List(&records))]);
    for snapshot in [&edited, &moved, &initial] {
        let records: Vec<_> = snapshot.iter().map(|row| Record(row)).collect();
        page.step(&[Event::Set(SlotId(0), List(&records))]).unwrap();
        assert_rows(&page, SlotId(0), snapshot);
    }
}

#[test]
fn random_edits_keep_every_built_row_whose_key_stays() {
    let bytes = document("state rows = []\nList { for row in rows key row.id { Text(row.label) } }");
    let mut seed = 7_u64;
    let mut next = |limit: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % limit
    };
    let mut followed = 0;
    for round in 0..200 {
        let mut page = if round % 2 == 0 {
            Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap()
        } else {
            open(&bytes, &[])
        };
        let list = page.instances().iter().find(|item| page.lazy_rows(item.identity).is_some()).unwrap().identity;
        let mut ids: Vec<Option<i64>> = vec![];
        for step in 0..40 {
            let built = |page: &Session<'_>, ids: &[Option<i64>]| {
                let mut rows = std::collections::BTreeMap::<Option<i64>, Vec<u64>>::new();
                for item in page.instances().iter().filter(|item| {
                    item.row_index.is_some() && item.parent.is_some_and(|at| page.instances()[at as usize].identity == list)
                }) {
                    let key = match item.row_key {
                        Some(Value::Int(key)) => Some(2 * key),
                        Some(Value::Double(key)) => Some((2. * key) as i64),
                        Some(Value::Null) => None,
                        other => panic!("{other:?}"),
                    };
                    assert_eq!(ids[item.row_index.unwrap() as usize], key, "round {round} step {step}");
                    rows.entry(key).or_default().push(item.identity.0);
                }
                rows
            };
            let before = built(&page, &ids);
            let mut fresh = || (next(4) > 0).then(|| next(12) as i64);
            let (kind, new) = (step % 7, fresh());
            let (from, to) = (next(ids.len().max(1)), next(ids.len() + 1));
            match kind {
                1 if !ids.is_empty() => drop(ids.remove(from)),
                2 if !ids.is_empty() => {
                    let moved = ids.remove(from);
                    ids.insert(to.min(ids.len()), moved);
                }
                3 => ids.reverse(),
                4 if !ids.is_empty() => ids[from] = new,
                5 if ids.len() > 8 => ids.truncate(6),
                _ => ids.insert(to, new),
            }
            let label = step.to_string();
            let records: Vec<[(&str, Input<'_>); 2]> =
                ids
                .iter()
                .map(|id| {
                    let id = match id {
                        None => Input::Null,
                        Some(0) => Input::Double(-0.0),
                        Some(half) if half % 2 == 0 => Int(half / 2),
                        Some(half) => Input::Double(*half as f64 / 2.),
                    };
                    [("id", id), ("label", Text(&label))]
                })
                .collect();
            let rows: Vec<_> = records.iter().map(|row| Record(row)).collect();
            page.step(&[Event::Set(SlotId(0), List(&rows))]).unwrap();
            let after = built(&page, &ids);
            for (key, old) in &before {
                let stays = old.len().min(ids.iter().filter(|id| *id == key).count());
                let kept = after.get(key).map_or(&[][..], Vec::as_slice);
                assert_eq!(kept.len(), stays, "round {round} step {step} key {key:?}: {ids:?}");
                assert!(kept.iter().all(|row| old.contains(row)), "round {round} step {step} key {key:?}");
                followed += stays;
            }
            assert!(after.keys().all(|key| before.contains_key(key)), "round {round} step {step}");
            let end = (next(8) + 1).min(ids.len()) as u32;
            page.step(&[Event::Rows(list, 0..end)]).unwrap();
        }
    }
    assert!(followed > 10_000, "{followed}");
}
