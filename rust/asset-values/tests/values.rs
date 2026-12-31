use loom_asset_values::{Items, Limits, Value, decode, json, store};

fn members<'a>(items: Items<'a>, show: impl Fn((&'a str, Value<'a>)) -> String) -> String {
    items.map(show).collect::<Vec<_>>().join(",")
}

fn shown(value: Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(flag) => flag.to_string(),
        Value::Int(integer) => integer.to_string(),
        Value::Double(number) => format!("{number:?}"),
        Value::String(text) => format!("{text:?}"),
        Value::List(items) => format!("[{}]", members(items, |(_, value)| shown(value))),
        Value::Record(items) => format!("{{{}}}", members(items, |(key, value)| format!("{key:?}:{}", shown(value)))),
    }
}

fn read(reply: Option<Vec<u8>>, limits: Limits) -> Option<String> {
    let reply = reply?;
    let values = decode(&reply, limits).expect("a reply can be read again");
    assert_eq!(values.encoded(), reply);
    Some(shown(values.root()))
}

fn parsed(text: impl AsRef<[u8]>) -> Option<String> {
    read(json(text.as_ref(), Limits::JSON, false, false), Limits::JSON)
}

fn widget(text: impl AsRef<[u8]>) -> Option<String> {
    read(json(text.as_ref(), Limits::WIDGET_STATE, true, false), Limits::WIDGET_STATE)
}

fn unique(text: impl AsRef<[u8]>) -> Option<String> {
    read(json(text.as_ref(), Limits::PLUGIN_METADATA, false, true), Limits::PLUGIN_METADATA)
}

fn registry(bytes: &[u8]) -> Option<String> {
    read(store(bytes, false, Limits::STORE_REGISTRY), Limits::STORE_REGISTRY)
}

fn blob(bytes: &[u8]) -> Option<String> {
    read(store(bytes, true, Limits::STORE_BLOB), Limits::STORE_BLOB)
}

fn is(result: Option<String>, expected: &str) {
    assert_eq!(result.as_deref(), Some(expected));
}

fn record(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes = vec![7, members.len() as u8];
    for (key, value) in members {
        bytes.push(key.len() as u8);
        bytes.extend(key.as_bytes());
        bytes.extend(*value);
    }
    bytes
}

fn list_of_nulls(count: u32) -> Vec<u8> {
    let size = [count as u8 | 0x80, (count >> 7) as u8 | 0x80, (count >> 14) as u8];
    [&[6][..], &size, &vec![0; count as usize]].concat()
}

struct Seeds(u64);

impl Seeds {
    fn mutated(&mut self, source: &[u8], mode: usize) -> Vec<u8> {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let place = (self.0 % source.len() as u64) as usize;
        let byte = (self.0 >> 32) as u8;
        let mut bytes = source.to_vec();
        match mode {
            0 => bytes[place] ^= byte,
            1 => bytes.truncate(place),
            _ => bytes.insert(place, byte),
        }
        bytes
    }
}

#[test]
fn utf16_cannot_hide_repeated_keys() {
    let text = "{\"x\":\"\u{122}\",\"a\":1,\"a\":2,\"y\":\"\u{122}\"}";
    assert_eq!(unique(text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()), None);
    assert_eq!(unique(text.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<_>>()), None);
}

