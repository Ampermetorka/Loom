use crate::binary::Constants;
use crate::model::Value;
use crate::values::{Arena, Error, Result, Values};
use loom_strings::key_order;
use std::fmt::Write;
use std::rc::Rc;

const LIMIT: usize = 65_536;

const RECENT_SCHEMAS: usize = 4;

struct Writer<'a> {
    names: Vec<&'a str>,
    recent: Vec<(Vec<&'a str>, Rc<[usize]>)>,
    next_recent: usize,
    output: String,
    remaining: usize,
    nodes: usize,
}
impl<'a> Writer<'a> {
    fn push(&mut self, text: &str) -> bool {
        if self.output.len() + text.len() > LIMIT {
            return false;
        }
        self.output.push_str(text);
        true
    }
    fn quoted(&mut self, text: &str) -> bool {
        if !self.push("\"") {
            return false;
        }
        let mut from = 0;
        for (i, ch) in text.char_indices() {
            let escaped = match ch {
                '"' => "\\\"",
                '\\' => "\\\\",
                '/' => "\\/",
                '\u{8}' => "\\b",
                '\t' => "\\t",
                '\n' => "\\n",
                '\u{c}' => "\\f",
                '\r' => "\\r",
                '\0'..='\u{1f}' => "",
                _ => continue,
            };
            if !self.push(&text[from..i]) {
                return false;
            }
            if escaped.is_empty() {
                if self.output.len() + 6 > LIMIT {
                    return false;
                }
                let _ = write!(self.output, "\\u{:04x}", ch as u32);
            } else {
                if !self.push(escaped) {
                    return false;
                }
            }
            from = i + ch.len_utf8();
        }
        self.push(&text[from..]) && self.push("\"")
    }
    fn places(&mut self) -> Rc<[usize]> {
        if let Some((_, places)) = self.recent.iter().find(|(names, _)| names == &self.names) {
            return places.clone();
        }
        let mut places: Vec<usize> = (0..self.names.len()).collect();
        places.sort_by(|&a, &b| key_order(self.names[a], self.names[b]));
        let places: Rc<[usize]> = places.into();
        if self.recent.len() < RECENT_SCHEMAS {
            self.recent.push((self.names.clone(), places.clone()));
        } else {
            self.recent[self.next_recent] = (self.names.clone(), places.clone());
            self.next_recent = (self.next_recent + 1) % RECENT_SCHEMAS;
        }
        places
    }
    fn value(&mut self, v: Values<'a>, value: Value, depth: usize) -> Result<bool> {
        use Value::*;
        if self.remaining == 0 || self.nodes == 0 {
            return Ok(false);
        }
        self.remaining -= 1;
        self.nodes -= 1;
        Ok(match value {
            Null => self.push("null"),
            Bool(b) => self.push(if b { "true" } else { "false" }),
            Int(i) => self.push(&i.to_string()),
            Double(d) => {
                if !d.is_finite() {
                    return Ok(false);
                }
                if cfg!(target_vendor = "apple")
                    && d.trunc() == d
                    && (9_007_199_254_740_992.0..1e17).contains(&d.abs())
                {
                    return Ok(self.push(&(d as i64).to_string()));
                }
                let number = crate::number::description(d);
                self.push(number.strip_suffix(".0").unwrap_or(&number))
            }
            String(id) => {
                let s = v.string(id)?;
                let Some(n) = self.remaining.checked_sub(s.len()) else {
                    return Ok(false);
                };
                self.remaining = n;
                self.quoted(s)
            }
            List(range) => {
                let items = v.list(range)?;
                if depth == 0 || items.len() > self.nodes || !self.push("[") {
                    return Ok(false);
                }
                for (i, &item) in items.iter().enumerate() {
                    if (i != 0 && !self.push(",")) || !self.value(v, item, depth - 1)? {
                        return Ok(false);
                    }
                }
                self.push("]")
            }
            Record(id) => {
                let (keys, items) = v.record(id)?;
                if depth == 0 || keys.len() > self.nodes || !self.push("{") {
                    return Ok(false);
                }
                let mut sorted = true;
                for &id in keys {
                    let key = v.string(id)?;
                    let Some(left) = self.remaining.checked_sub(key.len()) else {
                        return Ok(false);
                    };
                    self.remaining = left;
                    sorted &= key.bytes().all(|b| b.is_ascii_lowercase());
                }
                let is_ordered = keys.len() <= 1 || sorted;
                self.names.clear();
                if !is_ordered {
                    for &id in keys {
                        self.names.push(v.string(id)?);
                    }
                }
                let order = (!is_ordered).then(|| self.places());
                for i in 0..keys.len() {
                    let index = order.as_ref().map_or(i, |order| order[i]);
                    let (key, item) = (keys[index], items[index]);
                    let s = v.string(key)?;
                    if (i != 0 && !self.push(","))
                        || !self.quoted(s)
                        || !self.push(":")
                        || !self.value(v, item, depth - 1)?
                    {
                        return Ok(false);
                    }
                }
                self.push("}")
            }
            Spans(_) => false,
        })
    }
}
pub(super) fn encode(c: &Constants<'_>, a: &mut Arena, value: Value) -> Result<Value> {
    let mut w = Writer {
        names: Vec::new(),
        recent: Vec::new(),
        next_recent: 0,
        output: String::new(),
        remaining: LIMIT,
        nodes: 8192,
    };
    let v = Values {
        constants: c,
        arena: a,
    };
    if w.value(v, value, 24)? {
        a.string(w.output)
    } else {
        Ok(Value::Null)
    }
}

