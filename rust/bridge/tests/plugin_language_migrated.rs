#![forbid(unsafe_code)]

use loom_compiler::{
    CompileError, ModuleSource, Options, PropKey, Trust as CompileTrust, compile,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::{Answer, Environment, Fact, LibraryFact},
    host::{Binding, Effect, Kind, PureHost},
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
    values::{Error, Result as RuntimeResult, Values},
};

fn compile_with(
    source: &str,
    libraries: &Libraries,
    trust: CompileTrust,
    resolver: Option<&dyn Fn(&str, Option<&str>) -> std::result::Result<ModuleSource, String>>,
) -> std::result::Result<Vec<u8>, CompileError> {
    let options = Options {
        trust,
        prelude: None,
        libraries,
        resolver,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).map(|c| c.document.encoded().unwrap())
}

fn compile_user(source: &str) -> std::result::Result<Vec<u8>, CompileError> {
    compile_with(source, &Libraries::standard(), CompileTrust::User, None)
}

fn root_text(session: &Session<'_>) -> String {
    let props = session.instances()[0]
        .properties
        .slice(session.properties())
        .unwrap();
    let val = props
        .iter()
        .find(|p| p.key == PropKey::Text as u16)
        .unwrap()
        .value;
    session.values().text(val).unwrap()
}

#[test]
fn typed_json_date_optional_access_and_format_version() {
    let source = r#"
type Ticket { title: string, time: string, notes: string? }
state input = "{\"title\":\"A\",\"time\":\"2026-03-08T12:00:00Z\"}"
state title = ""
state range = []
state encoded = ""
on load() {
    let ticket = jsonDecode(input, Ticket)
    title = ticket?.title ?? "invalid"
    range = dateDayRange(dateParse(ticket?.time), "America/New_York") ?? []
    encoded = jsonEncode(ticket) ?? ""
}
on checkInvalid(s, deepJson, infVal) {
    title = str(dateParse(s) == nil) + "|" + str(jsonParse(deepJson) == nil) + "|" + str(jsonEncode(infVal) == nil)
}
Text(title)
"#;
    let bytes = compile_user(source).unwrap();
    assert_eq!(&bytes[4..6], &[8, 0]);

    let start_sec = 1772946000.0;
    let end_sec = start_sec + 23.0 * 3600.0;
    let start_rec = [("seconds", Input::Double(start_sec))];
    let end_rec = [("seconds", Input::Double(end_sec))];
    let day_list = [Input::Record(&start_rec), Input::Record(&end_rec)];
    let ts_rec = [("seconds", Input::Double(1772971200.0))];
    let fact_args = [Input::Record(&ts_rec), Input::Text("America/New_York")];
    let env = Environment::new(
        &[],
        &[Fact {
            opcode: 67,
            arguments: &fact_args,
            answer: Answer::Value(Input::List(&day_list)),
        }],
    )
    .unwrap();

    let mut session = Session::open_restricted_with_environment(
        &bytes,
        Trust::User,
        &[],
        &[],
        env,
    )
    .unwrap();
    session.step(&[Event::Handler("load", &[])]).unwrap();
    assert_eq!(session.values().text(session.state()[1]).unwrap(), "A");
    let Value::List(range_ref) = session.state()[2] else {
        panic!("expected range list");
    };
    let range_items = session.values().list(range_ref).unwrap();
    assert_eq!(range_items.len(), 2);
    let secs: Vec<f64> = range_items
        .iter()
        .map(|&item| {
            session
                .values()
                .double(session.values().lookup(item, "seconds").unwrap())
                .unwrap()
        })
        .collect();
    assert_eq!(secs.len(), 2);
    assert_eq!(secs[1] - secs[0], 23.0 * 3600.0);
    let encoded_str = session.values().text(session.state()[3]).unwrap();
    assert!(encoded_str.contains("\"title\":\"A\""));

    session
        .step(&[
            Event::Set(SlotId(0), Input::Text(r#"{"title": false, "time": ""}"#)),
            Event::Handler("load", &[]),
        ])
        .unwrap();
    assert_eq!(session.values().text(session.state()[1]).unwrap(), "invalid");

    let deep_json = format!("{}0{}", "[".repeat(25), "]".repeat(25));
    session
        .step(&[Event::Handler(
            "checkInvalid",
            &[
                Input::Text("2025-02-29T00:00:00Z"),
                Input::Text(&deep_json),
                Input::Double(f64::INFINITY),
            ],
        )])
        .unwrap();
    assert_eq!(
        session.values().text(session.state()[1]).unwrap(),
        "true|true|true"
    );
}

#[test]
fn closure_calls_shadow_functions_during_index_folding() {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"probe","summary":"Test","functions":[{"name":"identity","parameters":["value"],"kind":"pure","access":"public","summary":"Identity"}]}"#,
        )
        .unwrap(),
    );
    let source = r#"
