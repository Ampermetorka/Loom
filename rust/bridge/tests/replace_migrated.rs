#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::{Event, Input, Session},
    values::STRING_BYTES,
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

fn replace_value(
    bytes: &[u8],
    input: Input<'_>,
    delimiter: Input<'_>,
    replacement: Input<'_>,
) -> Result<Option<String>, loom_runtime::values::Error> {
    let mut session = Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let doc = session.document();
    let handler = doc
        .handlers
        .iter()
        .find(|h| doc.constants.string(h.name) == Some("run"))
        .unwrap();
    session.step(&[Event::ActionFor(handler.action, &[input, delimiter, replacement], "")])?;
    Ok(match session.state()[0] {
        Value::Null => None,
        Value::String(id) => Some(session.values().string(id).unwrap().to_owned()),
        other => panic!("unexpected replace output: {other:?}"),
    })
}

fn call_strings(name: &str, arguments: &[Input<'_>]) -> Option<Vec<String>> {
    let names = ["a", "b", "c"][..arguments.len()].join(", ");
    let bytes = compile_doc(&format!(
        "state output = nil\non run({names}) {{ output = {name}({names}) }}\nText(\"x\")"
    ));
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let doc = session.document();
    let handler = doc
        .handlers
        .iter()
        .find(|h| doc.constants.string(h.name) == Some("run"))
        .unwrap();
    session
        .step(&[Event::ActionFor(handler.action, arguments, "")])
        .unwrap();
    let values = session.values();
    match session.state()[0] {
        Value::Null => None,
        Value::String(id) => Some(vec![values.string(id).unwrap().to_owned()]),
        Value::List(range) => Some(
            values
                .list(range)
                .unwrap()
                .iter()
                .filter_map(|&v| match v {
                    Value::String(id) => Some(values.string(id).unwrap().to_owned()),
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    }
}

#[test]
fn ascii_replacement_preserves_case_and_line_endings() {
    let bytes = compile_doc(
        "state output = \"\"\non run(body, delimiter, replacement) { output = replace(body, delimiter, replacement) }\nText(\"x\")",
    );
    let text = format!("{}rain,Rain\n", "rain,Rain,RAIN\r\n".repeat(16));
    let expected = format!("{}xain,Rain\n", "xain,Rain,RAIN\r\n".repeat(16));
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Text("r"), Input::Text("x")).unwrap(),
        Some(expected)
    );
    let removed = format!("{}rainRain\n", "rainRainRAIN\r\n".repeat(16));
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Text(","), Input::Text("")).unwrap(),
        Some(removed)
    );
    let expanded = format!("{}rain🌧️Rain\n", "rain🌧️Rain🌧️RAIN\r\n".repeat(16));
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Text(","), Input::Text("🌧️")).unwrap(),
        Some(expanded)
    );
}

#[test]
fn unicode_input_and_multiple_byte_needles_stay_literal() {
    let bytes = compile_doc(
        "state output = \"\"\non run(body, delimiter, replacement) { output = replace(body, delimiter, replacement) }\nText(\"x\")",
    );
    let prefix = "data,".repeat(33);
    let text = format!("{prefix}cafe\u{301},Café,é\r\n");
    let expected = format!("{prefix}cafe\u{301},CafX,X\r\n");
    let unicode_result = replace_value(&bytes, Input::Text(&text), Input::Text("é"), Input::Text("X")).unwrap();
    assert_eq!(unicode_result.as_deref().map(str::as_bytes), Some(expected.as_bytes()));
    let base = format!("{}cafe\u{301}\tCafé\té\r\n", "data\t".repeat(33));
    let comma_result = replace_value(&bytes, Input::Text(&text), Input::Text(","), Input::Text("\t")).unwrap();
    assert_eq!(comma_result.as_deref().map(str::as_bytes), Some(base.as_bytes()));
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Text(""), Input::Text("ignored")).unwrap(),
        Some(text.clone())
    );
    assert_eq!(
        replace_value(
            &bytes,
            Input::Text(&text),
            Input::Text("does not occur"),
            Input::Text("ignored")
        )
        .unwrap(),
        Some(text.clone())
    );
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Int(1), Input::Text("ignored")).unwrap(),
        None
    );
}

