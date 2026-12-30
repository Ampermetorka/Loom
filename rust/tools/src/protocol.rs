use crate::{Record, Value, docs::quote};

pub fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(Record::from_pairs(
        fields.into_iter().map(|(k, v)| (k.into(), v)),
    ))
}

pub use loom_compiler::language::Fields;

pub fn encode(value: &Value) -> String {
    serialize(value, &[])
}
pub use crate::json::printed;
pub(crate) fn rpc(value: &Value, orders: &[&[&str]]) -> String {
    serialize(value, orders)
}
fn serialize(value: &Value, orders: &[&[&str]]) -> String {
    fn write(v: &Value, out: &mut String, orders: &[&[&str]]) {
        match v {
            Value::Null => out.push_str("null"),
            Value::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
            Value::Int(i) => out.push_str(&i.to_string()),
            Value::Double(d) => out.push_str(&d.to_string()),
            Value::String(s) => out.push_str(&quote(s)),
            Value::List(items) => {
                out.push('[');
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',')
                    }
                    write(v, out, orders)
                }
                out.push(']')
            }
            Value::Record(fields) => {
                out.push('{');
                let ordered = orders.iter().find(|keys| {
                    keys.len() == fields.len() && keys.iter().all(|k| fields.get(k).is_some())
                });
                let mut pair = |i: usize, k: &str, v: &Value| {
                    if i > 0 {
                        out.push(',')
                    }
                    out.push_str(&quote(k));
                    out.push(':');
                    write(v, out, orders)
                };
                if let Some(keys) = ordered {
                    for (i, key) in keys.iter().enumerate() {
                        pair(i, key, fields.get(key).unwrap())
                    }
                } else {
                    for (i, (k, v)) in fields.iter().enumerate() {
                        pair(i, k, v)
                    }
                }
                out.push('}')
            }
            Value::LongList(_) => out.push_str("null"),
        }
    }
    let mut out = String::new();
    write(value, &mut out, orders);
    out
}
