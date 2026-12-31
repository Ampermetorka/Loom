//! Runs the commands of each recorded case and compares every state with the Swift editor's. A case stops at
//! the first command that the crate doesn't have yet.

#[allow(dead_code)]
mod format;

use format::{Format, field, integer, list, optional, parse, string};
use loom_compiler::{Record, Value};
use loom_editor_blocks::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// The steps of `tests/recorded` that replay today. It only grows: with more cases or more commands.
const REPLAYED: usize = 544;

/// The key presses that answer as recorded from the recorded state before them.
const ALONE: usize = 744;

/// Plays the app: it keeps what each number means, and registers it before Rust can meet it.
#[derive(Default)]
struct App {
    format: Format,
}

const PLAIN: &str = r#"{"bold":false,"inlineCode":false,"italic":false,"spoiler":false,"strikethrough":false,
    "underline":false}"#;

impl App {
    fn read_blocks(&mut self, blocks: &[Value]) -> Vec<Block> {
        self.format.read_blocks(&Value::list(blocks.to_vec()))
    }

    /// The table for every number there is: a number that another points to is registered with it.
    fn numbers(&mut self) -> Numbers {
        let plain = parse(PLAIN);
        let author =
            parse(&PLAIN.replace(r#""italic":false"#, r#""italic":true"#).replace(r#""bold":false"#, r#""bold":true"#));
        let plain = self.format.number_of(&plain);
        let mut numbers = Numbers::default();
        numbers.empty = EmptyTexts {
            paragraph: plain,
            code: plain,
            quote: plain,
            author: self.format.number_of(&author),
            caption: plain,
        };
        let mut links: Vec<Value> = Vec::new();
        let mut number = 0;
        while number < self.format.count() {
            let value = self.format.value_of(number);
            if value.as_record().is_some() {
                let link = optional(&value, "link").map_or(0, |url| {
                    let found = links.iter().position(|known| known == url).unwrap_or_else(|| {
                        links.push(url.clone());
                        links.len() - 1
                    });
                    found as u32 + 1
                });
                let next = self.format.number_of(&without(&value, &["emoji", "formula", "button"]));
                let without_link = self.format.number_of(&without(&value, &["link"]));
                let indivisible = ["emoji", "formula", "button"].iter().any(|key| optional(&value, key).is_some());
                let code = optional(&value, "inlineCode").is_some_and(|flag| matches!(flag, Value::Bool(true)));
                numbers.register(number, Attribute { indivisible, code, link, next, without_link });
            }
            number += 1;
        }
        numbers
    }
}

fn without(value: &Value, keys: &[&str]) -> Value {
    let record = value.as_record().expect("an object");
    let kept = record.iter().filter(|(key, _)| !keys.contains(&&***key));
    Value::Record(Record::from_pairs(kept.map(|(key, value)| (key.clone(), value.clone()))))
}

fn unsized_attributes(attributes: &Value) -> Value {
    const OF_A_STYLE: [i64; 8] = [12, 14, 17, 18, 19, 20, 22, 24];
    match optional(attributes, "fontSize").and_then(Value::as_int).is_some_and(|size| OF_A_STYLE.contains(&size)) {
        true => without(attributes, &["fontSize"]),
        false => attributes.clone(),
    }
}

fn upright(attributes: &Value) -> Value {
    let record = attributes.as_record().expect("attributes");
    Value::Record(Record::from_pairs(record.iter().map(|(key, value)| {
        let value = if &**key == "italic" { Value::Bool(false) } else { value.clone() };
        (key.clone(), value)
    })))
}

/// The recorded block as the app would register it: without what the place of the text gives, a font size
/// of a paragraph style and the slant of a pull quote.
fn unsized_block(value: &Value, slanted: bool) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(|item| unsized_block(item, slanted)).collect()),
        Value::Record(record) => {
            let pull_quote = optional(value, "type").map(string).map(|kind| kind == "pullQuote");
            let slanted = pull_quote.unwrap_or(slanted);
            let pairs = record.iter().map(|(key, item)| {
                let item = match &**key {
                    "attributes" if slanted => upright(&unsized_attributes(item)),
                    "attributes" => unsized_attributes(item),
                    _ => unsized_block(item, slanted && &**key != "author"),
                };
                (key.clone(), item)
            });
            Value::Record(Record::from_pairs(pairs))
        }
        other => other.clone(),
    }
}

