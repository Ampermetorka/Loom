#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::{Event, Input, Session},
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

fn run_call(bytes: &[u8], args: &[Input<'_>]) -> Result<OwnedValue, loom_runtime::values::Error> {
    let mut session = Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let action = session.document().handlers[0].action;
    session.step(&[Event::ActionFor(action, args, "")])?;
    let values = session.values();
    Ok(match session.state()[0] {
        Value::Null => OwnedValue::Null,
        Value::Int(n) => OwnedValue::Int(n),
        Value::Double(d) => OwnedValue::Double(d),
        Value::String(id) => OwnedValue::String(values.string(id).unwrap().to_owned()),
        other => panic!("unexpected value: {other:?}"),
    })
}

#[derive(Debug, PartialEq)]
enum OwnedValue {
    Null,
    Int(i64),
    Double(f64),
    String(String),
}

#[test]
fn text_replacing_and_find_cover_full_corpus_utf8_and_limits() {
    let replacing_doc = compile_doc(
        "import text\nstate out = nil\non run(a, b, c) { out = text.replacing(a, b, c) }\nText(\"\")",
    );
    let find_doc = compile_doc(
        "import text\nstate out = nil\non run(a, b) { out = text.find(a, b) }\nText(\"\")",
    );
    let corpus: &[(&str, &str, &str, &str, Option<i64>)] = &[
        ("a\n\n\n\nb", "\n\n\n", "\n\n", "a\n\n\nb", Some(1)),
        ("\r\n\n\n\n", "\n\n\n", "\n\n", "\r\n\n\n", Some(2)),
        ("\n\r\n\n\n", "\n\n\n", "\n\n", "\n\r\n\n\n", None),
        ("cafe\u{301} café", "é", "e", "cafe cafe", Some(3)),
        ("cafe\u{301}", "e", "E", "cafe\u{301}", None),
        ("e\u{301}\u{302}", "e\u{301}", "x", "e\u{301}\u{302}", None),
        ("👨‍👩‍👧 👨", "👨", "M", "👨‍👩‍👧 M", Some(9)),
        ("🇺🇸🇺🇸", "🇸🇺", "X", "🇺🇸🇺🇸", None),
        ("Ǆ", "D", "d", "Ǆ", None),
        ("ﬁ", "fi", "F", "ﬁ", None),
        ("abc", "", "x", "abc", None),
        ("", "a", "b", "", None),
        ("aaaa", "aa", "a", "aa", Some(0)),
        ("x\u{2028}y", "\u{2028}", "\n", "x\ny", Some(1)),
        ("ÅÅ", "A\u{30A}", "a", "aa", Some(0)),
        ("한글", "ㅎ", "h", "한글", None),
        ("a\r\n\n\n\nb", "\n\n\n", "\n\n", "a\r\n\n\nb", Some(3)),
        ("a\r\n\n\nb", "\n\n\n", "\n\n", "a\r\n\n\nb", None),
    ];
    for &(source, target, replacement, expected_replaced, expected_find) in corpus {
        assert_eq!(
            run_call(
                &replacing_doc,
                &[Input::Text(source), Input::Text(target), Input::Text(replacement)],
            )
            .unwrap(),
            OwnedValue::String(expected_replaced.to_owned()),
            "{source:?} {target:?}"
        );
        assert_eq!(
            run_call(&find_doc, &[Input::Text(source), Input::Text(target)]).unwrap(),
            expected_find.map_or(OwnedValue::Null, OwnedValue::Int),
            "find {source:?} {target:?}"
        );
    }
    for &(source, target, replacement, expected) in &[
        ("🇺🇸🇺🇸", "🇸🇺", "X", "🇺🇸🇺🇸"),
        ("👨‍👩‍👧 👨", "👨", "M", "👨‍👩‍👧 M"),
        ("a\r\nb\nc", "\n", " ", "a\r\nb c"),
        ("a\r\nb", "\r\n", " ", "a b"),
        ("cafe\u{301} e", "e", "E", "cafe\u{301} E"),
        ("cafe\u{301} café", "é", "e", "cafe cafe"),
    ] {
        let OwnedValue::String(actual) = run_call(
            &replacing_doc,
            &[Input::Text(source), Input::Text(target), Input::Text(replacement)],
        )
        .unwrap() else {
            panic!("expected string for {source:?}");
        };
        assert_eq!(actual.as_bytes(), expected.as_bytes(), "{source:?} {target:?} {actual:?}");
    }
    let forty_k = "a".repeat(40_000);
    assert_eq!(
        run_call(&replacing_doc, &[Input::Text(&forty_k), Input::Text("a"), Input::Text("bb")]).unwrap(),
        OwnedValue::Null
    );
    assert_eq!(
        run_call(&replacing_doc, &[Input::Int(1), Input::Text("a"), Input::Text("b")]).unwrap(),
        OwnedValue::Null
    );
}

#[test]
fn text_double_and_format_double_match_swift_double_corpus_and_round_trip() {
    let parse_doc = compile_doc(
        "import text\nstate out = nil\non run(a) { out = text.double(a) }\nText(\"\")",
    );
    let print_doc = compile_doc(
        "import format\nstate out = nil\non run(a) { out = format.double(a) }\nText(\"\")",
    );
    let parse_cases: &[(&str, Option<f64>)] = &[
        ("", None),
        (" ", None),
        ("0", Some(0.0)),
        ("00", Some(0.0)),
        ("1", Some(1.0)),
        ("-1", Some(-1.0)),
        ("+1", Some(1.0)),
        (" 1", None),
        ("1 ", None),
        ("1,5", None),
        (".", None),
        (".5", Some(0.5)),
        ("5.", Some(5.0)),
        ("0.1", Some(0.1)),
        ("1.23", Some(1.23)),
        ("3.333333333", Some(3.333333333)),
        ("1e3", Some(1000.0)),
        ("1E-3", Some(1e-3)),
        ("1e", None),
        ("e3", None),
        ("0x1p3", Some(8.0)),
        ("0x10", Some(16.0)),
        ("inf", None),
        ("-inf", None),
        ("infinity", None),
        ("nan", None),
        ("NaN", None),
        ("1e400", None),
        ("-1e400", None),
        ("4.9e-324", Some(5e-324)),
        ("1e-400", Some(0.0)),
        ("..1", None),
        ("1..", None),
        ("1.2.3", None),
        ("123456789012345678901234567890", Some(1.2345678901234568e29)),
        ("9007199254740993", Some(9007199254740992.0)),
        ("0.30000000000000004", Some(0.30000000000000004)),
        ("١", None),
        ("1_000", None),
        ("abc", None),
        ("1a", None),
    ];
    for &(text, expected) in parse_cases {
        let actual = run_call(&parse_doc, &[Input::Text(text)]).unwrap();
        match (actual, expected) {
            (OwnedValue::Null, None) => {}
            (OwnedValue::Double(a), Some(b)) => assert_eq!(a.to_bits(), b.to_bits(), "{text:?}"),
            (other, expected) => panic!("{text:?}: got {other:?}, expected {expected:?}"),
        }
    }
    assert_eq!(run_call(&parse_doc, &[Input::Int(5)]).unwrap(), OwnedValue::Null);
    let long_ones = "1".repeat(2000);
    assert_eq!(run_call(&parse_doc, &[Input::Text(&long_ones)]).unwrap(), OwnedValue::Null);

    let print_cases: &[(f64, &str)] = &[
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (-1.0, "-1.0"),
        (0.1, "0.1"),
        (0.1 * 3.0, "0.30000000000000004"),
        (0.29 * 100.0, "28.999999999999996"),
        (3.69, "3.69"),
        (3.0 * 1.23, "3.69"),
        (1e15, "1000000000000000.0"),
        (1e16, "1e+16"),
        (1.5e16, "1.5e+16"),
        (123456789012345680.0, "1.2345678901234568e+17"),
        (1e-4, "0.0001"),
        (5e-5, "5e-05"),
        (1e-7, "1e-07"),
        (2.5, "2.5"),
        (1.0 / 3.0, "0.3333333333333333"),
        (9007199254740993.0, "9007199254740992.0"),
        (4.9e-324, "5e-324"),
        (1.7976931348623157e308, "1.7976931348623157e+308"),
        (12.345, "12.345"),
        (100.0, "100.0"),
        (3.0000000000000004, "3.0000000000000004"),
    ];
    for &(value, expected) in print_cases {
        assert_eq!(
            run_call(&print_doc, &[Input::Double(value)]).unwrap(),
            OwnedValue::String(expected.to_owned()),
            "{value}"
        );
    }
    assert_eq!(
        run_call(&print_doc, &[Input::Int(3)]).unwrap(),
        OwnedValue::String("3.0".to_owned())
    );
    assert_eq!(run_call(&print_doc, &[Input::Double(f64::INFINITY)]).unwrap(), OwnedValue::Null);
    assert_eq!(run_call(&print_doc, &[Input::Double(f64::NAN)]).unwrap(), OwnedValue::Null);

    for &(text, expected) in &[
        ("1.23", "1.23"),
        ("0.1", "0.1"),
        ("3.333333333", "3.333333333"),
        ("20", "20.0"),
    ] {
        let OwnedValue::Double(parsed) = run_call(&parse_doc, &[Input::Text(text)]).unwrap() else {
            panic!("expected double for {text}");
        };
        assert_eq!(
            run_call(&print_doc, &[Input::Double(parsed)]).unwrap(),
            OwnedValue::String(expected.to_owned()),
            "{text}"
        );
    }
}
