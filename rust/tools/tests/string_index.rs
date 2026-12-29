#![forbid(unsafe_code)]

use loom_compiler::{Options, Value, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Input, Session},
};
use loom_tools::runner::values::export;

fn bytecode(source: &str, trust: loom_compiler::Trust) -> Result<Vec<u8>, loom_compiler::CompileError> {
    let options = Options {
        trust,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    Ok(compile(source, &options)?.document.encoded().unwrap())
}

fn values(expression: &str, trust: Trust) -> Value {
    let source = format!("state out = []\non go() {{ out = {expression} }}\nText(\"x\")");
    let allowed = match trust {
        Trust::App => loom_compiler::Trust::App,
        Trust::User => loom_compiler::Trust::User,
        Trust::Untrusted => loom_compiler::Trust::Untrusted,
    };
    let bytes = bytecode(&source, allowed).unwrap();
    let mut page = match trust {
        Trust::App => Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), trust).unwrap(),
        _ => Session::open_restricted(&bytes, trust, &[], &[]).unwrap(),
    };
    assert_eq!(page.trust(), trust);
    page.step(&[Event::Handler("go", &[])]).unwrap();
    export(page.values(), page.state()[0]).unwrap()
}

#[test]
fn string_and_list_indices_at_every_trust_level() {
    use Value::{Int, Null};
    let expression = r#"[indexOf("hello world", "o"), indexOf("hello world", "o", 5), indexOf("hello", "z"), indexOf("hello", ""), indexOf("hello", "", 9),
 indexOf("😀abc", "b"), indexOf(["a", "b", "c"], "c"), indexOf(["a"], "z"), indexOf("aaab", "aab"), "Sakura Foxes".indexOf("Fox"),
 indexOf("abcabc", "abc", 1), indexOf(nil, "a"), indexOf([1, 2, 1], 1, 1)]"#;
    for trust in [Trust::App, Trust::User, Trust::Untrusted] {
        assert_eq!(
            values(expression, trust),
            Value::list(vec![
                Int(4),
                Int(7),
                Int(-1),
                Int(0),
                Int(-1),
                Int(2),
                Int(2),
                Int(-1),
                Int(1),
                Int(7),
                Int(3),
                Null,
                Int(2)
            ])
        );
    }
}

#[test]
fn substring_and_index_use_the_same_characters() {
    assert_eq!(
        values(
            r#"[substring("Sakura 😀 Foxes", indexOf("Sakura 😀 Foxes", "Fox"), indexOf("Sakura 😀 Foxes", "Fox") + count("Fox"))]"#,
            Trust::App
        ),
        Value::list(vec![Value::string("Fox")])
    );
    let expression = "[indexOf(\"👩🏽‍💻éé\", \"é\", 1), indexOf(\"👩🏽‍💻éé\", \"é\", 2),\n indexOf(\"👩🏽‍💻\", \"💻\"), indexOf(\"a👩🏽‍💻b\", \"\", 3), indexOf(\"a👩🏽‍💻b\", \"\", 4),\n indexOf(\"a👩🏽‍💻b\", \"b\", 3), indexOf(\"abababa\", \"ababa\", 1),\n indexOf(\"a\r\nb\", \"b\"), indexOf(\"a\r\nb\", \"\n\"), indexOf(\"K\", \"K\")]";
    let expected = [1, 2, -1, 3, -1, -1, 2, 2, -1, 0];
    assert_eq!(
        values(expression, Trust::App),
        Value::list(expected.map(Value::Int).to_vec())
    );
}

#[test]
fn searches_preserve_canonical_matches_and_character_offsets() {
    let bytes = bytecode(
        r#"state out = []
on search(text, part, start) { out = [indexOf(text, part, start), contains(text, part)] }
Text("x")"#,
        loom_compiler::Trust::App,
    )
    .unwrap();
    let mut page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut check = |text: &str, part: &str, start, index, present| {
        let args = [Input::Text(text), Input::Text(part), Input::Int(start)];
        page.step(&[Event::Handler("search", &args)]).unwrap();
        let actual = export(page.values(), page.state()[0]).unwrap();
        assert_eq!(
            actual,
            Value::list(vec![Value::Int(index), Value::Bool(present)]),
            "{text:?} / {part:?}"
        );
    };
    for (text, part, expected) in [
        ("e\u{301}e", "e", 1),
        ("\u{600}a a", "a", 2),
        ("и\u{306}й", "й", 0),
        ("👩🏽‍💻 привет", "при", 2),
        ("👍🏽e\u{301}", "e", -1),
        ("警報\r\nok", "ok", 3),
        ("xKK", "K", 1),
        ("🇯🇵\u{37E};", ";", 1),
        ("東京", "station", -1),
    ] {
        check(text, part, 0, expected, expected >= 0);
    }
    for (prefix, count) in [
        ("", 0),
        ("👩🏽‍💻", 1),
        ("東京\r\n", 3),
        ("a\u{301}🇯🇵", 2),
        (&"я".repeat(256), 256),
    ] {
        let text = format!("{prefix}station привет");
        check(&text, "station", 0, count, true);
        check(&text, "привет", 0, count + 8, true);
        check(&text, "stations", 0, -1, false);
    }
    let text = format!("🎉{}b", "a".repeat(2048));
    let part = format!("{}b", "a".repeat(128));
    check(&text, &part, 0, 1921, true);
    check(&text, &part, 1922, -1, true);
    check(&text, &format!("{part}c"), 0, -1, false);
}

#[test]
fn contains_accepts_empty_strings() {
    let expression =
        r#"[contains("abc", ""), contains("", ""), contains("abc", "bc"), contains("abc", "x"), contains([1], 2)]"#;
    assert_eq!(
        values(expression, Trust::App),
        Value::list([true, true, true, false, false].map(Value::Bool).to_vec())
    );
}
