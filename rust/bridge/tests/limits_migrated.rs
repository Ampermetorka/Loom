#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust, Value},
    session::{Event, Input, ListOp, OpenError, Session},
    values::{Error, STRING_BYTES, VALUE_DEPTH, VALUE_NODES},
};

fn compile_doc(source: &str) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

fn item_nodes(value: &Owned) -> usize {
    fn consumed(value: &Owned, depth: usize) -> usize {
        fn fits(value: &Owned, budget: &mut isize, depth: usize) -> bool {
            *budget -= 1;
            if *budget < 0 {
                return false;
            }
            let items: Vec<&Owned> = match value {
                Owned::List(list) => list.iter().collect(),
                Owned::Record(fields) => fields.iter().map(|(_, v)| v).collect(),
                _ => return true,
            };
            if items.is_empty() {
                return true;
            }
            if depth == 0 {
                return false;
            }
            *budget -= items.len() as isize;
            if *budget < 0 {
                return false;
            }
            for item in items {
                if matches!(item, Owned::List(_) | Owned::Record(_)) {
                    *budget += 1;
                    if !fits(item, budget, depth - 1) {
                        return false;
                    }
                }
            }
            true
        }
        let mut budget = VALUE_NODES as isize;
        if fits(value, &mut budget, depth) {
            (VALUE_NODES as isize - budget) as usize
        } else {
            VALUE_NODES + 1
        }
    }
    consumed(value, VALUE_DEPTH - 1)
}

#[derive(Clone, Debug, PartialEq)]
enum Owned {
    Null,
    Int(i64),
    String(String),
    List(Vec<Owned>),
    Record(Vec<(String, Owned)>),
}

impl Owned {
    fn read(session: &Session<'_>, value: Value) -> Self {
        let values = session.values();
        match value {
            Value::Null => Owned::Null,
            Value::Int(n) => Owned::Int(n),
            Value::String(id) => Owned::String(values.string(id).unwrap().to_owned()),
            Value::List(range) => Owned::List(
                values
                    .list(range)
                    .unwrap()
                    .iter()
                    .map(|&v| Self::read(session, v))
                    .collect(),
            ),
            Value::Record(id) => {
                let (keys, vals) = values.record(id).unwrap();
                Owned::Record(
                    keys.iter()
                        .zip(vals.iter())
                        .map(|(&k, &v)| {
                            (values.string(k).unwrap().to_owned(), Self::read(session, v))
                        })
                        .collect(),
                )
            }
            other => panic!("unexpected value: {other:?}"),
        }
    }
}

fn with_input<R>(value: &Owned, f: impl FnOnce(Input<'_>) -> R) -> R {
    enum ListLink<'a> {
        Nil,
        Cons(Input<'a>, &'a ListLink<'a>),
    }
    enum RecLink<'a> {
        Nil,
        Cons((&'a str, Input<'a>), &'a RecLink<'a>),
    }
    fn walk(value: &Owned, f: &mut dyn FnMut(Input<'_>)) {
        match value {
            Owned::Null => f(Input::Null),
            Owned::Int(n) => f(Input::Int(*n)),
            Owned::String(s) => f(Input::Text(s)),
            Owned::List(items) => {
                if items
                    .iter()
                    .all(|v| matches!(v, Owned::Null | Owned::Int(_) | Owned::String(_)))
                {
                    let flat: Vec<Input<'_>> = items
                        .iter()
                        .map(|v| match v {
                            Owned::Null => Input::Null,
                            Owned::Int(n) => Input::Int(*n),
                            Owned::String(s) => Input::Text(s),
                            _ => unreachable!(),
                        })
                        .collect();
                    f(Input::List(&flat));
                } else {
                    build_list(items, &ListLink::Nil, f);
                }
            }
            Owned::Record(fields) => build_rec(fields, &RecLink::Nil, f),
        }
    }
    fn build_list(items: &[Owned], tail: &ListLink<'_>, f: &mut dyn FnMut(Input<'_>)) {
        if let Some((first, rest)) = items.split_first() {
            walk(first, &mut |input| {
                let link = ListLink::Cons(input, tail);
                build_list(rest, &link, f);
            });
        } else {
            let mut vec = Vec::new();
            let mut cur = tail;
            while let ListLink::Cons(v, next) = cur {
                vec.push(*v);
                cur = next;
            }
            vec.reverse();
            f(Input::List(&vec));
        }
    }
    fn build_rec(fields: &[(String, Owned)], tail: &RecLink<'_>, f: &mut dyn FnMut(Input<'_>)) {
        if let Some(((k, v), rest)) = fields.split_first() {
            walk(v, &mut |input| {
                let link = RecLink::Cons((k.as_str(), input), tail);
                build_rec(rest, &link, f);
            });
        } else {
            let mut vec = Vec::new();
            let mut cur = tail;
            while let RecLink::Cons(pair, next) = cur {
                vec.push(*pair);
                cur = next;
            }
            vec.reverse();
            f(Input::Record(&vec));
        }
    }
    let mut f = Some(f);
    let mut result = None;
    walk(value, &mut |input| {
        result = Some(f.take().unwrap()(input));
    });
    result.unwrap()
}