#[test]
fn russian_text_is_replaced_split_and_raised() {
    let text = "Привет, мир! Мир и чат, привет.\nЁлка\r\nещё";
    assert_eq!(
        call_strings("replace", &[Input::Text(text), Input::Text("мир"), Input::Text("дом")]),
        Some(vec!["Привет, дом! Мир и чат, привет.\nЁлка\r\nещё".into()])
    );
    assert_eq!(
        call_strings("replace", &[Input::Text(text), Input::Text(" "), Input::Text("_")]),
        Some(vec!["Привет,_мир!_Мир_и_чат,_привет.\nЁлка\r\nещё".into()])
    );
    assert_eq!(
        call_strings("split", &[Input::Text(text), Input::Text(", ")]),
        Some(vec![
            "Привет".into(),
            "мир! Мир и чат".into(),
            "привет.\nЁлка\r\nещё".into(),
        ])
    );
    assert_eq!(
        call_strings("splitWhitespace", &[Input::Text(text)]),
        Some(vec![
            "Привет,".into(),
            "мир!".into(),
            "Мир".into(),
            "и".into(),
            "чат,".into(),
            "привет.".into(),
            "Ёлка".into(),
            "ещё".into(),
        ])
    );
    assert_eq!(
        call_strings("upper", &[Input::Text(text)]),
        Some(vec!["ПРИВЕТ, МИР! МИР И ЧАТ, ПРИВЕТ.\nЁЛКА\r\nЕЩЁ".into()])
    );
    assert_eq!(
        call_strings("upper", &[Input::Text("straße µ ÿ é÷ ђџ ѡ")]),
        Some(vec!["STRASSE \u{39c} Ÿ É÷ ЂЏ Ѡ".into()])
    );
}

#[test]
fn dashes_bullets_emoji_and_empty_lines_are_found_literally() {
    let cases = [
        ("да — нет — да", "—"),
        ("да нет", "—"),
        ("• a • b", "•"),
        ("а\n\nб\n\n\nв", "\n\n"),
        ("苹果、香蕉", "、"),
        ("😀😀 ok 😀", "😀"),
        ("a\r\nb", "\n"),
        ("a\r\n\nb", "\n\n"),
        ("👍 👍🏽", "👍"),
        ("👩\u{200d}👧", "👧"),
        ("a—\u{301}b—c", "—"),
        ("a•\u{200d}b•c", "•"),
    ];
    for (text, needle) in cases {
        let parts: Vec<String> = text.split(needle).map(str::to_owned).collect();
        let joined = parts.join("#");
        assert_eq!(
            call_strings("split", &[Input::Text(text), Input::Text(needle)]),
            Some(parts),
            "{text:?} {needle:?}"
        );
        assert_eq!(
            call_strings("replace", &[Input::Text(text), Input::Text(needle), Input::Text("#")]),
            Some(vec![joined]),
            "{text:?} {needle:?}"
        );
    }
}

