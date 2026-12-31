use crate::page::*;
use loom_compiler::Value;
use loom_runtime::{environment::Environment, host::Kind, model::Trust};
use std::collections::HashMap;

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % bound as u64) as usize
    }
}

enum Step {
    Set(usize, i64),
    Add(usize, String),
    Await { name: String, argument: i64, added: Option<String>, fails: bool },
    If { slot: usize, over: i64, then: Vec<Step>, otherwise: Vec<Step> },
    For { items: Vec<i64>, name: String, body: Vec<Step> },
    Try { body: Vec<Step>, error: String, caught: Vec<Step> },
    LogSlot(usize),
    LogLocal(String),
}

struct Writer {
    random: Random,
    names: usize,
}

impl Writer {
    fn name(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }

    fn steps(&mut self, depth: usize, locals: &[String]) -> Vec<Step> {
        let mut live = locals.to_vec();
        let mut out = vec![];
        for _ in 0..1 + self.random.below(if depth == 0 { 4 } else { 3 }) {
            match self.random.below(if depth >= 2 { 4 } else { 7 }) {
                0 => out.push(Step::Set(self.random.below(3), self.random.below(20) as i64 - 5)),
                1 => {
                    let name = self.name("v");
                    let argument = self.random.below(10) as i64 + 1;
                    let added = (!live.is_empty()).then(|| live[self.random.below(live.len())].clone());
                    let fails = self.random.below(5) == 0;
                    out.push(Step::Await { name: name.clone(), argument, added, fails });
                    out.push(Step::Add(self.random.below(3), name.clone()));
                    live.push(name);
                }
                2 if !live.is_empty() => out.push(Step::LogLocal(live[live.len() - 1].clone())),
                2 | 3 => out.push(Step::LogSlot(self.random.below(3))),
                4 => {
                    let [then, otherwise] = [0, 1].map(|_| self.steps(depth + 1, &live));
                    out.push(Step::If { slot: self.random.below(3), over: self.random.below(15) as i64 - 5, then, otherwise });
                }
                5 => {
                    let items = (0..self.random.below(4)).map(|_| self.random.below(9) as i64 + 1).collect();
                    let name = self.name("it");
                    let inside: Vec<_> = live.iter().cloned().chain([name.clone()]).collect();
                    out.push(Step::For { items, body: self.steps(depth + 1, &inside), name });
                }
                _ => {
                    let error = self.name("e");
                    let body = self.steps(depth + 1, &live);
                    let caught = [Step::LogLocal(error.clone())].into_iter().chain(self.steps(depth + 1, &live)).collect();
                    out.push(Step::Try { body, error, caught });
                }
            }
        }
        out
    }
}

fn source(steps: &[Step]) -> String {
    let lines = steps.iter().map(|step| match step {
        Step::Set(slot, value) => format!("s{slot} = {value}\n"),
        Step::Add(slot, name) => format!("s{slot} += {name}\n"),
        Step::Await { name, argument, added, fails } => {
            let added = added.as_ref().map_or(String::new(), |name| format!(" + {name}"));
            format!("let {name} = await fuzz.op({argument}{added}, {fails})\n")
        }
        Step::If { slot, over, then, otherwise } => format!("if s{slot} > {over} {{\n{}}} else {{\n{}}}\n", source(then), source(otherwise)),
        Step::For { items, name, body } => format!("for {name} in {items:?} {{\n{}}}\n", source(body)),
        Step::Try { body, error, caught } => format!("try {{\n{}}} catch {error} {{\n{}}}\n", source(body), source(caught)),
        Step::LogSlot(slot) => format!("log.append(s{slot})\n"),
        Step::LogLocal(name) => format!("log.append({name})\n"),
    });
    lines.collect()
}

fn answer(argument: i64, fails: bool, number: i64) -> Result<Value, Value> {
    if fails { Err(format!("fail:{argument}:{number}").as_str().into()) } else { Ok((argument * 3 + number).into()) }
}

#[derive(Default)]
struct Expected {
    slots: [i64; 3],
    log: Vec<Value>,
    calls: i64,
}

impl Expected {
    fn run(&mut self, steps: &[Step], locals: &HashMap<String, Value>) -> Result<(), Value> {
        let mut locals = locals.clone();
        for step in steps {
            match step {
                Step::Set(slot, value) => self.slots[*slot] = *value,
                Step::Add(slot, name) => self.slots[*slot] += locals[name].as_int().unwrap_or(0),
                Step::Await { name, argument, added, fails } => {
                    let argument = argument + added.as_ref().and_then(|name| locals[name].as_int()).unwrap_or(0);
                    self.calls += 1;
                    locals.insert(name.clone(), answer(argument, *fails, self.calls - 1)?);
                }
                Step::If { slot, over, then, otherwise } => self.run(if self.slots[*slot] > *over { then } else { otherwise }, &locals)?,
                Step::For { items, name, body } => {
                    for &item in items {
                        let mut inside = locals.clone();
                        inside.insert(name.clone(), item.into());
                        self.run(body, &inside)?;
                    }
                }
                Step::Try { body, error, caught } => {
                    if let Err(message) = self.run(body, &locals) {
                        let mut inside = locals.clone();
                        inside.insert(error.clone(), message);
                        self.run(caught, &inside)?;
                    }
                }
                Step::LogSlot(slot) => self.log.push(self.slots[*slot].into()),
                Step::LogLocal(name) => self.log.push(locals[name].clone()),
            }
        }
        Ok(())
    }
}

#[test]
fn random_programs_with_awaits_match_a_plain_interpreter() {
    let libraries = declared(&[
        r#"{"name":"fuzz","summary":"","functions":[{"name":"op","parameters":["x","fail"],"kind":"async","access":"public","summary":""}]}"#,
    ]);
    let mut calls = 0;
    for seed in 1..=300u64 {
        let mut writer = Writer { random: Random(seed.wrapping_mul(0x517c_c1b7_2722_0a95)), names: 0 };
        let steps = writer.steps(0, &[]);
        let mut expected = Expected::default();
        if expected.run(&steps, &HashMap::new()).is_ok() {
            expected.log.push("end".into());
        }
        let source = format!(
            "import fuzz\nstate s0 = 0\nstate s1 = 0\nstate s2 = 0\nstate log = []\nstate finished = false\non run() {{\ntry {{\n{}log.append(\"end\")\n}} catch _err {{ }}\nfinished = true\n}}\nText(\"fuzz\")",
            source(&steps)
        );
        let document = compiled(&source, &libraries).unwrap_or_else(|message| panic!("{message}: {source}")).document;
        let bindings = [binding("fuzz.op", Kind::Async, Trust::Untrusted, [2, 2])];
        let used = usize::from(!document.functions.is_empty());
        let mut page = Page::open(&document, Trust::App, &[], &bindings[..used], Environment::default());
        page.handle("run", &[]);
        let mut number = 0;
        while page.waiting() > 0 {
            let call = page.call();
            page.answer(&call, answer(call.arguments[0].as_int().unwrap(), call.arguments[1] == true.into(), number));
            number += 1;
        }
        assert_eq!(page.value("finished"), true.into(), "{seed}: {source}");
        assert_eq!(number, expected.calls, "{seed}: {source}");
        assert_eq!(["s0", "s1", "s2"].map(|name| page.value(name)), expected.slots.map(Value::from), "{seed}: {source}");
        assert_eq!(page.value("log"), Value::list(expected.log), "{seed}: {source}");
        calls += number;
    }
    assert!(calls > 300);
}