#[test]
fn metadata_refuses_repeated_keys() {
    for text in [
        r#"{"a":1,"a":2}"#,
        r#"{"a":1,"\u0061":2}"#,
        r#"{"x":{"b":[],"b":null}}"#,
        r#"[{"k":1,"k":1}]"#,
        r#"{"a":[}"#,
        r#"{"a":1,"b":2,"a":3}"#,
        "{\"\u{e9}\":1,\"e\u{301}\":2}",
        "{\"e\u{301}\":1,\"z\":3,\"\u{e9}\":2}",
    ] {
        assert_eq!(unique(text), None, "{text}");
    }
    is(parsed(r#"{"a":1,"a":2}"#), r#"{"a":1}"#);
    is(unique(r#"{"b":[{"a":1},{"a":2}],"a":{"a":"\"}"}}"#), r#"{"a":{"a":"\"}"},"b":[{"a":1},{"a":2}]}"#);
}

#[test]
fn every_kind_of_value_inside_lists_and_records() {
    is(
        widget(r#"{"title":"Hi 🐈","n":3,"options":[true,null,2.5,{"":false}]}"#),
        r#"{"n":3,"options":[true,null,2.5,{"":false}],"title":"Hi 🐈"}"#,
    );
    let kinds =
        ["null", "true", "false", "1", "0", "0.5", r#""1""#, r#""""#, "[]", "{}", "[[],{}]", r#"{"a":{"b":[null]}}"#];
    for a in kinds {
        is(parsed(a), a);
        for b in kinds {
            let sorted = format!(r#"{{"list":[{a},{b}],"record":{{"x":{b},"y":{a}}}}}"#);
            is(parsed(&sorted), &sorted);
            is(parsed(format!(r#" {{ "record" : {{ "y":{a} ,"x":{b}}}, "list":[{a}, {b} ] }} "#)), &sorted);
        }
    }
}

#[test]
fn widget_state_keeps_the_same_integer_in_each_number_form() {
    is(
        widget(r#"{"counts":[9007199254740993,9007199254740993.0,90071992547409930e-1,-9007199254740993.0,2.5]}"#),
        r#"{"counts":[9007199254740993,9007199254740993,9007199254740993,-9007199254740993,2.5]}"#,
    );
}

#[test]
fn whole_numbers_become_integers() {
    is(
        parsed(
            "[1.0,-0.0,1e2,1e15,1e16,2.5,9223372036854775807,-9223372036854775808,18446744073709551615,0.30000000000000004]",
        ),
        "[1,0,100,1000000000000000,1e16,2.5,9223372036854775807,-9223372036854775808,1.8446744073709552e19,0.30000000000000004]",
    );
    assert_eq!(parsed("1e999"), None);
}

#[test]
fn layout_of_a_reply_and_every_damaged_word() {
    let words: [u32; 49] = [
        0x3156_414c,
        6,
        5,
        5,
        4,
        0,
        0,
        0,
        0x3ff8_0000,
        3,
        0,
        0,
        0xffff_fffe,
        0xffff_ffff,
        5,
        0,
        2,
        0,
        0,
        6,
        0,
        2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        7,
        2,
        3,
        0,
        0,
        1,
        0,
        0,
        2,
        0,
        0,
        0,
        2,
        1,
        3,
        3,
        1,
        4,
        4,
        1,
    ];
    let reply = |words: &[u32], text: &[u8]| {
        let mut bytes: Vec<_> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend(text);
        bytes
    };
    let text = "éabc".as_bytes();
    let whole = reply(&words, text);
    let expected = r#"{"a":1.5,"b":[-2,"é"],"c":null}"#;
    for source in [expected, r#"{"c":null,"b":[-2,"é"],"b":7,"a":1.5}"#] {
        assert_eq!(json(source.as_bytes(), Limits::JSON, false, false).as_ref(), Some(&whole));
    }
    is(read(Some(whole.clone()), Limits::JSON), expected);
    for i in (0..words.len()).filter(|i| ![7, 8, 12, 13, 24].contains(i)) {
        let mut damaged = words;
        damaged[i] ^= 1;
        assert!(decode(&reply(&damaged, text), Limits::JSON).is_none(), "word {i}");
    }
    for i in 0..2 {
        let mut damaged = text.to_vec();
        damaged[i] = 0xff;
        assert!(decode(&reply(&words, &damaged), Limits::JSON).is_none(), "byte {i}");
    }
    for size in 0..whole.len() {
        assert!(decode(&whole[..size], Limits::JSON).is_none(), "{size} bytes");
    }
    assert!(decode(&[&whole[..], &[0]].concat(), Limits::JSON).is_none());
    let mut infinite = words;
    infinite[8] = 0x7ff0_0000;
    assert!(decode(&reply(&infinite, text), Limits::JSON).is_none());
    let unused = [&[0x3156_414c, 2, 0, 0][..], &[0; 10]].concat();
    assert!(decode(&reply(&unused, &[]), Limits::JSON).is_none());
}

#[test]
fn a_value_cannot_be_used_twice_and_a_text_cannot_be_cut_inside_a_letter() {
    let mut alias = json(b"[1,2]", Limits::JSON, false, false).unwrap();
    alias[16 + 3 * 20 + 12] = 0;
    assert!(decode(&alias, Limits::JSON).is_none());
    let mut cut = json("[\"é\",\"é\"]".as_bytes(), Limits::JSON, false, false).unwrap();
    assert!(decode(&cut, Limits::JSON).is_some());
    (cut[16 + 8], cut[16 + 20 + 4], cut[16 + 20 + 8]) = (1, 1, 3);
    assert!(decode(&cut, Limits::JSON).is_none());
}

#[test]
fn a_payload_may_have_its_keys_in_any_order_but_not_twice() {
    let keys = |first: &str, second: &str| {
        let mut reply = json(r#"{"a":1,"b":2}"#.as_bytes(), Limits::JSON, false, false).unwrap();
        reply.truncate(reply.len() - 2);
        let edges = 16 + 3 * 20;
        reply[edges + 8] = first.len() as u8;
        reply[edges + 16] = first.len() as u8;
        reply[edges + 20] = second.len() as u8;
        reply[12] = (first.len() + second.len()) as u8;
        reply.extend(first.bytes().chain(second.bytes()));
        decode(&reply, Limits::JSON).map(|values| {
            let sorted = values.encoded();
            (shown(values.root()), shown(decode(&sorted, Limits::JSON).unwrap().root()))
        })
    };
    assert_eq!(keys("b", "a"), Some((r#"{"b":1,"a":2}"#.into(), r#"{"a":2,"b":1}"#.into())));
    assert_eq!(keys("a", "a"), None);
    assert_eq!(keys("\u{e9}", "e\u{301}"), None);
}

#[test]
fn a_widget_needs_a_record() {
    assert_eq!(widget("[1]"), None);
    is(parsed("[1]"), "[1]");
    assert_eq!(parsed([0xff]), None);
    assert_eq!(parsed(""), None);
}

#[test]
fn depth_ends_at_the_limit() {
    let nested = |count: usize, inside: &str| "[".repeat(count) + inside + &"]".repeat(count);
    assert!(parsed(nested(24, "0")).is_some());
    assert!(parsed(nested(24, "")).is_some());
    assert_eq!(parsed(nested(25, "")), None);
    assert_eq!(parsed(nested(200_000, "")), None);
    let inside_record = |count, inside| format!("{{\"x\":{}}}", nested(count, inside));
    assert!(widget(inside_record(16, "0")).is_some());
    assert!(widget(inside_record(17, "")).is_some());
    assert_eq!(widget(inside_record(17, "0")), None);
    assert_eq!(widget(inside_record(18, "")), None);
    let stored = |count, last| [[6, 1].repeat(count), vec![last]].concat();
    assert!(registry(&stored(16, 0)).is_some());
    assert_eq!(registry(&stored(17, 0)), None);
    assert!(blob(&[b"LST1\x01\x01a", &stored(16, 0)[..]].concat()).is_some());
    assert_eq!(blob(&[b"LST1\x01\x01a", &stored(17, 0)[..]].concat()), None);
}

#[test]
fn values_and_bytes_end_at_the_limit() {
    let list = |count| format!("[{}]", vec!["0"; count].join(","));
    assert!(parsed(list(8191)).is_some());
    assert_eq!(parsed(list(8192)), None);
    let repeated = |count| format!("{{{}}}", vec!["\"a\":0"; count].join(","));
    is(parsed(repeated(8191)), r#"{"a":0}"#);
    assert_eq!(parsed(repeated(8192)), None);
    let spaces = |count: usize| [vec![b' '; count - 1], vec![b'0']].concat();
    is(parsed(spaces(64 << 10)), "0");
    assert_eq!(parsed(spaces((64 << 10) + 1)), None);
    assert!(registry(&list_of_nulls(99_999)).is_some());
    assert_eq!(registry(&list_of_nulls(100_000)), None);
    let keys = |count: u16| {
        let mut bytes = [b"LST1", &[count as u8 | 0x80, (count >> 7) as u8][..]].concat();
        (0..count).for_each(|i| bytes.extend([2, (i >> 7) as u8, i as u8 & 0x7f, 0]));
        bytes
    };
    assert!(blob(&keys(5000)).is_some());
    assert_eq!(blob(&keys(5001)), None);
    let long_key =
        |size: u16| [b"LST1\x01", &[size as u8 | 0x80, (size >> 7) as u8][..], &vec![b'k'; size.into()], &[0]].concat();
    assert!(blob(&long_key(256)).is_some());
    assert_eq!(blob(&long_key(257)), None);
}

#[test]
fn old_stores() {
    let bytes = b"LST1\x02\x01a\x03\x01\x01b\x06\x01\x02";
    is(blob(bytes), r#"{"a":-1,"b":[true]}"#);
    for size in 0..bytes.len() {
        assert_eq!(blob(&bytes[..size]), None);
    }
    is(registry(&[6, 1, 6, 2, 5, 2, 105, 100, 3, 0]), r#"[["id",0]]"#);
    assert_eq!(registry(&record(&[("b", &[0]), ("a", &[0])])), None);
    assert_eq!(registry(&record(&[("a", &[0]), ("a", &[0])])), None);
    let largest = [&[3][..], &[0xff; 9]].concat();
    is(registry(&[&largest[..], &[1]].concat()), "-9223372036854775808");
    assert_eq!(registry(&[&largest[..], &[2]].concat()), None);
    assert_eq!(registry(&[&[4][..], &f64::NAN.to_le_bytes()].concat()), None);
    is(registry(&[&[4][..], &(-0.0f64).to_le_bytes()].concat()), "-0.0");
    assert_eq!(registry(&[6, 0xff, 0xff, 0xff, 0xff, 0x0f, 0]), None);
    assert_eq!(registry(&[8]), None);
    assert_eq!(registry(&[0, 0]), None);
}

#[test]
fn an_old_store_can_repeat_a_key_that_is_not_a_neighbour() {
    let stored = record(&[
        ("\u{e9}\u{e9}", &[6, 1, 5, 3, b'o', b'n', b'e']),
        ("\u{e9}\u{e9}a", &[2]),
        ("e\u{301}e\u{301}", &[5, 3, b't', b'w', b'o']),
    ]);
    is(registry(&stored), "{\"\u{e9}\u{e9}\":\"two\",\"\u{e9}\u{e9}a\":true}");
}

#[test]
fn keys_follow_the_order_of_swift() {
    let sorted = |keys: &[&str]| {
        let text = keys.iter().map(|key| format!("\"{key}\":0")).collect::<Vec<_>>().join(",");
        let reply = json(format!("{{{text}}}").as_bytes(), Limits::JSON, false, false).unwrap();
        let Value::Record(items) = decode(&reply, Limits::JSON).unwrap().root() else { panic!() };
        items.map(|(key, _)| key.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(
        sorted(&["f", "\u{e9}", "e", "Z", "\u{1f600}", "\u{439}"]),
        ["Z", "e", "f", "\u{e9}", "\u{439}", "\u{1f600}"]
    );
    let long = "e\u{301}e\u{301}e\u{301}";
    assert_eq!(sorted(&[long, "\u{e9}\u{e9}\u{e9}a"]), ["\u{e9}\u{e9}\u{e9}a", long]);
    assert_eq!(sorted(&[long, "\u{e9}\u{e9}\u{e9}a", "b"]), ["b", "\u{e9}\u{e9}\u{e9}a", long]);
    let vowel = "\u{f71}\u{f72}";
    let vowels = [vowel, &vowel.repeat(2), &vowel.repeat(3), &vowel.repeat(4)];
    assert_eq!(sorted(&[vowels[2], vowels[0], vowels[3], vowels[1]]), vowels);
    let ring = ["\u{ac00}b", "\u{1100}\u{1161}", "\u{1100}\u{1161}a"];
    assert_eq!(sorted(&ring).len(), 3);
}

#[test]
fn many_keys_that_go_back_far_take_no_quadratic_time() {
    let mut keys: Vec<_> = (700..1100).map(|count| "e\u{301}".repeat(count)).collect();
    keys.extend((0..900).map(|i| format!("{}{i}", "\u{e9}".repeat(1100))));
    let text = keys.iter().rev().map(|key| format!("\"{key}\":0")).collect::<Vec<_>>().join(",");
    let start = std::time::Instant::now();
    assert!(json(format!("{{{text}}}").as_bytes(), Limits::WIDGET_RENDER_MESSAGE, false, true).is_some());
    assert!(start.elapsed().as_secs() < 2);
}

#[test]
fn texts_keep_a_byte_order_mark() {
    is(
        parsed("{\"a\":1,\"\u{feff}a\":\"\u{feff}hello\"}"),
        &format!("{{\"a\":1,{:?}:{:?}}}", "\u{feff}a", "\u{feff}hello"),
    );
    is(registry(&[5, 5, 0xef, 0xbb, 0xbf, 104, 105]), &format!("{:?}", "\u{feff}hi"));
    for text in [&[0xff][..], &[0xf0, 0x9f, 0x98], &[0xed, 0xa0, 0x80], &[0xef, 0xbb, 0xbf, 0x80]] {
        assert_eq!(registry(&[&[5, text.len() as u8], text].concat()), None);
    }
}

#[test]
fn several_long_lists() {
    let list = list_of_nulls(60_000);
    let input = [b"LST1\x02\x01a", &list[..], b"\x01b", &list].concat();
    let reply = store(&input, true, Limits::STORE_BLOB).unwrap();
    assert!(reply.len() <= 16 + input.len() * 32);
    assert!(reply.len() <= Limits::STORE_BLOB.reply_bytes());
    let Value::Record(items) = decode(&reply, Limits::STORE_BLOB).unwrap().root() else { panic!() };
    let sizes: Vec<_> = items
        .map(|(key, value)| (key, matches!(value, Value::List(items) if items.clone().count() == 60_000)))
        .collect();
    assert_eq!(sizes, [("a", true), ("b", true)]);
}

#[test]
fn commas_and_the_byte_order_mark() {
    for (text, expected) in [
        ("[1,]", "[1]"),
        ("[1, ]", "[1]"),
        ("[1 ,]", "[1]"),
        ("[1,\n]\n", "[1]"),
        ("[1,2,]", "[1,2]"),
        ("[[1,],{\"a\":[2,]}]", r#"[[1],{"a":[2]}]"#),
        (r#"{"a":1 , }"#, r#"{"a":1}"#),
        (r#"{"a":{"b":[1,],},}"#, r#"{"a":{"b":[1]}}"#),
        (r#"{"a":1,"b":0,"\u0061":2,"a":3}"#, r#"{"a":1,"b":0}"#),
        (r#"[{"k":"first","k":"second"}]"#, r#"[{"k":"first"}]"#),
        ("\u{feff}[1]", "[1]"),
    ] {
        is(parsed(text), expected);
    }
    is(widget("\u{feff} {\"a\":1,} "), r#"{"a":1}"#);
    for text in [
        "[,]",
        "[ , ]",
        "[1,,]",
        "[1,,2]",
        "{,}",
        "{ , }",
        r#"{"a":1,,}"#,
        r#"{"a":1,,"b":2}"#,
        "\u{feff}\u{feff}[1]",
        " \u{feff}[1]",
        "\u{feff}",
        "[1",
        "[1}",
        r#"{"a"}"#,
        r#"{"a" 1}"#,
        r#"{"a":}"#,
        "1 2",
    ] {
        assert_eq!(parsed(text), None, "{text}");
    }
}

#[test]
fn damaged_input_is_refused_or_read_again() {
    let text = r#"{"nested":{"two":[],"one":[2,3]},"a":["🌦️",0,0.5,true,null]}"#.as_bytes();
    let reply = json(text, Limits::JSON, false, false).unwrap();
    let stored = b"LST1\x02\x01a\x03\x01\x01b\x06\x01\x02";
    let mut seeds = Seeds(0x251f_e9dc_b722_783a);
    let mut accepted = [0; 3];
    for i in 0..8192 {
        accepted[0] += usize::from(parsed(seeds.mutated(text, i % 3)).is_some());
        accepted[1] += usize::from(blob(&seeds.mutated(stored, i % 3)).is_some());
        if let Some(values) = decode(&seeds.mutated(&reply, i % 3), Limits::JSON) {
            accepted[2] += 1;
            assert!(read(Some(values.encoded()), Limits::JSON).is_some());
        }
    }
    assert!(accepted.iter().all(|&count| count > 50), "{accepted:?}");
}

#[test]
fn a_store_ends_at_its_limits() {
    let text = |size: u32| {
        let mut bytes = vec![5, size as u8 | 0x80, (size >> 7) as u8 | 0x80, (size >> 14) as u8];
        bytes.resize(4 + size as usize, b'x');
        bytes
    };
    assert!(registry(&text(1 << 20)).is_some());
    assert_eq!(registry(&text((1 << 20) + 1)), None);
    let whole = |last| [vec![6, 5], text(1_000_000).repeat(4), text(last)].concat();
    let last = (4 << 20) - whole(0).len() as u32;
    assert!(registry(&whole(last)).is_some());
    assert_eq!(registry(&whole(last + 1)), None);
    let key = |size| [vec![7, 1], text(size)[1..].to_vec(), vec![0]].concat();
    assert!(registry(&key(1 << 20)).is_some());
    assert_eq!(registry(&key((1 << 20) + 1)), None);
    let nulls = |count| [b"LST1\x01\x01a", &list_of_nulls(count)[..]].concat();
    assert!(store(&nulls(499_999), true, Limits::STORE_BLOB).is_some());
    assert!(store(&nulls(500_000), true, Limits::STORE_BLOB).is_none());
}

#[test]
fn two_texts_cannot_share_a_letter() {
    is(registry(&[6, 2, 5, 2, 0xc3, 0xa9, 5, 0]), r#"["é",""]"#);
    assert_eq!(registry(&[6, 2, 5, 1, 0xc3, 5, 1, 0xa9]), None);
    assert_eq!(registry(&[7, 1, 1, 0xa9, 5, 1, 0xc3]), None);
}

#[test]
fn a_payload_ends_at_the_limits_of_its_reader() {
    let read_as_widget = |text: String| {
        let reply = json(text.as_bytes(), Limits::PLUGIN_METADATA, false, false).unwrap();
        decode(&reply, Limits::WIDGET_STATE).is_some()
    };
    let nested = |depth: usize| format!("{}0{}", "[".repeat(depth), ",0]".repeat(depth));
    assert!(read_as_widget(nested(17)));
    assert!(!read_as_widget(nested(18)));
    let list = |count| format!("[{}]", vec!["0"; count].join(","));
    assert!(read_as_widget(list(4096)));
    assert!(!read_as_widget(list(4097)));
    let text = |size| format!("\"{}\"", "x".repeat(size));
    assert!(read_as_widget(text(16 << 10)));
    assert!(!read_as_widget(text((16 << 10) + 1)));
    let words = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>();
    assert!(decode(&words(&[0x3156_414c, 0, 0, 0]), Limits::JSON).is_none());
    let unused = [&[0x3156_414c, 2, 1, 0][..], &[0; 13]].concat();
    assert!(decode(&words(&unused), Limits::JSON).is_none());
}

#[test]
fn every_limit_of_swift_has_the_same_number() {
    let varint = |size: usize| [size as u8 | 0x80, (size >> 7) as u8 | 0x80, (size >> 14) as u8];
    let text = |size: usize| [&[5][..], &varint(size), &vec![b'x'; size]].concat();
    for (limits, input_bytes, nodes, depth, reply_bytes) in [
        (Limits::JSON, 65_536, 8192, 24, 327_696),
        (Limits::PLUGIN_METADATA, 2_097_152, 65_536, 24, 4_194_320),
        (Limits::STORE_REGISTRY, 4_194_304, 100_000, 16, 7_394_320),
        (Limits::STORE_BLOB, 4_259_840, 500_001, 17, 20_259_888),
        (Limits::WIDGET_STATE, 16_384, 4097, 17, 147_504),
        (Limits::WIDGET_CALLBACK, 1_048_576, 16_384, 24, 1_572_880),
        (Limits::WIDGET_RENDER_MESSAGE, 4_194_304, 65_536, 24, 6_291_472),
        (Limits::LOCAL_WIDGET_STORAGE, 524_288, 524_290, 1, 17_301_584),
    ] {
        assert_eq!(Limits::known(input_bytes, nodes, depth), Some(limits));
        for (more_bytes, more_nodes, more_depth) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)] {
            assert_eq!(Limits::known(input_bytes + more_bytes, nodes + more_nodes, depth + more_depth), None);
        }
        assert_eq!(limits.reply_bytes(), reply_bytes);

        let is_read = |text: Vec<u8>| json(&text, limits, false, false).is_some();
        let is_stored = |bytes: Vec<u8>| store(&bytes, false, limits).is_some();
        let spaces = |count: usize| [vec![b' '; count - 1], vec![b'0']].concat();
        let list = |count: usize| format!("[{}]", vec!["0"; count - 1].join(",")).into_bytes();
        let nested = |count: usize| format!("{}0{}", "[".repeat(count), "]".repeat(count)).into_bytes();
        let texts = |size: usize| {
            let whole = size / 1_000_000;
            let rest = size - 2 - whole * 1_000_004 - 4;
            [vec![6, whole as u8 + 1], text(1_000_000).repeat(whole), text(rest)].concat()
        };
        let nulls = |count: usize| [&[6][..], &varint(count - 1), &vec![0; count - 1]].concat();
        let deep = |count| [[6, 1].repeat(count), vec![0]].concat();
        assert_eq!(texts(input_bytes).len(), input_bytes);
        assert_eq!([is_read(spaces(input_bytes)), is_read(spaces(input_bytes + 1))], [true, false]);
        let has_room = nodes <= input_bytes;
        assert_eq!([is_read(list(nodes)), is_read(list(nodes + 1))], [has_room, false]);
        assert_eq!([is_read(nested(depth)), is_read(nested(depth + 1))], [true, false]);
        assert_eq!([is_stored(texts(input_bytes)), is_stored(texts(input_bytes + 1))], [true, false]);
        assert_eq!([is_stored(nulls(nodes)), is_stored(nulls(nodes + 1))], [has_room, false]);
        assert_eq!([is_stored(deep(depth)), is_stored(deep(depth + 1))], [true, false]);

        let payload = |count: usize, pool: usize| {
            let mut words = vec![0x3156_414c, count as u32, count as u32 - 1, pool as u32, 5, 0, pool as u32, 0, 0];
            words.resize(4 + (count - 1) * 5, 0);
            words.extend([6, 0, count as u32 - 1, 0, 0]);
            (0..count as u32 - 1).for_each(|child| words.extend([child, 0, 0]));
            let mut bytes: Vec<_> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            bytes.resize(bytes.len() + pool, b'x');
            bytes
        };
        let largest = payload(nodes, input_bytes);
        assert_eq!(largest.len(), reply_bytes - 12);
        assert!(decode(&largest, limits).is_some());
        assert!(decode(&payload(nodes + 1, input_bytes), limits).is_none());
        assert!(decode(&payload(nodes, input_bytes + 1), limits).is_none());
        let chain = |depth: usize| {
            let nodes = [vec![0; 5], (0..depth as u32).flat_map(|edge| [6, edge, 1, 0, 0]).collect()].concat();
            let edges = (0..depth as u32).flat_map(|child| [child, 0, 0]);
            let words = [0x3156_414c, depth as u32 + 1, depth as u32, 0].into_iter().chain(nodes).chain(edges);
            words.flat_map(u32::to_le_bytes).collect::<Vec<_>>()
        };
        assert!(decode(&chain(depth), limits).is_some());
        assert!(decode(&chain(depth + 1), limits).is_none());
    }
}

#[test]
fn fractions_keep_every_digit() {
    let numbers = [
        0.1_f64 + 0.2_f64,
        0.8414709848078965,
        55.755826000000006,
        -122.41941550000001,
        0.9999999999999999,
    ];
    let text = format!(
        "[{}]",
        numbers.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(",")
    );
    let reply = json(text.as_bytes(), Limits::JSON, false, false).unwrap();
    let values = decode(&reply, Limits::JSON).unwrap();
    let Value::List(items) = values.root() else {
        panic!("expected list");
    };
    let parsed_bits: Vec<u64> = items
        .map(|(_, value)| match value {
            Value::Double(number) => number.to_bits(),
            other => panic!("expected double, got {other:?}"),
        })
        .collect();
    assert_eq!(parsed_bits, numbers.map(f64::to_bits));
}

#[test]
fn mutated_metadata_input_and_reply_stay_within_limits() {
    let limits = Limits::PLUGIN_METADATA;
    let input = br#"{"format":1,"entries":[{"id":"test.entry","payload":"AAEC"}]}"#;
    let reply = json(input, limits, false, false).unwrap();
    for index in 0..input.len() {
        for byte in [0u8, 0x22, 0x7f, 0xff] {
            let mut mutation = input.to_vec();
            mutation[index] = byte;
            if let Some(encoded) = json(&mutation, limits, false, false) {
                assert!(decode(&encoded, limits).is_some());
            }
        }
    }
    for index in 0..reply.len() {
        for byte in [0u8, 0x22, 0x7f, 0xff] {
            let mut mutation = reply.clone();
            mutation[index] = byte;
            if let Some(values) = decode(&mutation, limits) {
                assert!(decode(&values.encoded(), limits).is_some());
            }
        }
    }
}
