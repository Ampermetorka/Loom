use crate::{Record, Value, scenario::Scenario};
use loom_compiler::Document;

pub(super) const MANY: usize = 20_000;
pub(super) const BUILT: usize = 200;

struct Random(u64);

impl Random {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound as u64) as usize
    }
}

pub(super) fn fill(
    name: &str,
    document: &Document,
    scenario: &mut Scenario,
    many: usize,
) -> usize {
    let mut random = Random(0x5EED);
    let mut rows = 0;
    for slot in &document.state {
        let value = scenario.state.get(&*slot.name).unwrap_or(&slot.initial);
        let Some(longest) = longest(value) else {
            continue;
        };
        let count = match name {
            "none" => 0,
            "one" => 1,
            "many" => many,
            _ => {
                rows = rows.max(longest);
                continue;
            }
        };
        rows = count;
        let resized = resize(value, count, &mut random);
        scenario.state.insert(slot.name.to_string(), resized);
    }
    rows
}

fn templates(items: &[Value]) -> bool {
    !items.is_empty() && items.iter().all(|item| item.as_record().is_some())
}

fn longest(value: &Value) -> Option<usize> {
    match value {
        Value::Record(fields) => fields.iter().filter_map(|(_, field)| longest(field)).max(),
        value => value
            .as_list()
            .filter(|items| templates(items))
            .map(<[Value]>::len),
    }
}

fn resize(value: &Value, count: usize, random: &mut Random) -> Value {
    match value {
        Value::Record(fields) => Value::Record(Record::from_pairs(
            fields
                .iter()
                .map(|(name, field)| (name.clone(), resize(field, count, random))),
        )),
        value => match value.as_list().filter(|items| templates(items)) {
            Some(items) => Value::list(
                (0..count)
                    .map(|index| match items.get(index) {
                        Some(item) => item.clone(),
                        None => row(&items[index % items.len()], index, random),
                    })
                    .collect(),
            ),
            None => value.clone(),
        },
    }
}

fn row(template: &Value, index: usize, random: &mut Random) -> Value {
    let Some(fields) = template.as_record() else {
        return template.clone();
    };
    Value::Record(Record::from_pairs(fields.iter().map(|(name, field)| {
        let field = match field {
            Value::String(text) if &**name == "id" => Value::string(&format!("{text}-{index}")),
            Value::Int(_) if &**name == "id" => Value::Int(1_000_000 + index as i64),
            Value::String(text) if text.contains(' ') => {
                Value::string(&vec![&**text; 1 + random.next(3)].join(" "))
            }
            field => field.clone(),
        };
        (name.clone(), field)
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Fields;

    #[test]
    fn generated_rows_have_their_own_ids_and_are_the_same_every_time() {
        let source =
            "state rows = [[\"id\": 1, \"title\": \"A long title\"]]\nstate names = [\"Ann\"]\nText(\"x\")";
        let compiled = loom_compiler::compile(source, &loom_compiler::Options {
            libraries: &loom_compiler::libraries::Libraries::standard(),
            trust: loom_compiler::Trust::App,
            prelude: None,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        })
        .unwrap();
        let made = |name| {
            let mut scenario = Scenario::default();
            let rows = fill(name, &compiled.document, &mut scenario, MANY);
            (rows, scenario.state)
        };
        let (count, state) = made("many");
        assert_eq!((count, &state), (MANY, &made("many").1));
        assert!(!state.contains_key("names"));
        let rows = state["rows"].as_list().unwrap();
        let ids = rows
            .iter()
            .map(|row| row.field("id").text())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!((rows.len(), ids.len()), (MANY, MANY));
        assert!(rows.iter().any(|row| row.string("title") == Some("A long title A long title")));
        assert_eq!(made("mock"), (1, Default::default()));
        assert_eq!(made("none").1["rows"], Value::list(vec![]));
        assert_eq!(made("one").1["rows"].as_list().unwrap(), &rows[..1]);
    }
}