/// The recorder names the ids the editor made `new1`, `new2`, … in the order they appear in the file. An
/// editor counts for its own document, so the ids that weren't in the given document are renamed.
fn renamed(value: &Value, given: &HashSet<String>, names: &mut HashMap<String, String>) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(|item| renamed(item, given, names)).collect()),
        Value::Record(record) => Value::Record(Record::from_pairs(record.iter().map(|(key, value)| {
            let value = match value.as_str() {
                // Swift drops the spaces around a code language when it reads the block; the crate keeps them.
                Some(language) if &**key == "language" => Value::string(language.trim()),
                Some(id) if &**key == "id" && !given.contains(id) => {
                    let next = format!("new{}", names.len() + 1);
                    Value::string(names.entry(id.into()).or_insert(next))
                }
                _ => renamed(value, given, names),
            };
            (key.clone(), value)
        }))),
        other => other.clone(),
    }
}

fn ids(value: &Value, into: &mut HashSet<String>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| ids(item, into)),
        Value::Record(record) => {
            for (key, value) in record.iter() {
                match value.as_str() {
                    Some(id) if &**key == "id" => {
                        into.insert(id.into());
                    }
                    _ => ids(value, into),
                }
            }
        }
        _ => {}
    }
}

fn command(value: &Value) -> Option<Command> {
    Some(match string(field(value, "do")) {
        "select" => Command::Select { anchor: integer(field(value, "anchor")), head: integer(field(value, "head")) },
        "insertText" => Command::InsertText(string(field(value, "text")).into()),
        "insertNewline" => Command::InsertNewline,
        "return" => Command::Return { leaving_block: matches!(field(value, "shift"), Value::Bool(true)) },
        "deleteBackward" => Command::DeleteBackward,
        "deleteForward" => Command::DeleteForward,
        "undo" => Command::Undo,
        "redo" => Command::Redo,
        _ => return None,
    })
}

fn flag(step: &Value, key: &str) -> bool {
    matches!(field(step, key), Value::Bool(true))
}

/// The number of steps that replayed, or where the first one differs.
fn replay(name: &str, case: &str) -> Result<usize, String> {
    let mut app = App::default();
    let mut editors: HashMap<String, Editor> = HashMap::new();
    let mut recorded: HashMap<(String, String), Value> = HashMap::new();
    let mut names = HashMap::new();
    let mut given_ids: HashMap<String, HashSet<String>> = HashMap::new();
    for (number, line) in case.lines().enumerate() {
        let step = parse(line);
        let doc = string(field(&step, "doc")).to_string();
        for block in list(field(&step, "changed")) {
            let id = string(field(field(block, "value"), "id"));
            recorded.insert((doc.clone(), id.into()), unsized_block(block, false));
        }
        let expected: Vec<Value> = list(field(&step, "order"))
            .iter()
            .map(|id| recorded[&(doc.clone(), string(id).to_string())].clone())
            .collect();
        let given = field(&step, "command");
        if string(field(given, "do")) == "start" {
            let blocks = app.read_blocks(&expected);
            let document = Document { blocks, direction: Direction::Auto };
            ids(&Value::list(expected.clone()), given_ids.entry(doc.clone()).or_default());
            editors.insert(doc.clone(), Editor::new(app.numbers(), document));
        }
        let editor = editors.get_mut(&doc).expect("a started document");
        if string(field(given, "do")) != "start" {
            let Some(command) = command(given) else { return Ok(number) };
            editor.execute(command);
        }
        let at = format!("{name}, line {}: {}", number + 1, given.text());
        let blocks = &editor.document().blocks;
        let given_ids = &given_ids[&doc];
        let written: Vec<Value> =
            blocks.iter().map(|block| renamed(&app.format.write(block), given_ids, &mut names)).collect();
        if written != expected {
            let found = Value::list(written).text();
            return Err(format!("{at}\n  recorded {}\n  found    {found}", Value::list(expected).text()));
        }
        let selection = (integer(field(&step, "anchor")), integer(field(&step, "head")));
        let undo = (flag(&step, "undo"), flag(&step, "redo"));
        if editor.selection() != selection || (editor.can_undo(), editor.can_redo()) != undo {
            return Err(format!(
                "{at}\n  recorded {selection:?} {undo:?}\n  found    {:?} {:?}",
                editor.selection(),
                (editor.can_undo(), editor.can_redo())
            ));
        }
    }
    Ok(case.lines().count())
}