import probe
state count = 4
func badge(n) = [n + 100]
func décorer(n, badge: fn) = badge(n)[0]
Text("\(décorer(count, x => [probe.identity(x * 2)])) \(badge(count)[0])")
"#;
    let bytes = compile_with(source, &libraries, CompileTrust::App, None).unwrap();

    struct IdentityHost;
    impl PureHost for IdentityHost {
        fn reply(
            &self,
            _name: &str,
            values: Values<'_>,
            args: &[Value],
        ) -> RuntimeResult<Option<Input<'_>>> {
            let first = args.first().copied().unwrap_or(Value::Null);
            Ok(Some(match first {
                Value::Int(n) => Input::Int(n),
                Value::Double(d) => Input::Double(d),
                Value::Null => Input::Null,
                other => panic!("unexpected arg: {:?}", values.text(other)),
            }))
        }
    }

    let host = IdentityHost;
    let binding = Binding {
        name: "probe.identity",
        kind: Kind::Pure,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    let mut session = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[binding],
        Environment::default().with_pure_host(&host),
    )
    .unwrap();
    assert_eq!(root_text(&session), "8 104");
    session
        .step(&[Event::Set(SlotId(0), Input::Int(7))])
        .unwrap();
    assert_eq!(root_text(&session), "14 107");

    let err = compile_user(
        "func apply(callback: fn) = callback(1, 2)\nText(apply(x => x))",
    )
    .unwrap_err();
    assert_eq!(err.message, "wrong number of closure arguments for callback");
}

#[test]
fn non_escaping_closure_generic_and_payload_matching() {
    let bytes = compile_user(
        r#"
enum Selection { none, item(string) }
func translate(value, transform: fn) = transform(value)
func identity<T>(x: T) -> T = x
state status = ""
state selection: Selection = Selection.item("Inbox")
on load() {
    let prefix = "New "
    let caption = x => prefix + identity(x)
    status = match(selection, Selection.item, label => translate(label, caption), "Nothing")
}
Text(status)
"#,
    )
    .unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    session.step(&[Event::Handler("load", &[])]).unwrap();
    assert_eq!(
        session.values().text(session.state()[0]).unwrap(),
        "New Inbox"
    );
    assert!(compile_user("func equal<T>(x: T, y: T) -> bool = x == y\nText(equal(1, \"x\"))").is_err());
    assert!(compile_user("state callback = x => x\nText(\"unused\")").is_err());
    assert!(
        compile_user("enum Choice { value(int) }\nstate c: Choice = Choice.value(\"a\")\nText(\"\")")
            .is_err()
    );
}

#[test]
fn await_groups_use_order_and_cancel_losing_work() {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"fake","summary":"Testing","functions":[{"name":"request","parameters":["id"],"kind":"async","access":"user","summary":"Testing"}]}"#,
        )
        .unwrap(),
    );
    let source = r#"