#[test]
fn records_are_written_in_the_order_of_swift_without_the_host() {
    let c = Constants::default();
    let mut a = Arena::default();
    let names = ["{0}", "A", "a", "chat_id", "chatId", "chat2", "chat10"];
    let mut sorted = names;
    sorted.sort_unstable();
    let keys = sorted.map(|name| match a.push_text(name).unwrap() {
        Value::String(id) => id,
        _ => panic!(),
    });
    let values: Vec<Value> = (0..keys.len() as i64).map(Value::Int).collect();
    let record = a.record(&c, &keys, &values).unwrap();
    let text = encode(&c, &mut a, record).unwrap();
    let v = Values {
        constants: &c,
        arena: &a,
    };
    assert_eq!(
        v.text(text).unwrap(),
        r#"{"{0}":6,"a":1,"A":0,"chat_id":5,"chat2":3,"chat10":2,"chatId":4}"#
    );
}

#[test]
fn records_of_different_keys_keep_their_own_order() {
    let c = Constants::default();
    let mut a = Arena::default();
    let mut key = |name| match a.push_text(name).unwrap() {
        Value::String(id) => id,
        _ => panic!(),
    };
    let (outer, inner) = (
        [key("item"), key("userId")],
        [key("chat_id"), key("x10"), key("x2")],
    );
    let item = a
        .record(&c, &inner, &[Value::Int(1), Value::Int(2), Value::Int(3)])
        .unwrap();
    let row = a.record(&c, &outer, &[item, Value::Int(4)]).unwrap();
    let rows = a.list(&[row, item, row]).unwrap();
    let text = encode(&c, &mut a, rows).unwrap();
    let v = Values {
        constants: &c,
        arena: &a,
    };
    let item = r#"{"chat_id":1,"x2":3,"x10":2}"#;
    let row = format!(r#"{{"item":{item},"userId":4}}"#);
    assert_eq!(v.text(text).unwrap(), format!("[{row},{item},{row}]"));
}

#[cfg(target_vendor = "apple")]
#[test]
fn whole_numbers_are_written_as_foundation_does() {
    let c = Constants::default();
    let mut a = Arena::default();
    let numbers = [
        9_007_199_254_740_992.0,
        -9_007_199_254_740_992.0,
        99_999_999_999_999_984.0,
        1e17,
        -0.0,
    ];
    let list = a.list(&numbers.map(Value::Double)).unwrap();
    let text = encode(&c, &mut a, list).unwrap();
    let v = Values {
        constants: &c,
        arena: &a,
    };
    assert_eq!(
        v.text(text).unwrap(),
        "[9007199254740992,-9007199254740992,99999999999999984,1e+17,-0]"
    );
    let long = a.list(&[Value::Double(1e23); 3000]).unwrap();
    let text = encode(&c, &mut a, long).unwrap();
    let v = Values {
        constants: &c,
        arena: &a,
    };
    assert_eq!(
        v.text(text).unwrap(),
        format!("[{}]", ["1e+23"; 3000].join(","))
    );
}

#[test]
fn json_stops_at_the_depth_the_nodes_and_the_bytes_that_the_reader_takes() {
    let c = Constants::default();
    let mut a = Arena::default();
    let key = match a.push_text("k").unwrap() {
        Value::String(id) => id,
        _ => panic!(),
    };
    let (mut list, mut record) = (Value::Int(1), Value::Int(1));
    for depth in 1..=25 {
        list = a.list(&[list]).unwrap();
        record = a.record(&c, &[key], &[record]).unwrap();
        for value in [list, record] {
            assert_eq!(
                encode(&c, &mut a, value).unwrap() == Value::Null,
                depth > 24,
                "{depth}"
            );
        }
    }
    let empty = a.list(&[]).unwrap();
    for (count, is_long) in [(8_191, false), (8_192, true)] {
        let lists = a.list(&vec![empty; count]).unwrap();
        assert_eq!(encode(&c, &mut a, lists).unwrap() == Value::Null, is_long);
    }
    for (text, is_long) in [
        ("é".repeat(32_767), false),
        ("é".repeat(32_768), true),
        ("/".repeat(32_767), false),
        ("/".repeat(32_767) + "a", true),
    ] {
        let value = a.string(text).unwrap();
        assert_eq!(encode(&c, &mut a, value).unwrap() == Value::Null, is_long);
    }
    for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(encode(&c, &mut a, Value::Double(number)), Ok(Value::Null));
    }
}