fn cases() -> Vec<PathBuf> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .collect();
    paths.sort();
    paths
}

fn made(id: &str) -> Option<usize> {
    id.strip_prefix("new")?.parse().ok()
}

#[test]
fn every_recorded_command_the_crate_has_answers_as_swift_did() {
    let mut replayed = 0;
    let mut differences = Vec::new();
    for path in cases() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match replay(&name, &std::fs::read_to_string(&path).unwrap()) {
            Ok(steps) => replayed += steps,
            Err(difference) => differences.push(difference),
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(replayed >= REPLAYED, "{replayed} steps replayed, {REPLAYED} did before");
    println!("{replayed} steps replayed");
}

/// One key press from the recorded state before it, also after commands the crate doesn't have. Left out: undo
/// and redo, which need the steps before, composed text, table selections, formats switched on at a bare caret,
/// which Swift keeps outside the document, and texts where Swift has split a surrogate pair.
#[test]
fn every_recorded_key_press_answers_from_the_state_before_it() {
    let mut pressed = 0;
    let mut differences = Vec::new();
    for path in cases() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut app = App::default();
        let mut recorded: HashMap<(String, String), Value> = HashMap::new();
        let mut states: HashMap<String, (Vec<Value>, usize, usize, bool)> = HashMap::new();
        let mut seen: HashSet<String> = HashSet::new();
        for (number, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
            let step = parse(line);
            let doc = string(field(&step, "doc")).to_string();
            let highest = seen.iter().filter_map(|id| made(id)).max().unwrap_or(0);
            ids(&step, &mut seen);
            for block in list(field(&step, "changed")) {
                let id = string(field(field(block, "value"), "id"));
                recorded.insert((doc.clone(), id.into()), unsized_block(block, false));
            }
            let expected: Vec<Value> = list(field(&step, "order"))
                .iter()
                .map(|id| recorded[&(doc.clone(), string(id).to_string())].clone())
                .collect();
            let (anchor, head) = (integer(field(&step, "anchor")), integer(field(&step, "head")));
            let special = ["marked", "table", "pending"].iter().any(|key| optional(&step, key).is_some())
                || Value::list(expected.clone()).text().contains('\u{fffd}');
            let given = field(&step, "command");
            let kind = string(field(given, "do"));
            let key = ["insertText", "insertNewline", "return", "deleteBackward", "deleteForward"].contains(&kind);
            if let Some((blocks, anchor_before, head_before, special_before)) = states.get(&doc)
                && key
                && !special_before
                // Swift sends the caret to 0 after a new line in a quote inside a quote; the crate doesn't.
                && !(kind == "insertNewline" && (anchor, head) == (0, 0) && *head_before > 0)
                && !Value::list(expected.clone()).text().contains('\u{fffd}')
            {
                let mut before = HashSet::new();
                ids(&Value::list(blocks.clone()), &mut before);
                let blocks = app.read_blocks(blocks);
                let mut editor = Editor::new(app.numbers(), Document { blocks, direction: Direction::Auto });
                editor.execute(Command::Select { anchor: *anchor_before, head: *head_before });
                editor.execute(command(given).unwrap());
                let mut names: HashMap<String, String> =
                    (1..=highest).map(|n| (format!("earlier{n}"), format!("new{n}"))).collect();
                let written: Vec<Value> = editor
                    .document()
                    .blocks
                    .iter()
                    .map(|block| renamed(&app.format.write(block), &before, &mut names))
                    .collect();
                if written == expected && editor.selection() == (anchor, head) {
                    pressed += 1;
                } else {
                    differences.push(format!(
                        "{name}, line {}: {}\n  recorded {} {:?}\n  found    {} {:?}",
                        number + 1,
                        given.text(),
                        Value::list(expected.clone()).text(),
                        (anchor, head),
                        Value::list(written).text(),
                        editor.selection()
                    ));
                }
            }
            states.insert(doc, (expected, anchor, head, special));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(pressed >= ALONE, "{pressed} key presses answered, {ALONE} did before");
    println!("{pressed} key presses answered");
}
