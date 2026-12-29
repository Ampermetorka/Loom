#![forbid(unsafe_code)]

use loom_compiler::Record;
use loom_compiler::{Options, Value, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust},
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

fn dice(mut state: u64) -> impl FnMut(usize) -> usize {
    move |sides| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % sides
    }
}

fn check(start: usize, rounds: usize, mut keys: impl FnMut(usize) -> Vec<Value>) {
    let orders = loom_tools::json::read(
        include_bytes!("../../../Tests/Fixtures/sort-order.json"),
        200_000,
        4,
        true,
    )
    .unwrap();
    let expected = orders.as_list().unwrap();
    let programs = [
        "sortBy(rows, row => row.key)",
        "sortBy(rows, row => row.place < 0 ? 0 : row.key)",
        r#"sort(rows, "key")"#,
    ]
    .map(|expr| {
        bytecode(&format!(
            "state rows = []\nstate out = []\non go() {{ out = map({expr}, row => row.place) }}\nText(\"\")"
        ))
    });
    for round in 0..rounds {
        let rows = Value::list(
            keys(round)
                .into_iter()
                .enumerate()
                .map(|(i, key)| {
                    Value::Record(Record::from_pairs([
                        ("key".into(), key),
                        ("place".into(), Value::Int(i as i64)),
                    ]))
                })
                .collect(),
        );
        with_inputs(&[&rows], |items| {
            for (method, bytes) in programs.iter().enumerate() {
                let mut page = Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
                assert_eq!(page.trust(), Trust::App);
                let before = page.revision();
                page.step(&[Event::Set(SlotId(0), items[0])]).unwrap();
                assert!(page.revision() > before);
                assert_eq!(export(page.values(), page.state()[0])?, rows);
                assert_eq!(export(page.values(), page.state()[1])?, Value::list(vec![]));
                page.step(&[Event::Handler("go", &[])]).unwrap();
                assert_eq!(
                    export(page.values(), page.state()[1])?,
                    expected[start + round],
                    "round {round}, method {method}"
                );
            }
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn short_rows_keep_the_recorded_order_of_whole_keys() {
    use Value::{Double, Int};
    let plain = [
        "a", "B", "z", "0", " ", "", "\0", "~", "й", "Ё", "и", "я", "é", "ÿ", "ß", "ơ", "ʿ", "ӿ", "«", "\u{a0}", "—",
        "\u{200d}", "漢", "你", "🎉", "\u{fe0f}",
    ];
    let rare = [
        "e\u{301}",
        "\u{301}",
        "и\u{306}",
        "😀",
        "각",
        "\u{212B}",
        "\u{387}",
        "ω",
        "س",
        "\u{5b0}",
        "a\u{323}\u{302}",
        "a\u{302}\u{323}",
        "\u{2000}",
        "\u{2029}",
    ];
    let numbers = [
        Int(0),
        Double(-0.0),
        Double(0.0),
        Double(0.5),
        Int(1 << 53),
        Double(9_007_199_254_740_992.0),
        Double(f64::INFINITY),
        Double(f64::NEG_INFINITY),
        Double(1e300),
        Int(-1),
        Double(-1.0),
        Double(-7.25),
    ];
    let mut roll = dice(11);
    check(0, 400, |round| {
        let count = 28 + roll(30);
        let unusual = roll(4) == 0;
        let long = roll(2) == 0;
        (0..count)
            .map(|_| {
                if round % 2 == 1 {
                    return if unusual && roll(9) == 0 {
                        Int((1 << 53) + 1)
                    } else {
                        numbers[roll(numbers.len())].clone()
                    };
                }
                let mut word = String::from(if long { "Письмо " } else { "" });
                for _ in 0..roll(6) {
                    let alphabet: &[&str] = if unusual && roll(9) == 0 { &rare } else { &plain };
                    word.push_str(alphabet[roll(alphabet.len())]);
                }
                Value::string(&word)
            })
            .collect()
    });
}

#[test]
fn long_rows_keep_the_recorded_order_after_swaps() {
    use Value::{Double, Int};
    let names = [
        "Zoe",
        "Анна",
        "«Анна»",
        "Борис — друг",
        "ёлка",
        "Ёлка",
        "漢字",
        "你好",
        "Иван 🎉",
        "Ольга ❤\u{fe0f}",
        "⭐ Анна",
        "✅ Борис",
        "Қазақстан",
        "Việt Nam",
        "𝓐𝓷𝓷𝓪",
        "",
        "é",
        "Анна\u{a0}Б",
    ]
    .map(Value::string);
    let numbers = [
        Int(3),
        Double(0.5),
        Double(-0.0),
        Int(0),
        Double(0.0),
        Double(f64::INFINITY),
        Double(-1e300),
        Int(-(1 << 53)),
        Double(3.0),
    ];
    let mut roll = dice(23);
    check(400, 600, |round| {
        let count = 64 + roll(137);
        let text = round % 2 == 0;
        let kind: &[Value] = if text { &names } else { &numbers };
        let mut keys: Vec<_> = (0..count).map(|_| kind[roll(kind.len())].clone()).collect();
        if round % 3 == 0 {
            keys.sort_by(|a, b| {
                if text {
                    loom_strings::precedence(a.as_str().unwrap(), b.as_str().unwrap())
                } else {
                    a.as_double().unwrap().partial_cmp(&b.as_double().unwrap()).unwrap()
                }
            });
            for _ in 0..roll(4) {
                keys.swap(
                    count - 1 - roll(6),
                    if roll(4) == 0 { roll(count) } else { count - 1 - roll(6) },
                );
            }
        }
        keys[0] = if text { Value::string("Adam") } else { Int(7) };
        if text {
            keys[count / 2] = Value::string("Яна");
        } else {
            keys[count - 1] = Double(2.25);
        }
        keys
    });
}
