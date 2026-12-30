#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
    span_storage::{composed, rich_markdown},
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

#[test]
fn rich_markdown_and_spans_fast_paths_preserve_output() {
    let samples = [
        "plain text without markers",
        "hello **bold** and *italic* and ~~strike~~ and ||spoiler||",
        "empty `` ticks then `code [not](link)` and [real](https://example.com)!",
        "unclosed *star and **double and ||pipe and ~~tilde",
        r"escaped \*star and \[bracket] and \\**bold**",
        "mix `a` `b` `` `c` and [label *i*](https://ex.com/(a))",
    ];
    for sample in samples {
        let direct = rich_markdown(sample);
        let prefix = [("text", Input::Text("prefix "))];
        let body = [("text", Input::Text(sample))];
        let suffix = [("text", Input::Text(" suffix"))];
        let spans = [
            Input::Record(&prefix),
            Input::Record(&body),
            Input::Record(&suffix),
        ];
        let (combined_text, _) = composed(
            Input::List(&spans),
            "rich",
            Input::Null,
            "",
            |values, parsed| {
                Some((
                    values.string(parsed.text).ok()?.to_owned(),
                    parsed.runs.len(),
                ))
            },
        )
        .unwrap();
        assert_eq!(
            combined_text,
            format!("prefix {} suffix", direct.unwrap().text),
            "{sample}"
        );
    }
    let one = [("text", Input::Text("one "))];
    let two = [("text", Input::Text("two"))];
    let plain_spans = [Input::Record(&one), Input::Record(&two)];
    let (plain_text, run_count) = composed(
        Input::List(&plain_spans),
        "rich",
        Input::Null,
        "",
        |values, parsed| {
            Some((
                values.string(parsed.text).ok()?.to_owned(),
                parsed.runs.len(),
            ))
        },
    )
    .unwrap();
    assert_eq!(plain_text, "one two");
    assert_eq!(run_count, 2);
}

#[test]
fn detached_lazy_grid_rows_are_rebuilt_with_all_titles_after_filter() {
    let source = r#"
state items = []
state query = ""
VStack {
    let shown = filter(items, it => query == "" || contains(it.tags, query))
    ScrollView {
        LazyGrid(columns: 4, spacing: 4, cellHeight: 40) {
            for it in shown key it.id {
                ZStack { Text(it.title) }.background(it.premium ? "accent@0.1" : "clear").cornerRadius(10)
            }
        }
    }
}
"#;
    let bytes = compile_doc(source);
    let titles: Vec<String> = (0..24).map(|i| format!("E{i}")).collect();
    let records: Vec<[(&str, Input<'_>); 4]> = (0..24)
        .map(|i| {
            [
                ("id", Input::Int(i as i64)),
                ("title", Input::Text(titles[i].as_str())),
                (
                    "tags",
                    Input::Text(if i % 2 == 0 {
                        "heart smile"
                    } else {
                        "rocket star"
                    }),
                ),
                ("premium", Input::Bool(i % 3 == 0)),
            ]
        })
        .collect();
    let item_inputs: Vec<Input<'_>> = records.iter().map(|r| Input::Record(r)).collect();
    let mut session = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::List(&item_inputs))],
    )
    .unwrap();
    let loop_id = session
        .instances()
        .iter()
        .map(|i| i.identity)
        .find(|&id| session.lazy_rows(id).is_some())
        .unwrap();
    session.step(&[Event::Rows(loop_id, 0..24)]).unwrap();
    assert_eq!(session.lazy_rows(loop_id).unwrap().0, 24);

    session
        .step(&[Event::Set(SlotId(1), Input::Text("heart"))])
        .unwrap();
    assert_eq!(session.lazy_rows(loop_id).unwrap().0, 12);

    session
        .step(&[Event::Set(SlotId(1), Input::Text(""))])
        .unwrap();
    assert_eq!(session.lazy_rows(loop_id).unwrap().0, 24);
    session.step(&[Event::Rows(loop_id, 0..24)]).unwrap();

    let texts: Vec<String> = session
        .instances()
        .iter()
        .filter_map(|inst| {
            inst.properties
                .slice(session.properties())
                .unwrap()
                .iter()
                .find(|p| p.key == PropKey::Text as u16)
                .and_then(|p| match p.value {
                    Value::String(id) => Some(session.values().string(id).unwrap().to_owned()),
                    _ => None,
                })
        })
        .collect();
    assert_eq!(texts, titles);
}

