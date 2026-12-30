#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::{Event, Input, Session},
};
use std::collections::BTreeMap;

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

fn read_record(session: &Session<'_>, value: Value) -> Option<Vec<(String, Owned)>> {
    let Value::Record(id) = value else {
        return None;
    };
    let values = session.values();
    let (keys, vals) = values.record(id).unwrap();
    Some(
        keys.iter()
            .zip(vals.iter())
            .map(|(&k, &v)| {
                let key = values.string(k).unwrap().to_owned();
                let owned = match v {
                    Value::Null => Owned::Null,
                    Value::Bool(b) => Owned::Bool(b),
                    Value::Int(i) => Owned::Int(i),
                    Value::String(s) => Owned::String(values.string(s).unwrap().to_owned()),
                    other => panic!("unexpected value: {other:?}"),
                };
                (key, owned)
            })
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq)]
enum Owned {
    Null,
    Bool(bool),
    Int(i64),
    String(String),
}

#[test]
fn overlapping_patches_keep_the_base_shape_and_replace_all_supplied_fields() {
    let bytes = compile_doc(
        r#"
state output = nil
on merge(base, patch) { output = mergeRecord(base, patch) }
Text("")
"#,
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let names: Vec<String> = (0..256).map(|i| format!("field{i}")).collect();
    let base_entries: Vec<(&str, Input<'_>)> = names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), Input::Int(i as i64)))
        .collect();
    let patch = [
        ("field2", Input::Null),
        ("field30", Input::Text("updated")),
        ("field99", Input::Int(-1)),
    ];
    session
        .step(&[Event::Handler(
            "merge",
            &[Input::Record(&base_entries), Input::Record(&patch)],
        )])
        .unwrap();
    let output = read_record(&session, session.state()[0]).expect("expected a record");
    let mut expected: BTreeMap<String, Owned> = (0..256)
        .map(|i| (format!("field{i}"), Owned::Int(i)))
        .collect();
    expected.insert("field2".to_owned(), Owned::Null);
    expected.insert("field30".to_owned(), Owned::String("updated".to_owned()));
    expected.insert("field99".to_owned(), Owned::Int(-1));
    let expected_vec: Vec<(String, Owned)> = expected.into_iter().collect();
    assert_eq!(output, expected_vec);

    let overflow_patch = [("field2", Input::Null), ("new", Input::Int(9))];
    session
        .step(&[Event::Handler(
            "merge",
            &[Input::Record(&base_entries), Input::Record(&overflow_patch)],
        )])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);

    let small = [("name", Input::Text("opened")), ("size", Input::Int(2))];
    let small_patch = [("name", Input::Text("closed")), ("new", Input::Bool(true))];
    session
        .step(&[Event::Handler(
            "merge",
            &[Input::Record(&small), Input::Record(&small_patch)],
        )])
        .unwrap();
    let small_out = read_record(&session, session.state()[0]).expect("expected small record");
    assert_eq!(
        small_out,
        vec![
            ("name".to_owned(), Owned::String("closed".to_owned())),
            ("new".to_owned(), Owned::Bool(true)),
            ("size".to_owned(), Owned::Int(2)),
        ]
    );
}

#[test]
fn merges_that_add_fields_match_a_dictionary_merge() {
    let bytes = compile_doc(
        r#"
state output = nil
on m1(a) { output = mergeRecord(a) }
on m2(a, b) { output = mergeRecord(a, b) }
on m3(a, b, c) { output = mergeRecord(a, b, c) }
on m4(a, b, c, d) { output = mergeRecord(a, b, c, d) }
Text("")
"#,
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut state: u64 = 7;
    let mut random = |limit: usize| -> usize {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as usize) % limit
    };
    let mut names: Vec<String> = [
        "",
        "a",
        "ab",
        "b",
        "id",
        "textColor",
        "textColorSelected",
        "\u{E9}",
        "e\u{301}",
        "z\u{301}",
        "\u{17A}",
        "\u{44F}",
        "\u{1F600}",
        "\u{FB01}",
        "~",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for i in 0..20 {
        names.push(format!("field{i}"));
    }

    for _ in 0..600 {
        let mut expected: Vec<(String, Owned)> = Vec::new();
        let arg_count = 1 + random(4);
        let mut specs: Vec<Option<Vec<(usize, Option<i64>)>>> = Vec::with_capacity(arg_count);
        for _ in 0..arg_count {
            if random(6) == 0 {
                specs.push(None);
            } else {
                let mut fields: BTreeMap<usize, Option<i64>> = BTreeMap::new();
                let field_count = random(24);
                for _ in 0..field_count {
                    let key_idx = random(names.len());
                    let val = if random(8) == 0 {
                        None
                    } else {
                        Some(random(1_000) as i64)
                    };
                    fields.insert(key_idx, val);
                }
                for (&key_idx, &val) in &fields {
                    let name = &names[key_idx];
                    let owned = val.map_or(Owned::Null, Owned::Int);
                    if let Some(existing) = expected
                        .iter_mut()
                        .find(|(k, _)| loom_strings::order(k, name) == std::cmp::Ordering::Equal)
                    {
                        existing.1 = owned;
                    } else {
                        expected.push((name.clone(), owned));
                    }
                }
                specs.push(Some(fields.into_iter().collect()));
            }
        }
        expected.sort_by(|a, b| loom_strings::order(&a.0, &b.0));
        let entries_storage: Vec<Vec<(&str, Input<'_>)>> = specs
            .iter()
            .map(|spec| match spec {
                None => Vec::new(),
                Some(fields) => fields
                    .iter()
                    .map(|&(key_idx, val)| {
                        (
                            names[key_idx].as_str(),
                            val.map_or(Input::Null, Input::Int),
                        )
                    })
                    .collect(),
            })
            .collect();
        let inputs: Vec<Input<'_>> = specs
            .iter()
            .enumerate()
            .map(|(idx, spec)| match spec {
                None => Input::Null,
                Some(_) => Input::Record(&entries_storage[idx]),
            })
            .collect();
        let handler = match arg_count {
            1 => "m1",
            2 => "m2",
            3 => "m3",
            4 => "m4",
            _ => unreachable!(),
        };
        session.step(&[Event::Handler(handler, &inputs)]).unwrap();
        let merged = read_record(&session, session.state()[0]).expect("expected a record");
        assert_eq!(merged.len(), expected.len());
        for ((got_k, got_v), (exp_k, exp_v)) in merged.iter().zip(&expected) {
            assert_eq!(
                loom_strings::order(got_k, exp_k),
                std::cmp::Ordering::Equal,
                "key mismatch: {got_k:?} vs {exp_k:?}"
            );
            assert_eq!(got_v, exp_v);
        }
    }
}

#[test]
fn a_merge_holds_at_most_256_fields() {
    let bytes = compile_doc(
        r#"
state output = nil
on m2(a, b) { output = mergeRecord(a, b) }
on m3(a, b, c) { output = mergeRecord(a, b, c) }
on m4(a, b, c, d) { output = mergeRecord(a, b, c, d) }
Text("")
"#,
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let names: Vec<String> = (0..260).map(|i| format!("field{i}")).collect();
    let make_entries = |range: std::ops::Range<usize>| -> Vec<(&str, Input<'_>)> {
        range
            .map(|i| (names[i].as_str(), Input::Int(i as i64)))
            .collect()
    };
    let expected_256: Vec<(String, Owned)> = {
        let map: BTreeMap<String, Owned> = (0..256)
            .map(|i| (format!("field{i}"), Owned::Int(i)))
            .collect();
        map.into_iter().collect()
    };

    let f_0_200 = make_entries(0..200);
    let f_100_256 = make_entries(100..256);
    let f_0_3 = make_entries(0..3);
    let f_100_257 = make_entries(100..257);
    let f_0_257 = make_entries(0..257);
    let f_0_2 = make_entries(0..2);

    session
        .step(&[Event::Handler(
            "m2",
            &[Input::Record(&f_0_200), Input::Record(&f_100_256)],
        )])
        .unwrap();
    assert_eq!(read_record(&session, session.state()[0]).unwrap(), expected_256);

    session
        .step(&[Event::Handler(
            "m4",
            &[
                Input::Record(&f_0_200),
                Input::Null,
                Input::Record(&f_100_256),
                Input::Record(&f_0_3),
            ],
        )])
        .unwrap();
    assert_eq!(read_record(&session, session.state()[0]).unwrap(), expected_256);

    session
        .step(&[Event::Handler(
            "m2",
            &[Input::Record(&f_0_200), Input::Record(&f_100_257)],
        )])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);

    session
        .step(&[Event::Handler(
            "m2",
            &[Input::Null, Input::Record(&f_0_257)],
        )])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);

    session
        .step(&[Event::Handler(
            "m3",
            &[Input::Record(&f_0_2), Input::Null, Input::Int(1)],
        )])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);

    session
        .step(&[Event::Handler("m2", &[Input::Null, Input::Null])])
        .unwrap();
    assert_eq!(read_record(&session, session.state()[0]).unwrap(), Vec::new());
}