import fake
import time
state outcome = nil
on allCalls() { try { outcome = await all(fake.request(1), fake.request(2)) } catch err { outcome = err } }
on raceCalls() { try { outcome = await race(fake.request(1), fake.request(2)) } catch err { outcome = err } }
on stop() { time.cancelAwaits() }
Text(outcome)
"#;
    let bytes = compile_with(source, &libraries, CompileTrust::User, None).unwrap();
    let bindings = [
        Binding {
            name: "fake.request",
            kind: Kind::Async,
            access: Trust::User,
            min_arguments: 1,
            max_arguments: 1,
            replies: &[],
        },
        Binding {
            name: "time.cancelAwaits",
            kind: Kind::Action,
            access: Trust::User,
            min_arguments: 0,
            max_arguments: 0,
            replies: &[],
        },
    ];
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &bindings).unwrap();

    session.step(&[Event::Handler("allCalls", &[])]).unwrap();
    assert_eq!(session.pending_awaits().len(), 1);
    assert_eq!(session.effects().len(), 2);
    let req1 = match session.effects()[0] {
        Effect::Await { request, .. } => request,
        ref other => panic!("expected await, got {other:?}"),
    };
    session
        .step(&[
            Event::Reply {
                request: req1,
                branch: 1,
                answer: Ok(Input::Int(2)),
            },
            Event::Reply {
                request: req1,
                branch: 0,
                answer: Ok(Input::Int(1)),
            },
        ])
        .unwrap();
    let Value::List(out_list) = session.state()[0] else {
        panic!("expected list outcome");
    };
    assert_eq!(
        session.values().list(out_list).unwrap(),
        &[Value::Int(1), Value::Int(2)]
    );

    session.step(&[Event::Handler("raceCalls", &[])]).unwrap();
    assert_eq!(session.effects().len(), 2);
    let req2 = match session.effects()[0] {
        Effect::Await { request, .. } => request,
        ref other => panic!("expected await, got {other:?}"),
    };
    session
        .step(&[Event::Reply {
            request: req2,
            branch: 1,
            answer: Err(Input::Text("network")),
        }])
        .unwrap();
    assert_eq!(session.values().text(session.state()[0]).unwrap(), "network");
    let cancel_count = session
        .effects()
        .iter()
        .filter(|e| matches!(e, Effect::CancelAwait { .. }))
        .count();
    assert_eq!(cancel_count, 1);

    session.step(&[Event::Handler("allCalls", &[])]).unwrap();
    assert_eq!(session.pending_awaits().len(), 1);
    assert_eq!(session.effects().len(), 2);
    session.step(&[Event::Handler("stop", &[])]).unwrap();
    session.cancel_awaits();
    assert_eq!(session.pending_awaits().len(), 0);

    let mut denied = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    denied.step(&[Event::Handler("allCalls", &[])]).unwrap();
    assert_eq!(denied.values().text(denied.state()[0]).unwrap(), "denied");
    assert_eq!(denied.pending_awaits().len(), 0);
}

#[test]
fn restricted_action_stops_at_budget() {
    let bytes = compile_user(
        r#"
state finished = false
state count = 0
on work() {
    for i in range(100000) { count += 1 }
    finished = true
}
on next() { finished = true }
Text(count)
"#,
    )
    .unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let err = session.step(&[Event::Handler("work", &[])]).unwrap_err();
    assert!(
        matches!(err, Error::Limit("instruction limit" | "action work" | "action instruction limit")),
        "{err:?}"
    );
    assert_eq!(session.state()[0], Value::Bool(false));
    session.step(&[Event::Handler("next", &[])]).unwrap();
    assert_eq!(session.state()[0], Value::Bool(true));
}

#[test]
fn typed_view_local_and_action_local_bindings() {
    let bytes = compile_user(
        r#"
type Item { id: string, count: int }
state items: [Item] = [["id": "a", "count": 2], ["id": "b", "count": 5]]
state total: int = 0
on compute() {
    let first: Item = items[0]
    total = first.count
}
VStack {
    let filtered: [Item] = filter(items, x => x.count > 1)
    Text(str(filtered.count))
}
"#,
    )
    .unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    session.step(&[Event::Handler("compute", &[])]).unwrap();
    assert_eq!(session.state()[1], Value::Int(2));
    assert!(
        compile_user(
            r#"
type Item { id: string }
VStack {
    let bad: [Item] = 42
    Text(str(bad))
}
"#
        )
        .is_err()
    );
}