#[test]
fn search_ascii_and_miss_bitmask_preserve_unicode_matches() {
    let source = r#"
state items = []
state query = ""
state found = []
on run() {
    found = filter(items, it => query == "" || contains(it.tags, query))
}
VStack {
    let shown = filter(items, it => query == "" || contains(it.tags, query))
    Text("\(join(map(shown, it => "\(it.id)"), ","))").id("out")
}
"#;
    let bytes = compile_doc(source);
    let raw_items: [(i64, &str); 6] = [
        (0, "heart love smile"),
        (1, "rocket star moon"),
        (2, "привет мир ёлка"),
        (3, "café chloé 🎉"),
        (4, "fire flame spark"),
        (5, "hello\r\nworld"),
    ];
    let records: Vec<[(&str, Input<'_>); 2]> = raw_items
        .iter()
        .map(|&(id, tags)| [("id", Input::Int(id)), ("tags", Input::Text(tags))])
        .collect();
    let item_inputs: Vec<Input<'_>> = records.iter().map(|r| Input::Record(r)).collect();
    let mut session = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::List(&item_inputs))],
    )
    .unwrap();

    let out_text = |session: &Session<'_>| -> String {
        session
            .instances()
            .iter()
            .find_map(|inst| {
                let props = inst.properties.slice(session.properties()).unwrap();
                let is_out = props.iter().any(|p| {
                    p.key == PropKey::Id as u16
                        && matches!(p.value, Value::String(id) if session.values().string(id).unwrap() == "out")
                });
                if !is_out {
                    return None;
                }
                props.iter().find_map(|p| {
                    if p.key == PropKey::Text as u16 {
                        if let Value::String(id) = p.value {
                            return Some(session.values().string(id).unwrap().to_owned());
                        }
                    }
                    None
                })
            })
            .unwrap()
    };

    for q in [
        "",
        "h",
        "he",
        "heart",
        "r",
        "rocket",
        "star",
        "xyz",
        "привет",
        "ёлка",
        "café",
        "🎉",
        "spark",
        "z",
        "f",
        "fl",
        "flame",
        "world",
        "\r",
        "\n",
        "",
    ] {
        session
            .step(&[
                Event::Set(SlotId(1), Input::Text(q)),
                Event::Handler("run", &[]),
            ])
            .unwrap();
        let expected_ids: Vec<i64> = raw_items
            .iter()
            .filter_map(|&(id, tags)| {
                fn clusters(s: &str) -> Vec<&str> {
                    let mut out = Vec::new();
                    let mut rest = s;
                    while !rest.is_empty() {
                        let step = loom_strings::character_length(rest);
                        out.push(&rest[..step]);
                        rest = &rest[step..];
                    }
                    out
                }
                let hay = clusters(tags);
                let needle = clusters(q);
                if needle.is_empty()
                    || (0..=hay.len().saturating_sub(needle.len()))
                        .any(|i| hay[i..i + needle.len()] == needle[..])
                {
                    Some(id)
                } else {
                    None
                }
            })
            .collect();
        let Value::List(found_range) = session.state()[2] else {
            panic!("expected list for found");
        };
        let got_ids: Vec<i64> = session
            .values()
            .list(found_range)
            .unwrap()
            .iter()
            .map(|&item| match session.values().lookup(item, "id").unwrap() {
                Value::Int(id) => id,
                other => panic!("expected int id, got {other:?}"),
            })
            .collect();
        assert_eq!(got_ids, expected_ids, "{q:?}");
        let expected_text = expected_ids
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(out_text(&session), expected_text, "{q:?}");
    }
}