#[test]
fn join_l10n_and_plural_stay_bounded_at_string_limit() {
    let bytes = compile_doc(
        r#"
state out = nil
on doJoin(items, sep) { out = join(items, sep) }
on doL10n(fmt, a, b, c) { out = l10n(fmt, a, b, c) }
on doPlural(n, form) { out = plural(n, form) }
Text("")
"#,
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let half_mb_x = "x".repeat(1 << 19);
    let four = [
        Input::Text(&half_mb_x),
        Input::Text(&half_mb_x),
        Input::Text(&half_mb_x),
        Input::Text(&half_mb_x),
    ];
    session
        .step(&[Event::Handler("doJoin", &[Input::List(&four), Input::Text(",")])])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);

    let half_mb_y = "y".repeat(1 << 19);
    session
        .step(&[Event::Handler(
            "doL10n",
            &[
                Input::Text("%@%@%@"),
                Input::Text(&half_mb_y),
                Input::Text(&half_mb_y),
                Input::Text("z"),
            ],
        )])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);

    let hashes = "#".repeat(1 << 18);
    session
        .step(&[Event::Handler(
            "doPlural",
            &[Input::Int(123_456_789), Input::Text(&hashes)],
        )])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);
}

#[test]
fn scalar_edits_skip_the_size_walk_only_in_app_documents() {
    let source = r#"
state l = []
on scalar() { l[1] = 5 }
on nest() { l[2] = l }
on add() { l.append(7) }
Text("\(count(l))")
"#;
    let bytes = compile_doc(source);
    let inner = vec![Input::Int(0); 1000];
    let outer = vec![Input::List(&inner); 1100];

    let untrusted = Session::open_restricted(
        &bytes,
        Trust::Untrusted,
        &[(SlotId(0), Input::List(&outer))],
        &[],
    );
    assert!(matches!(
        untrusted,
        Err(OpenError::Runtime(Error::Limit("value arena")))
    ));

    let mut app = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::List(&outer))],
    )
    .unwrap();
    app.step(&[Event::Handler("scalar", &[])]).unwrap();
    app.step(&[Event::Handler("add", &[])]).unwrap();
    let Value::List(range) = app.state()[0] else {
        panic!("expected list");
    };
    let items = app.values().list(range).unwrap();
    assert_eq!(items[1], Value::Int(5));
    assert_eq!(items.last().copied(), Some(Value::Int(7)));

    let before_two = items[2];
    let _ = app.step(&[Event::Handler("nest", &[])]);
    let Value::List(after_range) = app.state()[0] else {
        panic!("expected list");
    };
    let after_items = app.values().list(after_range).unwrap();
    assert_eq!(after_items[2], before_two);
}

