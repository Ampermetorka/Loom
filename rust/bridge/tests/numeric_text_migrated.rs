#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_motion::text_stream::is_numeric_update;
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

fn parse_pairs(values: &[Input<'_>]) -> Vec<(Value, Value)> {
    let bytes = compile_doc(
        r#"
state output = []
on run(values) { output = map(values, value => [parseInt(value), parseDouble(value)]) }
Text("x")
"#,
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session
        .step(&[Event::Handler("run", &[Input::List(values)])])
        .unwrap();
    let Value::List(outer) = session.state()[0] else {
        panic!("expected list");
    };
    session
        .values()
        .list(outer)
        .unwrap()
        .iter()
        .map(|&item| {
            let Value::List(pair) = item else {
                panic!("expected pair");
            };
            let elems = session.values().list(pair).unwrap();
            assert_eq!(elems.len(), 2);
            (elems[0], elems[1])
        })
        .collect()
}

#[test]
fn arabic_number_separators_are_part_of_a_numeric_update() {
    assert!(is_numeric_update("الرصيد ٩٩٩", "الرصيد ١٬٠٠٠"));
    assert!(is_numeric_update("۹", "۱۰٫۵"));
}

#[test]
fn numeric_text_keeps_decimal_exponents_and_whitespace() {
    let output = parse_pairs(&[
        Input::Text("12"),
        Input::Text(" 12\t\n"),
        Input::Text("\u{a0}12\u{2003}"),
        Input::Text(" +12 "),
        Input::Text("12.5"),
        Input::Text("1.25e2"),
        Input::Text("1\u{2003}2"),
        Input::Text("１２"),
        Input::Text(""),
        Input::Text("NaN"),
        Input::Text("inf"),
    ]);
    let expected = vec![
        (Value::Int(12), Value::Double(12.0)),
        (Value::Int(12), Value::Double(12.0)),
        (Value::Int(12), Value::Double(12.0)),
        (Value::Int(12), Value::Double(12.0)),
        (Value::Null, Value::Double(12.5)),
        (Value::Null, Value::Double(125.0)),
        (Value::Null, Value::Null),
        (Value::Null, Value::Null),
        (Value::Null, Value::Null),
        (Value::Null, Value::Null),
        (Value::Null, Value::Null),
    ];
    assert_eq!(output, expected);
}

#[test]
fn numeric_text_keeps_length_and_int_bounds() {
    let limit32 = format!("{}1", "0".repeat(31));
    let limit32_plus = format!("{limit32}0");
    let limit64 = format!("{}1", "0".repeat(63));
    let limit64_plus = format!("{limit64}0");
    let min_str = i64::MIN.to_string();
    let max_str = i64::MAX.to_string();
    let output = parse_pairs(&[
        Input::Text(&limit32),
        Input::Text(&limit32_plus),
        Input::Text(&limit64),
        Input::Text(&limit64_plus),
        Input::Text(&min_str),
        Input::Text(&max_str),
        Input::Text("-9223372036854775809"),
        Input::Text("-0.0"),
    ]);
    let expected = vec![
        (Value::Int(1), Value::Double(1.0)),
        (Value::Null, Value::Double(10.0)),
        (Value::Null, Value::Double(1.0)),
        (Value::Null, Value::Null),
        (Value::Int(i64::MIN), Value::Double(i64::MIN as f64)),
        (Value::Int(i64::MAX), Value::Double(i64::MAX as f64)),
        (Value::Null, Value::Double(-9_223_372_036_854_775_809.0)),
        (Value::Null, Value::Double(-0.0)),
    ];
    assert_eq!(output, expected);
    let Value::Double(neg_zero) = output.last().unwrap().1 else {
        panic!("expected -0.0");
    };
    assert_eq!(neg_zero.to_bits(), (-0.0f64).to_bits());
}

#[test]
fn parse_int_checks_the_exact_double_bounds_after_truncation() {
    let lower = i64::MIN as f64;
    let upper = -lower;
    let values = [
        Input::Double(lower.next_down()),
        Input::Double(lower),
        Input::Double(-2.75),
        Input::Double(upper.next_down()),
        Input::Double(upper),
    ];
    let output = parse_pairs(&values);
    let expected = vec![
        (Value::Null, Value::Double(lower.next_down())),
        (Value::Int(i64::MIN), Value::Double(lower)),
        (Value::Int(-2), Value::Double(-2.75)),
        (Value::Int(i64::MAX - 1023), Value::Double(upper.next_down())),
        (Value::Null, Value::Double(upper)),
    ];
    assert_eq!(output, expected);
}

#[test]
fn numeric_values_keep_their_direct_conversions() {
    let output = parse_pairs(&[
        Input::Int(7),
        Input::Double(2.5),
        Input::Double(f64::NAN),
        Input::Double(f64::INFINITY),
        Input::Bool(true),
    ]);
    let expected = vec![
        (Value::Int(7), Value::Double(7.0)),
        (Value::Int(2), Value::Double(2.5)),
        (Value::Null, Value::Null),
        (Value::Null, Value::Null),
        (Value::Null, Value::Null),
    ];
    assert_eq!(output, expected);
}
