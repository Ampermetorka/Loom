//! The request that changes a screen: what it writes, what it refuses, and what an interrupted request leaves.

use loom_compiler::{
    Record, Value,
    changes::{edit::change, record::base64},
    json,
};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const KEY: [u8; 32] = [7; 32];
const BASE: &str = "Text(\"one\")\nText(\"two\")\nText(\"three\")\nText(\"four\")\nText(\"five\")\n";
/// The order in which a request writes its files.
const ORDER: [&str; 6] =
    ["home.loom", "home.loom.sig", "home.loom.record", "home.loom.record.sig", "home.loom.history", "home.loom.history.sig"];

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let name = format!("screen-edits-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let entries = fs::read_dir(&self.0).unwrap().flatten();
        entries.map(|e| (e.file_name().into_string().unwrap(), fs::read(e.path()).unwrap())).collect()
    }

    fn restore(&self, files: &BTreeMap<String, Vec<u8>>) {
        for name in self.files().keys() {
            fs::remove_file(self.0.join(name)).unwrap();
        }
        for (name, data) in files {
            fs::write(self.0.join(name), data).unwrap();
        }
    }

    /// A request as the app sends it; `more` replaces the usual fields.
    fn run(&self, op: &str, more: &[(&str, Value)]) -> Result<Record, String> {
        let mut fields = vec![
            ("folder", text(self.0.to_str().unwrap())),
            ("signed", Value::Bool(true)),
            ("key", text(&base64(&KEY))),
            ("now", Value::Double(1_700_000_000.25)),
            ("id", text("home")),
            ("noted", Value::Bool(true)),
            ("base", base("100")),
            ("base source", text(BASE)),
            ("exists", Value::Bool(true)),
            ("op", text(op)),
        ];
        fields.retain(|(name, _)| more.iter().all(|(other, _)| other != name));
        fields.extend(more.iter().cloned());
        change(&Record::from_pairs(fields.into_iter().map(|(name, value)| (name.into(), value))))
    }

    fn write(&self, source: &str) -> Record {
        self.run("write", &[("source", text(source))]).unwrap()
    }

    /// The first request of a step, then the one that finishes it.
    fn step(&self, op: &str, more: &[(&str, Value)]) -> Result<Record, String> {
        let first = self.run(op, more)?;
        let Some(checked) = first.get("checked") else { return Ok(first) };
        let finish = [("checked", checked.clone()), ("from", first.get("from").unwrap().clone())];
        self.run(op, &[more, &finish].concat())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(value: &str) -> Value {
    Value::string(value)
}

fn base(build: &str) -> Value {
    let fields = [("flavour", "app"), ("build", build), ("abi", "a"), ("screen", "")];
    let mut record = Record::from_pairs(fields.map(|(name, value)| (name.into(), text(value))));
    record.set("revision", Value::Int(3));
    Value::Record(record)
}

fn version(answer: &Record) -> i64 {
    match answer.get("cursor").and_then(Value::as_record).and_then(|cursor| cursor.get("version")) {
        Some(Value::Int(version)) => *version,
        other => panic!("no version: {other:?}"),
    }
}

#[test]
fn a_step_hands_the_text_back_and_writes_only_what_was_checked() {
    let folder = Folder::new();
    let (one, two) = (BASE.replace("one", "1"), BASE.replace("one", "2"));
    folder.write(&one);
    assert_eq!(version(&folder.write(&two)), 2);
    let before = folder.files();
    let first = folder.run("undo", &[]).unwrap();
    assert_eq!(first.get("candidate"), Some(&text(&one)));
    assert_eq!(folder.files(), before, "the first request writes nothing");
    let (checked, from) = (first.get("checked").unwrap().clone(), first.get("from").unwrap().clone());

    folder.write(&BASE.replace("one", "3"));
    let edited = folder.files();
    let finish = [("checked", checked), ("from", from)];
    let refused = folder.run("undo", &finish).unwrap_err();
    assert!(refused.contains("nothing was written"), "{refused}");
    assert_eq!(folder.files(), edited);

    folder.restore(&before);
    assert_eq!(version(&folder.run("undo", &finish).unwrap()), 1);
    assert_eq!(fs::read_to_string(folder.0.join("home.loom")).unwrap(), one);
    assert_eq!(version(&folder.step("goto", &[("count", Value::Int(0))]).unwrap()), 0);
    assert!(!folder.0.join("home.loom").exists());
    assert_eq!(version(&folder.step("redo", &[("count", Value::Int(2))]).unwrap()), 2);
}

#[test]
fn a_write_is_refused_when_the_screen_is_not_the_one_that_was_checked() {
    let folder = Folder::new();
    folder.write(&BASE.replace("one", "1"));
    let before = folder.files();
    let source = ("source", text("Text(1)"));
    let stale = [source.clone(), ("from", text("0"))];
    assert!(folder.run("write", &stale).unwrap_err().contains("nothing was written"));
    assert!(folder.run("write", &[source, ("checked", text("0"))]).is_err());
    assert_eq!(folder.files(), before);
}

/// Every state between two files of a write: the next request reads it and finishes its own work.
#[test]
fn an_interrupted_write_leaves_a_folder_that_still_works() {
    let folder = Folder::new();
    folder.write(&BASE.replace("one", "0"));
    folder.write(&BASE.replace("one", "1"));
    let old = folder.files();
    folder.write(&BASE.replace("one", "2"));
    let new = folder.files();
    for done in 0..=ORDER.len() {
        let mut state = old.clone();
        for name in &ORDER[..done] {
            state.insert((*name).into(), new[*name].clone());
        }
        folder.restore(&state);
        let report = folder.run("undo", &[]);
        match done {
            // Only one half of the history is new: its signature refuses it, as it does today.
            5 => assert!(report.unwrap_err().contains("signature check"), "{done}"),
            _ => assert!(report.is_ok(), "{done}: {report:?}"),
        }
        assert_eq!(folder.files(), state, "{done}: reading changes nothing");
        let written = folder.write(&BASE.replace("one", "again"));
        assert!(written.get("diff").is_some(), "{done}");
        assert_eq!(fs::read_to_string(folder.0.join("home.loom")).unwrap(), BASE.replace("one", "again"));
        assert!(folder.run("goto", &[("count", Value::Int(0))]).is_ok(), "{done}");
    }
}

#[test]
fn a_change_follows_an_update_in_two_requests() {
    let folder = Folder::new();
    folder.write(&BASE.replace("one", "uno"));
    let new = BASE.replace("five", "cinque");
    let update = [("base", base("101")), ("base source", text(&new))];
    let first = folder.run("follow", &update).unwrap();
    assert_eq!(first.get("candidate"), Some(&text(&new.replace("one", "uno"))));
    let finish = [("checked", first.get("checked").unwrap().clone()), ("from", first.get("from").unwrap().clone())];
    let failed = [&update[..], &finish, &[("problem", text("no state"))]].concat();
    assert_eq!(folder.run("follow", &failed).unwrap().get("outcome"), Some(&text("pending")));
    for op in ["requested", "failed", "waiting"] {
        folder.run(op, &[("reason", text("r")), ("base", base("101"))]).unwrap();
    }
    let done = [&update[..], &finish].concat();
    assert_eq!(folder.run("follow", &done).unwrap().get("outcome"), Some(&text("reapplied")));
    assert_eq!(folder.run("follow", &update).unwrap().get("outcome"), Some(&text("current")));
}

#[test]
fn the_key_appears_in_no_answer() {
    let folder = Folder::new();
    let secret = base64(&KEY);
    let hex: String = KEY.iter().map(|byte| format!("{byte:02x}")).collect();
    let none = [("key", Value::Null), ("source", text("Text(1)"))];
    assert_eq!(folder.run("write", &none).unwrap_err(), "no signing key");
    assert!(folder.files().is_empty());
    let answers = [
        folder.run("write", &[("source", text("Text(1)"))]),
        folder.run("undo", &[]),
        folder.run("goto", &[("count", Value::Int(9))]),
        folder.run("undo", &[("checked", text("0"))]),
        folder.run("nonsense", &[]),
    ];
    for answer in answers {
        let mut shown = answer.clone().err().unwrap_or_default();
        if let Ok(record) = answer {
            json::write_value(&Value::Record(record), &mut shown);
        }
        assert!(!shown.contains(&secret) && !shown.contains(&hex), "{shown}");
    }
}

/// A folder as the Swift code wrote it: two edits of a screen, components and a change that waits.
#[test]
fn a_folder_written_by_the_swift_code_still_moves() {
    let files = json::read(include_bytes!("fixtures/changed_screens.json"), 1 << 10, 4, true).unwrap();
    let folder = Folder::new();
    for (name, data) in files.as_record().unwrap().iter() {
        let data = loom_wire_bytes::decode_base64(data.as_str().unwrap().as_bytes()).unwrap();
        fs::write(folder.0.join(&**name), data).unwrap();
    }
    let key: Vec<u8> = (0..32).collect();
    let mut build = base("100").as_record().unwrap().clone();
    for (name, value) in [("flavour", "beta"), ("abi", &*"a".repeat(64)), ("screen", "s1")] {
        build.set(name, text(value));
    }
    let of_app = [("key", text(&base64(&key))), ("base", Value::Record(build)), ("id", text("home.main"))];
    let first = folder.run("undo", &of_app).unwrap();
    assert_eq!(first.get("version"), Some(&Value::Int(1)));
    assert_eq!(version(&folder.step("undo", &of_app).unwrap()), 1);
}