#[test]
fn only_the_first_32_characters_quotes_and_slashes_are_escaped() {
    let c = Constants::default();
    let mut a = Arena::default();
    let source: String = ('\0'..='\u{20ff}')
        .chain("\u{feff}\u{fffd}\u{fffe}\u{1f986}\u{10ffff}".chars())
        .collect();
    let value = a.string(source.clone()).unwrap();
    let text = encode(&c, &mut a, value).unwrap();
    let v = Values {
        constants: &c,
        arena: &a,
    };
    let start = r#""\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007\b\t\n\u000b\f\r\u000e\u000f\u0010\u0011\u0012\u0013\u0014\u0015\u0016\u0017\u0018\u0019\u001a\u001b\u001c\u001d\u001e\u001f"#;
    let rest = source[32..]
        .replace('\\', r"\\")
        .replace('"', r#"\""#)
        .replace('/', r"\/");
    assert_eq!(v.text(text).unwrap(), format!("{start}{rest}\""));
}

#[test]
fn letters_outside_ascii_come_after_the_others_in_the_order_of_their_bytes() {
    let c = Constants::default();
    let mut a = Arena::default();
    let names = [
        "Z", "a2", "a10", "e\u{301}", "z", "É", "ß", "Ключ", "ключ", "中",
    ];
    let mut sorted = names;
    sorted.sort_unstable();
    let keys = sorted.map(|name| match a.push_text(name).unwrap() {
        Value::String(id) => id,
        _ => panic!(),
    });
    let record = a.record(&c, &keys, &[Value::Null; 10]).unwrap();
    let text = encode(&c, &mut a, record).unwrap();
    let v = Values {
        constants: &c,
        arena: &a,
    };
    let shown = [
        "a2", "a10", "e\u{301}", "z", "Z", "É", "ß", "Ключ", "ключ", "中",
    ]
    .map(|name| format!("\"{name}\":null"));
    assert_eq!(v.text(text).unwrap(), format!("{{{}}}", shown.join(",")));
}
