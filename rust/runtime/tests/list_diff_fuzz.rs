#![forbid(unsafe_code)]

#[path = "layout_support/mod.rs"]
mod support;

use loom_runtime::{
    layout::{box_model::Size, page::PageLayout, tree::Kind},
    model::{Frame, SlotId, Trust, Value},
    page::Page,
    session::{Event, Input},
};

const VIEWPORT: Size = Size {
    width: 300.,
    height: 400.,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Null,
    Int(i64),
    Text(&'static str),
    Double(u64),
}

impl Key {
    fn input(self) -> Input<'static> {
        match self {
            Self::Null => Input::Null,
            Self::Int(value) => Input::Int(value),
            Self::Text(value) => Input::Text(value),
            Self::Double(bits) => Input::Double(f64::from_bits(bits)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Row {
    id: Key,
    label: &'static str,
    pad: i64,
}

struct View {
    page: Box<Page<'static>>,
    layout: PageLayout,
}

fn fixture(key: &str) -> Vec<u8> {
    let hex = match key {
        "r.id" => include_str!("fixtures/list-diff-fuzz-id.txt"),
        "[r.id, 1]" => include_str!("fixtures/list-diff-fuzz-array.txt"),
        _ => unreachable!(),
    };
    support::bytes(hex.trim())
}

impl View {
    fn open(data: &[u8], trust: Trust) -> Self {
        Self {
            page: support::hosted(data, &[], trust),
            layout: support::page(),
        }
    }

    fn set(&mut self, rows: &[Row]) {
        let records: Vec<_> = rows
            .iter()
            .map(|row| {
                [
                    ("id", row.id.input()),
                    ("label", Input::Text(row.label)),
                    ("pad", Input::Int(row.pad)),
                ]
            })
            .collect();
        let items: Vec<_> = records.iter().map(|record| Input::Record(record)).collect();
        self.page
            .with_session(|session| session.step(&[Event::Set(SlotId(0), Input::List(&items))]))
            .unwrap();
    }

    fn show(&mut self) {
        self.page
            .with_session(|session| self.layout.show(session, &mut support::Labels, VIEWPORT))
            .unwrap();
    }

    fn rows(&self) -> Vec<(Value, u32)> {
        let session = self.page.session();
        let list = session
            .instances()
            .iter()
            .position(|instance| instance.kind == Kind::ForEach as u8)
            .expect("forEach instance");
        session
            .instances()
            .iter()
            .enumerate()
            .filter(|(_, instance)| instance.parent == Some(list as u32))
            .map(|(at, instance)| {
                (
                    instance.row_key.expect("keyed row"),
                    self.layout.element(at).unwrap(),
                )
            })
            .collect()
    }

    fn keyed_rows(&self, rows: &[Row], key_expr: &str, place: &str) -> Vec<(Key, u32)> {
        let observed = self.rows();
        assert_eq!(observed.len(), rows.len(), "{place}: observed key count");
        let values = self.page.session().values();
        let matches_key = |value: Value, expected: Key| match (value, expected) {
            (Value::Null, Key::Null) => true,
            (Value::Int(actual), Key::Int(expected)) => actual == expected,
            (Value::Double(actual), Key::Double(expected)) => actual.to_bits() == expected,
            (Value::String(actual), Key::Text(expected)) => {
                values.text(Value::String(actual)).unwrap() == expected
            }
            _ => false,
        };
        observed
            .into_iter()
            .zip(rows)
            .map(|((observed, element), expected)| {
                let matches = match key_expr {
                    "r.id" => matches_key(observed, expected.id),
                    "[r.id, 1]" => match observed {
                        Value::List(range) => {
                            let list = values.list(range).unwrap();
                            list.len() == 2
                                && matches_key(list[0], expected.id)
                                && list[1] == Value::Int(1)
                        }
                        _ => false,
                    },
                    _ => unreachable!(),
                };
                assert!(
                    matches,
                    "{place}: observed key {observed:?} does not match {expected:?}"
                );
                (expected.id, element)
            })
            .collect()
    }

    fn frames(&self) -> Vec<Frame> {
        let session = self.page.session();
        (0..session.instances().len())
            .map(|at| self.layout.layout.n(self.layout.element(at).unwrap()).frame)
            .collect()
    }
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % limit
    }
}

fn row(dice: &mut Dice, next: &mut i64) -> Row {
    let id = match dice.below(8) {
        0 => Key::Null,
        1 => Key::Text(["a", "b", "c"][dice.below(3)]),
        2 => Key::Double((0.5f64 + dice.below(4) as f64).to_bits()),
        _ => Key::Int((dice.below(6) + 1) as i64),
    };
    let labels = ["a", "bb", "ccc dd", ""];
    let result = Row {
        id,
        label: labels[dice.below(labels.len())],
        pad: (dice.below(3) * 4) as i64,
    };
    *next += 1;
    result
}

fn edit(rows: &mut Vec<Row>, dice: &mut Dice, next: &mut i64) {
    match dice.below(8) {
        0 => rows.insert(dice.below(rows.len() + 1), row(dice, next)),
        1 if !rows.is_empty() => {
            rows.remove(dice.below(rows.len()));
        }
        2 if rows.len() > 1 => {
            let from = dice.below(rows.len());
            let item = rows.remove(from);
            rows.insert(dice.below(rows.len() + 1), item);
        }
        3 => rows.reverse(),
        4 if !rows.is_empty() => {
            let at = dice.below(rows.len());
            rows[at].label = ["updated", "changed", ""][dice.below(3)];
            rows[at].pad = (dice.below(3) * 4) as i64;
        }
        5 => {
            let mut next_rows = Vec::new();
            for _ in 0..dice.below(4) {
                next_rows.push(row(dice, next));
            }
            rows.extend(next_rows);
        }
        6 if rows.len() > 2 => rows.truncate(rows.len() / 2),
        _ => {}
    }
}

fn assert_reuse(before: &[(Key, u32)], after: &[(Key, u32)], place: &str) {
    let mut taken = Vec::new();
    for (key, element) in after {
        if let Some((at, (_, old_element))) = before
            .iter()
            .enumerate()
            .find(|(at, (old_key, _))| old_key == key && !taken.contains(at))
        {
            assert_eq!(
                old_element, element,
                "{place}: {key:?} did not reuse first matching row"
            );
            taken.push(at);
        } else {
            assert!(
                before.iter().all(|(_, old_element)| old_element != element),
                "{place}: new key {key:?} reused a row whose key left"
            );
        }
    }
}

#[test]
fn keyed_rows_follow_random_edits_and_reuse_first_matching_rows() {
    let seeds = std::env::var("LIST_DIFF_FUZZ_SEEDS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(12);
    assert!(seeds > 0, "LIST_DIFF_FUZZ_SEEDS must be positive");
    for key in ["r.id", "[r.id, 1]"] {
        let data = fixture(key);
        for trust in [Trust::Untrusted, Trust::App] {
            for seed in 0..seeds {
                let mut view = View::open(&data, trust);
                let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1));
                let mut next = 0;
                let mut rows = vec![
                    Row {
                        id: Key::Int(1),
                        label: "a",
                        pad: 0,
                    },
                    Row {
                        id: Key::Int(1),
                        label: "b",
                        pad: 4,
                    },
                    Row {
                        id: Key::Text("a"),
                        label: "c",
                        pad: 8,
                    },
                    Row {
                        id: Key::Null,
                        label: "d",
                        pad: 0,
                    },
                ];
                view.set(&rows);
                view.show();
                let mut before = view.keyed_rows(
                    &rows,
                    key,
                    &format!("{key} {trust:?} seed {seed} initial rows"),
                );
                for step in 0..60 {
                    let place = format!("{key} {trust:?} seed {seed} step {step}");
                    edit(&mut rows, &mut dice, &mut next);
                    view.set(&rows);
                    view.show();
                    let after = view.keyed_rows(&rows, key, &place);
                    assert_reuse(&before, &after, &place);
                    before = after;
                    let mut fresh = View::open(&data, trust);
                    fresh.set(&rows);
                    fresh.show();
                    assert_eq!(
                        view.frames(),
                        fresh.frames(),
                        "{key} {trust:?} seed {seed} step {step}: frames differ from a fresh eager layout"
                    );
                }
            }
        }
    }
}