#[test]
fn deep_values_are_rejected_and_nested_text_is_bounded() {
    let bytes = compile_doc("state v = nil\nText(\"\")");
    let mut deep = Owned::Int(1);
    for _ in 0..(VALUE_DEPTH + 2) {
        deep = Owned::List(vec![deep]);
    }
    let result = with_input(&deep, |input| {
        Session::open_restricted(&bytes, Trust::Untrusted, &[(SlotId(0), input)], &[])
    });
    assert!(matches!(result, Err(OpenError::Runtime(Error::Limit(_)))));

    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let d0: [Input<'_>; 0] = [];
    let d1 = [Input::List(&d0), Input::List(&d0)];
    let d2 = [Input::List(&d1), Input::List(&d1)];
    let d3 = [Input::List(&d2), Input::List(&d2)];
    let d4 = [Input::List(&d3), Input::List(&d3)];
    let d5 = [Input::List(&d4), Input::List(&d4)];
    let d6 = [Input::List(&d5), Input::List(&d5)];
    let d7 = [Input::List(&d6), Input::List(&d6)];
    let d8 = [Input::List(&d7), Input::List(&d7)];
    let d9 = [Input::List(&d8), Input::List(&d8)];
    let d10 = [Input::List(&d9), Input::List(&d9)];
    let d11 = [Input::List(&d10), Input::List(&d10)];
    let d12 = [Input::List(&d11), Input::List(&d11)];
    let d13 = [Input::List(&d12), Input::List(&d12)];
    let d14 = [Input::List(&d13), Input::List(&d13)];
    let d15 = [Input::List(&d14), Input::List(&d14)];
    let d16 = [Input::List(&d15), Input::List(&d15)];
    let d17 = [Input::List(&d16), Input::List(&d16)];
    let d18 = [Input::List(&d17), Input::List(&d17)];
    let d19 = [Input::List(&d18), Input::List(&d18)];
    let d20 = [Input::List(&d19), Input::List(&d19)];
    let _ = session.step(&[Event::Set(SlotId(0), Input::List(&d20))]);
    let text = session.values().text(session.state()[0]).unwrap();
    assert!(text.len() <= STRING_BYTES);
}

#[test]
fn collection_builtins_charge_their_size_in_untrusted_expression() {
    let bytes = compile_doc(
        r#"
state big = []
state out = 0
on run() { out = count(sort(sort(sort(big)))) }
Text("")
"#,
    );
    let big: Vec<Input<'_>> = (0..100_000).map(Input::Int).collect();
    let mut session = Session::open_restricted(
        &bytes,
        Trust::Untrusted,
        &[(SlotId(0), Input::List(&big))],
        &[],
    )
    .unwrap();
    let result = session.step(&[Event::Handler("run", &[])]);
    assert!(matches!(result, Err(Error::Limit(_))));
    assert_eq!(session.state()[1], Value::Int(0));
}

#[test]
fn appending_a_collection_charges_the_existing_list_and_the_new_item() {
    let bytes = compile_doc(
        r#"
state rows = []
on add(item) { rows.append(item) }
Text(str(count(rows)))
"#,
    );
    let group = vec![Input::Int(0); 1023];
    let row_count = VALUE_NODES / 1024 - 1;
    let rows = vec![Input::List(&group); row_count];
    let consumed = 1 + row_count * 1024;
    let remaining = VALUE_NODES - consumed;
    let fits_items = vec![Input::Int(1); remaining - 1];
    let over_items = vec![Input::Int(1); remaining];

    let mut session = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::List(&rows))],
    )
    .unwrap();
    let _ = session.step(&[Event::Handler("add", &[Input::List(&over_items)])]);
    let list_len = |session: &Session<'_>| match session.state()[0] {
        Value::List(range) => range.count as usize,
        other => panic!("expected list, got {other:?}"),
    };
    assert_eq!(list_len(&session), row_count);

    session
        .step(&[Event::Handler("add", &[Input::List(&fits_items)])])
        .unwrap();
    assert_eq!(list_len(&session), row_count + 1);
    let Value::List(outer) = session.state()[0] else {
        panic!("expected list");
    };
    let last_item = *session.values().list(outer).unwrap().last().unwrap();
    let Value::List(last_range) = last_item else {
        panic!("expected list as last item");
    };
    assert_eq!(last_range.count as usize, remaining - 1);

    let _ = session.step(&[Event::Handler("add", &[Input::List(&[])])]);
    assert_eq!(list_len(&session), row_count + 1);

    session
        .step(&[Event::Handler("add", &[Input::Int(5)])])
        .unwrap();
    let Value::List(outer_after) = session.state()[0] else {
        panic!("expected list");
    };
    assert_eq!(
        session.values().list(outer_after).unwrap().last().copied(),
        Some(Value::Int(5))
    );
}

#[test]
fn append_checks_depth_inside_the_list() {
    let bytes = compile_doc(
        r#"
state rows = []
on add(item) { rows.append(item) }
Text(str(count(rows)))
"#,
    );
    let mut item = Owned::Int(1);
    for _ in 1..VALUE_DEPTH {
        item = Owned::List(vec![item]);
    }
    let deeper = Owned::List(vec![item.clone()]);
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let _ = with_input(&deeper, |input| {
        session.step(&[Event::Handler("add", &[input])])
    });
    assert_eq!(
        Owned::read(&session, session.state()[0]),
        Owned::List(Vec::new())
    );

    with_input(&item, |input| {
        session.step(&[Event::Handler("add", &[input])]).unwrap();
    });
    assert_eq!(
        Owned::read(&session, session.state()[0]),
        Owned::List(vec![item])
    );
}