#[test]
fn random_text_gives_the_answers_of_the_standard_library() {
    let pieces = [
        "a", "B", " ", ",", "\n", "\r\n", "\r", "\t", "\u{85}", "\u{a0}", "\u{2003}", "\u{3000}",
        "—", "•", "、", "😀", "\n\n", "п", "р", "Я", "и\u{306}", "й", "ё", "џ", "ѡ", "\u{483}",
        "é", "e\u{301}", "\u{301}", "ß", "µ", "ÿ", "\u{600}", "ش", "\u{70f}", "각", "\u{1100}",
        "\u{1161}", "日", "か\u{3099}", "👍", "\u{1f3fd}", "👨\u{200d}👩\u{200d}👧", "❤\u{fe0f}",
        "\u{200d}", "🇺🇿", "🇺", "ⓐ", "1\u{fe0f}\u{20e3}", "ა", "𐐨",
    ];
    let replace_bytes = compile_doc(
        "state output = nil\non run(a, b, c) { output = replace(a, b, c) }\nText(\"x\")",
    );
    let split_bytes = compile_doc(
        "state output = nil\non run(a, b) { output = split(a, b) }\nText(\"x\")",
    );
    let upper_bytes = compile_doc(
        "state output = nil\non run(a) { output = upper(a) }\nText(\"x\")",
    );
    let ws_bytes = compile_doc(
        "state output = nil\non run(a) { output = splitWhitespace(a) }\nText(\"x\")",
    );
    let run_list = |bytes: &[u8], args: &[Input<'_>]| -> Vec<String> {
        let mut session = Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let doc = session.document();
        let handler = doc.handlers[0].action;
        session.step(&[Event::ActionFor(handler, args, "")]).unwrap();
        let values = session.values();
        match session.state()[0] {
            Value::String(id) => vec![values.string(id).unwrap().to_owned()],
            Value::List(range) => values
                .list(range)
                .unwrap()
                .iter()
                .map(|&v| match v {
                    Value::String(id) => values.string(id).unwrap().to_owned(),
                    _ => panic!("expected string"),
                })
                .collect(),
            other => panic!("unexpected value: {other:?}"),
        }
    };

    let mut state: u64 = 7;
    let next = |state: &mut u64, bound: usize| -> usize {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((*state >> 33) % bound as u64) as usize
    };
    let make_text = |state: &mut u64, count: usize| -> String {
        let mut out = String::new();
        for _ in 0..count {
            out.push_str(pieces[next(state, pieces.len())]);
        }
        out
    };

    for _ in 0..400 {
        let body_len = next(&mut state, 30);
        let body = make_text(&mut state, body_len);
        let rep_len = next(&mut state, 3);
        let replacement = make_text(&mut state, rep_len);
        let scalars: Vec<char> = body.chars().collect();
        let from = next(&mut state, scalars.len() + 1);
        let span = 1 + next(&mut state, 3);
        let end = scalars.len().min(from + span);
        let taken: String = scalars[from..end].iter().collect();
        let needle = if taken.is_empty() { "п".to_owned() } else { taken };
        let parts: Vec<String> = body.split(&needle).map(str::to_owned).collect();
        let replaced = parts.join(&replacement);
        assert_eq!(
            run_list(
                &replace_bytes,
                &[Input::Text(&body), Input::Text(&needle), Input::Text(&replacement)]
            ),
            vec![replaced]
        );
        if needle.len() > 1 && needle != "\r\n" {
            assert_eq!(
                run_list(&split_bytes, &[Input::Text(&body), Input::Text(&needle)]),
                parts
            );
        }
        assert_eq!(
            run_list(&upper_bytes, &[Input::Text(&body)]),
            vec![body.to_uppercase()]
        );
        let mut ws_parts = Vec::new();
        let mut current = String::new();
        for cluster in loom_strings::characters(&body) {
            if cluster.chars().next().is_some_and(char::is_whitespace) {
                if !current.is_empty() {
                    ws_parts.push(std::mem::take(&mut current));
                }
            } else {
                current.push_str(cluster);
            }
        }
        if !current.is_empty() {
            ws_parts.push(current);
        }
        assert_eq!(
            run_list(&ws_bytes, &[Input::Text(&body)]),
            ws_parts
        );
    }
}

#[test]
fn output_byte_limit_is_exact_for_expansion_and_deletion() {
    let bytes = compile_doc(
        "state output = \"\"\non run(body, delimiter, replacement) { output = replace(body, delimiter, replacement) }\nText(\"x\")",
    );
    let prefix = "a".repeat(128);
    let text = format!("{prefix},");
    let replacement = "b".repeat(STRING_BYTES - prefix.len());
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Text(","), Input::Text(&replacement)),
        Ok(Some(format!("{prefix}{replacement}")))
    );
    let too_big = format!("{replacement}b");
    assert_eq!(
        replace_value(&bytes, Input::Text(&text), Input::Text(","), Input::Text(&too_big)),
        Ok(None)
    );
    let near_limit = format!("{},", "a".repeat(STRING_BYTES - 1));
    assert_eq!(
        replace_value(&bytes, Input::Text(&near_limit), Input::Text(","), Input::Text("")),
        Ok(Some("a".repeat(STRING_BYTES - 1)))
    );
    let over_limit = format!("{near_limit},");
    assert_eq!(
        replace_value(&bytes, Input::Text(&over_limit), Input::Text(","), Input::Text("")),
        Err(loom_runtime::values::Error::Limit("input string"))
    );
}