#[test]
fn function_calls_with_and_without_enum_declarations() {
    let source = r#"
import shared from "./shared.loom"
state count = 3
func label(n) = str(shared.twice(n))
Text(label(count))
"#;
    let shared = "func twice(n) = n * 2";
    for extra in ["", "enum Status { idle, busy }"] {
        let module_text = format!("{shared}\n{extra}");
        let resolver = |_: &str, _: Option<&str>| {
            Ok(ModuleSource {
                id: "shared.loom".to_owned(),
                text: module_text.clone(),
            })
        };
        let bytes = compile_with(
            source,
            &Libraries::standard(),
            CompileTrust::User,
            Some(&resolver),
        )
        .unwrap();
        let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
        assert_eq!(root_text(&session), "6");
        session
            .step(&[Event::Set(SlotId(0), Input::Int(4))])
            .unwrap();
        assert_eq!(root_text(&session), "8");
    }

    let typed = r#"
import shared from "./shared.loom"
state choice = "busy"
Text(shared.Status.from(choice))
"#;
    let resolver = |_: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: "shared.loom".to_owned(),
            text: "enum Status { idle, busy }".to_owned(),
        })
    };
    let bytes = compile_with(
        typed,
        &Libraries::standard(),
        CompileTrust::User,
        Some(&resolver),
    )
    .unwrap();
    let session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    assert_eq!(root_text(&session), "busy");
}

#[test]
fn module_export_type_enum_all_cases_from_and_record_spread() {
    let models = r#"
export enum Filter { all, active, done }
export type Task { id: string, title: string, done: bool }
export func markDone(task: Task) -> Task {
    let updated: Task = { ...task, done: true }
    return updated
}
export func totalScore(base: int, bonus: int) -> int {
    let doubled = base * 2
    let sum = doubled + bonus
    return sum
}
"#;
    let main = r#"
import "./models.loom"
state active: Filter = Filter.all
state task: Task = ["id": "t1", "title": "Ship", "done": false]
state cases = Filter.allCases
state parsed: Filter? = nil
state invalid: Filter? = nil
state score = 0
on run() {
    task = markDone(task)
    parsed = Filter.from("done")
    invalid = Filter.from("bogus")
    score = totalScore(4, 3)
    active = Filter.done
}
VStack {
    for c in Filter.allCases key c {
        Text(c)
    }
}
"#;
    let resolver = |path: &str, _: Option<&str>| {
        if path == "./models.loom" {
            Ok(ModuleSource {
                id: "models.loom".to_owned(),
                text: models.to_owned(),
            })
        } else {
            Err("missing".to_owned())
        }
    };
    let bytes = compile_with(
        main,
        &Libraries::standard(),
        CompileTrust::User,
        Some(&resolver),
    )
    .unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let Value::List(cases_range) = session.state()[2] else {
        panic!("expected cases list");
    };
    let cases: Vec<String> = session
        .values()
        .list(cases_range)
        .unwrap()
        .iter()
        .map(|&v| session.values().text(v).unwrap())
        .collect();
    assert_eq!(cases, vec!["all", "active", "done"]);

    session.step(&[Event::Handler("run", &[])]).unwrap();
    let task_val = session.state()[1];
    assert_eq!(
        session
            .values()
            .text(session.values().lookup(task_val, "id").unwrap())
            .unwrap(),
        "t1"
    );
    assert_eq!(
        session
            .values()
            .text(session.values().lookup(task_val, "title").unwrap())
            .unwrap(),
        "Ship"
    );
    assert_eq!(
        session.values().lookup(task_val, "done").unwrap(),
        Value::Bool(true)
    );
    assert_eq!(session.values().text(session.state()[3]).unwrap(), "done");
    assert_eq!(session.state()[4], Value::Null);
    assert_eq!(session.state()[5], Value::Int(11));
    assert_eq!(session.values().text(session.state()[0]).unwrap(), "done");
}