#[test]
fn list_edits_keep_the_value_budget_in_any_order() {
    let bytes = compile_doc(
        r#"
state rows = []
on add(row) { rows.append(row) }
on put(i, row) { rows[i] = row }
on tag(i, tag) { rows[i].tags.append(tag) }
on rename(i) { rows[i].name = "new" }
on cut(i) { rows.remove(at: i) }
on keep(n) { rows = slice(rows, 0, n) }
List { for r in rows key r.id { Text(r.name ?? "") } }
"#,
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let group = Owned::List(vec![Owned::Int(0); 999]);
    let tags: Vec<Owned> = [0usize, 1, 60, 200, 500]
        .into_iter()
        .map(|n| Owned::List(vec![group.clone(); n]))
        .collect();
    let make_row = |id: i64, tag_list: Owned| -> Owned {
        Owned::Record(vec![
            ("id".to_owned(), Owned::Int(id)),
            ("tags".to_owned(), tag_list),
        ])
    };
    let tagged = |row: &Owned, tag: Owned| -> Owned {
        let Owned::Record(fields) = row else {
            return row.clone();
        };
        let mut out = fields.clone();
        for (k, v) in &mut out {
            if k == "tags" {
                if let Owned::List(items) = v {
                    items.push(tag.clone());
                }
            }
        }
        Owned::Record(out)
    };

    let mut rows: Vec<Owned> = Vec::new();
    let mut nodes: Vec<usize> = Vec::new();
    let mut refused = 0usize;
    let mut bits: u64 = 11;
    let mut random = |count: usize| -> usize {
        bits = bits
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (((bits ^ (bits >> 29)) >> 33) as usize) % count
    };
    let write = |rows: &mut Vec<Owned>,
                 nodes: &mut Vec<usize>,
                 refused: &mut usize,
                 value: Owned,
                 at: usize| {
        let size = item_nodes(&value);
        let old = if at < rows.len() { nodes[at] } else { 0 };
        let total: usize = nodes.iter().sum();
        if !(size <= old || 1 + total - old + size <= VALUE_NODES) {
            *refused += 1;
            return;
        }
        if at < rows.len() {
            rows[at] = value;
            nodes[at] = size;
        } else {
            rows.push(value);
            nodes.push(size);
        }
    };

    for step in 0..160usize {
        let i = random(rows.len().max(1));
        let op = random(if rows.is_empty() { 1 } else { 10 });
        match op {
            0..=3 => {
                let made = make_row(step as i64, tags[random(tags.len())].clone());
                let _ = with_input(&made, |input| {
                    session.step(&[Event::Handler("add", &[input])])
                });
                let at = rows.len();
                write(&mut rows, &mut nodes, &mut refused, made, at);
            }
            4 => {
                let made = make_row(step as i64, tags[random(tags.len())].clone());
                let _ = with_input(&made, |input| {
                    session.step(&[Event::Handler("put", &[Input::Int(i as i64), input])])
                });
                write(&mut rows, &mut nodes, &mut refused, made, i);
            }
            5 => {
                let tag = tags[random(3)].clone();
                let _ = with_input(&tag, |input| {
                    session.step(&[Event::Handler("tag", &[Input::Int(i as i64), input])])
                });
                let next = tagged(&rows[i], tag);
                write(&mut rows, &mut nodes, &mut refused, next, i);
            }
            6 => {
                let _ = session.step(&[Event::Handler("rename", &[Input::Int(i as i64)])]);
                if let Owned::Record(fields) = &mut rows[i] {
                    if let Some(entry) = fields.iter_mut().find(|(k, _)| k == "name") {
                        entry.1 = Owned::String("new".to_owned());
                    } else {
                        fields.push(("name".to_owned(), Owned::String("new".to_owned())));
                        fields.sort_by(|a, b| a.0.cmp(&b.0));
                    }
                    nodes[i] = item_nodes(&rows[i]);
                }
            }
            7 => {
                let _ = session.step(&[Event::Handler("cut", &[Input::Int(i as i64)])]);
                rows.remove(i);
                nodes.remove(i);
            }
            8 => {
                let _ = session.step(&[Event::Handler("keep", &[Input::Int(i as i64)])]);
                rows.truncate(i);
                nodes.truncate(i);
            }
            _ => {
                if let Owned::Record(fields) = &rows[i] {
                    if let Some((_, Owned::Int(id))) = fields.iter().find(|(k, _)| k == "id") {
                        let op = [ListOp::Remove {
                            key: Input::Int(*id),
                            at: None,
                        }];
                        session
                            .step(&[Event::ListOps {
                                slot: SlotId(0),
                                field: None,
                                generation: None,
                                ops: &op,
                            }])
                            .unwrap();
                        rows.remove(i);
                        nodes.remove(i);
                    }
                }
            }
        }
        if random(3) == 0 {
            session.step(&[Event::Refresh]).unwrap();
        }
        assert_eq!(
            Owned::read(&session, session.state()[0]),
            Owned::List(rows.clone()),
            "step {step}"
        );
    }
    assert!(refused > 5);
}
