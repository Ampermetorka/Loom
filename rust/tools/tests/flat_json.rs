#![forbid(unsafe_code)]

use loom_compiler::Record;
use loom_compiler::{Options, Value, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Session},
};
use loom_tools::runner::values::{export, with_inputs};

fn bytecode(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

fn encode(items: Vec<Value>) -> Value {
    let bytes = bytecode(
        r#"state payload = ""
on run(items) { payload = jsonEncode(items) }
Text("x")"#,
    );
    let mut page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(page.trust(), Trust::App);
    with_inputs(&[&Value::list(items)], |args| {
        page.step(&[Event::Handler("run", args)]).unwrap();
        export(page.values(), page.state()[0])
    })
    .unwrap()
}

#[test]
fn scalar_arrays_count_the_root_and_respect_the_byte_cap() {
    let mut items = vec![Value::Int(0); 8191];
    assert_eq!(encode(items.clone()).as_str().unwrap().len(), 16_383);
    items.push(Value::Null);
    assert_eq!(encode(items), Value::Null);
    let mut numbers = vec![Value::Int(999_999_999_999_999); 4000];
    numbers[..1535].fill(Value::Int(9_999_999_999_999_999));
    assert_eq!(encode(numbers.clone()).as_str().unwrap().len(), 65_536);
    numbers[1535] = Value::Int(9_999_999_999_999_999);
    assert_eq!(encode(numbers), Value::Null);
}

#[test]
fn quotes_separators_and_escaped_slashes_count_towards_the_limit() {
    let encode_last = |text: &str| {
        let mut items = vec![Value::string(""); 31];
        items.push(Value::string(text));
        encode(items)
    };
    let text = "x".repeat(65_536 - 97);
    assert_eq!(encode_last(&text).as_str().unwrap().len(), 65_536);
    assert_eq!(encode_last(&format!("{text}x")), Value::Null);
    assert_eq!(encode_last(&format!("{}/", &text[..text.len() - 1])), Value::Null);
}

#[test]
fn fractions_round_trip_in_their_shortest_decimal_form() {
    let numbers = [19.99, 0.1, -2.675, 1e-7, 0.30000000000000004];
    let price = Record::from_pairs([("price".into(), Value::Double(19.99))]);
    let mut items = vec![Value::Record(price)];
    items.extend(numbers.map(Value::Double));
    let encoded = encode(items);
    let text = encoded.as_str().unwrap();
    assert!(text.starts_with(r#"[{"price":19.99},19.99,0.1,-2.675,"#), "{text}");
    let parsed: Vec<_> = text[1..text.len() - 1]
        .split(',')
        .skip(1)
        .map(|s| s.parse::<f64>().unwrap())
        .collect();
    assert_eq!(parsed, numbers);
    let tiny = encode(vec![Value::Double(1.5e-300)]);
    let text = tiny.as_str().unwrap();
    assert_eq!(text[1..text.len() - 1].parse::<f64>().unwrap(), 1.5e-300);
}