#[test]
fn stdlib_regex_extract_find_all_parse_numbers_and_time_parts() {
    let source = r#"
import time
state url = ""
state vars = []
state parsedInt: int? = nil
state parsedDouble: double? = nil
state badInt: int? = nil
state badDouble: double? = nil
state tz = 0
state utcParts: record? = nil
state localParts: record? = nil
on run() {
    url = regexExtract("See https://example.com/loom/42 right now", "https?://[^ ]+") ?? ""
    vars = regexFindAll("Hi {{name}}, welcome to {{chat}} on {{date}}", "\\{\\{([a-z]+)\\}\\}", 8, 1)
    parsedInt = parseInt("  -12850 ")
    parsedDouble = parseDouble(" 19.75 ")
    badInt = parseInt("12abc")
    badDouble = parseDouble("NaN")
    tz = time.tzOffset(1795256400)
    utcParts = time.dateParts(1795256400, true)
    localParts = time.dateParts(1795256400)
}
Text(url)
"#;
    let bytes = compile_user(source).unwrap();

    let tz_args = [Input::Int(1795256400)];
    let tz_facts = [Input::Int(3600)];
    let utc_args = [Input::Int(1795256400), Input::Bool(true)];
    let env = Environment::default()
        .with_library_facts(&[
            LibraryFact {
                name: "time.tzOffset",
                arguments: &tz_args,
                facts: &tz_facts,
            },
            LibraryFact {
                name: "time.dateParts",
                arguments: &utc_args,
                facts: &[],
            },
            LibraryFact {
                name: "time.dateParts",
                arguments: &tz_args,
                facts: &tz_facts,
            },
        ])
        .unwrap();
    let mut session = Session::open_restricted_with_environment(
        &bytes,
        Trust::User,
        &[],
        &[],
        env,
    )
    .unwrap();
    session.step(&[Event::Handler("run", &[])]).unwrap();
    assert_eq!(
        session.values().text(session.state()[0]).unwrap(),
        "https://example.com/loom/42"
    );
    let Value::List(vars_ref) = session.state()[1] else {
        panic!("expected vars list");
    };
    let vars: Vec<String> = session
        .values()
        .list(vars_ref)
        .unwrap()
        .iter()
        .map(|&v| session.values().text(v).unwrap())
        .collect();
    assert_eq!(vars, vec!["name", "chat", "date"]);
    assert_eq!(session.state()[2], Value::Int(-12850));
    assert_eq!(session.state()[3], Value::Double(19.75));
    assert_eq!(session.state()[4], Value::Null);
    assert_eq!(session.state()[5], Value::Null);
    assert_eq!(session.state()[6], Value::Int(3600));

    let utc = session.state()[7];
    assert_eq!(session.values().lookup(utc, "year").unwrap(), Value::Int(2026));
    assert_eq!(session.values().lookup(utc, "month").unwrap(), Value::Int(11));
    assert_eq!(session.values().lookup(utc, "day").unwrap(), Value::Int(21));
    assert_eq!(session.values().lookup(utc, "tzOffset").unwrap(), Value::Int(0));

    let local = session.state()[8];
    assert_ne!(session.values().lookup(local, "hour").unwrap(), Value::Null);
}

#[test]
fn scoped_messages_and_journal() {
    let source = r#"
import events
import journal
state received = ""
on send() { events.send("selected", "one"); journal.print("sent") }
on message(topic, payload) { received = payload }
Text(received)
"#;
    let bytes = compile_user(source).unwrap();
    let scope = loom_runtime::DocumentScope::new();
    let other = loom_runtime::DocumentScope::new();
    let mut first = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let mut second = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let mut outside = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    assert!(scope.attach(&mut first));
    assert!(scope.attach(&mut second));
    assert!(other.attach(&mut outside));
    assert!(!other.attach(&mut second));
    first.step(&[Event::Handler("send", &[])]).unwrap();
    assert_eq!(
        scope
            .flush_sessions(&mut [&mut first, &mut second, &mut outside])
            .unwrap(),
        1
    );
    assert_eq!(second.values().text(second.state()[0]).unwrap(), "one");
    assert_eq!(outside.values().text(outside.state()[0]).unwrap(), "");
    assert_eq!(scope.entries(), vec!["sent"]);
    assert!(other.entries().is_empty());
}

#[test]
fn shortened_journal_entry_keeps_whole_characters() {
    let source = r#"
import journal
on log(value) { journal.print(value) }
Text("")
"#;
    let bytes = compile_user(source).unwrap();
    let scope = loom_runtime::DocumentScope::new();
    let mut session = Session::open_restricted_with_environment(
        &bytes,
        Trust::User,
        &[],
        &[],
        Environment::default().with_document_scope(scope.clone()),
    )
    .unwrap();
    let input = "\u{20AC}".repeat(700);
    session
        .step(&[Event::Handler("log", &[Input::Text(&input)])])
        .unwrap();
    assert_eq!(scope.entries(), vec!["\u{20AC}".repeat(682)]);
}

