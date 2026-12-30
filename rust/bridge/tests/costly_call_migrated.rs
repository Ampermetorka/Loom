#![forbid(unsafe_code)]

use loom_compiler::{
    Builtin, Options, PropKey, Trust as CompileTrust, compile,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::{Answer, Environment, FactHost, Query},
    host::{Binding, Kind, PureHost},
    layout::tree::Kind as LayoutKind,
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
    values::{Result as RuntimeResult, Values},
};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

const SOURCE: &str = r#"
state out = ""
state open = false
func line(i, w) = "M0 0 " + join(map(range(w), k => str(k * i) + " " + str(k % 7)), " ")
func kind(x, w) = str(x) + ":" + join(map(range(w), k => str(k) + str(x)), ",")
func short(i) = "M" + str(i) + " and some more text"
on draw(i, w) { out = line(i, w) }
on again(i, w) { out = line(i, w) }
on show(x) { out = kind(x, 1500) }
on brief(i) { out = short(i) }
on choose(x) { out = open ? "closed for the moment" : kind(x, 1500) }
on toggle() { open = !open }
VStack { Text("lines") }
"#;

fn compile_doc(source: &str, libraries: Option<&Libraries>) -> Vec<u8> {
    let default = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: libraries.unwrap_or(&default),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

fn call_text(session: &mut Session<'_>, handler: &str, arguments: &[Input<'_>]) -> String {
    session
        .step(&[
            Event::Set(SlotId(0), Input::Null),
            Event::Handler(handler, arguments),
        ])
        .unwrap();
    let Value::String(id) = session.state()[0] else {
        panic!("expected string out, got {:?}", session.state()[0]);
    };
    session.values().string(id).unwrap().to_owned()
}

fn expected_line(i: i64, w: i64) -> String {
    let body = (0..w)
        .map(|k| format!("{} {}", k * i, k % 7))
        .collect::<Vec<_>>()
        .join(" ");
    format!("M0 0 {body}")
}

fn all_texts(session: &Session<'_>) -> Vec<String> {
    session
        .instances()
        .iter()
        .filter(|inst| inst.kind == LayoutKind::Text as u8)
        .map(|inst| {
            inst.properties
                .slice(session.properties())
                .unwrap()
                .iter()
                .rev()
                .find(|p| p.key == PropKey::Text as u16 && p.action.is_none())
                .map(|p| session.values().text(p.value).unwrap())
                .unwrap_or_default()
        })
        .collect()
}

struct LocaleHost {
    separator: Mutex<char>,
}

impl LocaleHost {
    fn new(sep: char) -> Self {
        Self {
            separator: Mutex::new(sep),
        }
    }

    fn set_separator(&self, sep: char) {
        *self.separator.lock().unwrap() = sep;
    }

    fn format_grouped(n: i64, sep: char) -> String {
        let neg = n < 0;
        let digits: Vec<char> = n.unsigned_abs().to_string().chars().collect();
        let mut out = String::new();
        if neg {
            out.push('-');
        }
        for (idx, &ch) in digits.iter().enumerate() {
            let rem = digits.len() - idx;
            if idx > 0 && rem % 3 == 0 {
                out.push(sep);
            }
            out.push(ch);
        }
        out
    }
}

impl FactHost for LocaleHost {
    fn resolve(
        &self,
        values: Values<'_>,
        queries: &[Query<'_>],
    ) -> RuntimeResult<Vec<Answer<'_>>> {
        let sep = *self.separator.lock().unwrap();
        let mut out = Vec::with_capacity(queries.len());
        for q in queries {
            match q.opcode {
                55 => {
                    let n = q
                        .arguments
                        .first()
                        .and_then(|&v| values.integer(v))
                        .unwrap_or(0);
                    let formatted: &'static str =
                        Box::leak(Self::format_grouped(n, sep).into_boxed_str());
                    out.push(Answer::Value(Input::Text(formatted)));
                }
                _ => out.push(Answer::Value(Input::Null)),
            }
        }
        Ok(out)
    }
}

#[test]
fn arguments_that_print_differently_stay_apart() {
    let bytes = compile_doc(SOURCE, None);
    let one_list = [Input::Int(1)];
    let values = [
        Input::Int(1),
        Input::Double(1.0),
        Input::Bool(true),
        Input::Int(0),
        Input::Double(0.0),
        Input::Double(-0.0),
        Input::Bool(false),
        Input::Null,
        Input::Double(f64::NAN),
        Input::Double(f64::INFINITY),
        Input::Int(i64::MAX),
        Input::Double(0.1),
        Input::Text("1"),
        Input::Text("é"),
        Input::Text("e\u{301}"),
        Input::List(&one_list),
    ];
    let expected: Vec<String> = values
        .iter()
        .map(|&v| {
            let mut plain =
                Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
            call_text(&mut plain, "show", &[v])
        })
        .collect();

    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    for _ in 0..3 {
        for (value, exp) in values.iter().zip(&expected) {
            let actual = call_text(&mut session, "show", &[*value]);
            assert_eq!(actual.as_bytes(), exp.as_bytes());
        }
    }
}

#[test]
fn another_branch_is_not_taken_for_the_call() {
    let bytes = compile_doc(SOURCE, None);
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let shown = call_text(&mut session, "choose", &[Input::Int(2)]);
    for _ in 0..3 {
        session.step(&[Event::Handler("toggle", &[])]).unwrap();
        assert_eq!(
            call_text(&mut session, "choose", &[Input::Int(2)]),
            "closed for the moment"
        );
        session.step(&[Event::Handler("toggle", &[])]).unwrap();
        assert_eq!(call_text(&mut session, "choose", &[Input::Int(2)]), shown);
    }
}

#[test]
fn a_changed_language_locale_and_state_reach_the_text() {
    let source = r#"
state out = ""
state n = 1
func named(i) = join(map(range(1500), k => l10n("Word") + str(k * i)), " ")
func counted(i) = join(map(range(1500), k => formatNumber(k * i + 1000)), " ")
func stated(i) = join(map(range(1500), k => str(k * i + n)), " ")
on name(i) { out = named(i) }
on number(i) { out = counted(i) }
on state(i) { out = stated(i) }
on next() { n = n + 1 }
VStack { Text("words") }
"#;
    let bytes = compile_doc(source, None);
    let locale_host = LocaleHost::new(',');
    fn make_env<'a>(word: &'static str, host: &'a LocaleHost) -> Environment<'a> {
        Environment::default()
            .with_translation_lookup(move |_| Some(word.to_owned()))
            .with_fact_host(&[55], host)
    }
    let mut session = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[],
        make_env("one", &locale_host),
    )
    .unwrap();
    for (word, sep) in [("one", ','), ("two", '.'), ("one", ',')] {
        locale_host.set_separator(sep);
        session
            .refresh_environment(make_env(word, &locale_host))
            .unwrap();
        for _ in 0..2 {
            assert!(
                call_text(&mut session, "name", &[Input::Int(2)])
                    .starts_with(&format!("{word}0 {word}2 "))
            );
            assert!(
                call_text(&mut session, "number", &[Input::Int(2)])
                    .starts_with(&format!("1{sep}000 1{sep}002 "))
            );
        }
    }
    for n in 1..=3 {
        assert!(
            call_text(&mut session, "state", &[Input::Int(2)])
                .starts_with(&format!("{n} {} ", n + 2))
        );
        session.step(&[Event::Handler("next", &[])]).unwrap();
    }
}

#[test]
fn host_functions_and_seeds_run_for_every_call() {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"names","summary":"Names.","functions":[{"name":"of","parameters":["index"],"kind":"pure","access":"public","summary":"Name."}]}"#,
        )
        .unwrap(),
    );
    let source = r#"
import names
state out = ""
func inside(i) = join(map(range(1500), k => names.of(k) + str(k * i)), " ")
func plain(x, w) = join(map(range(w), k => str(x) + str(k)), " ")
func seeded(i) = join(map(range(1500), k => str(random(k, 9))), " ") + str(i)
on host(i) { out = inside(i) }
on argument(i) { out = plain(names.of(i), 1500) }
on seed(i) { out = seeded(i) }
VStack { Text("names") }
"#;
    let bytes = compile_doc(source, Some(&libraries));

    struct NameHost {
        asked: AtomicUsize,
        answer: Mutex<&'static str>,
    }
    impl PureHost for NameHost {
        fn reply(
            &self,
            _name: &str,
            _values: Values<'_>,
            _args: &[Value],
        ) -> RuntimeResult<Option<Input<'_>>> {
            self.asked.fetch_add(1, Ordering::Relaxed);
            Ok(Some(Input::Text(*self.answer.lock().unwrap())))
        }
    }

    let host = NameHost {
        asked: AtomicUsize::new(0),
        answer: Mutex::new("a"),
    };
    let binding = Binding {
        name: "names.of",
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
    for name in ["a", "b"] {
        *host.answer.lock().unwrap() = name;
        host.asked.store(0, Ordering::Relaxed);
        assert!(
            call_text(&mut session, "host", &[Input::Int(2)])
                .starts_with(&format!("{name}0 {name}2 "))
        );
        assert!(host.asked.load(Ordering::Relaxed) >= 1500);
        for call in 1..=3 {
            host.asked.store(0, Ordering::Relaxed);
            assert!(
                call_text(&mut session, "argument", &[Input::Int(2)])
                    .starts_with(&format!("{name}0 {name}1 "))
            );
            assert_eq!(host.asked.load(Ordering::Relaxed), 1, "call {call}");
        }
    }
    for _ in 0..3 {
        let seeded = call_text(&mut session, "seed", &[Input::Int(2)]);
        assert!(seeded.ends_with('2'));
        assert_eq!(seeded.split(' ').count(), 1500);
    }
}

#[test]
fn views_with_other_languages_and_host_functions_keep_their_own_texts() {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"names","summary":"Names.","functions":[{"name":"of","parameters":["index"],"kind":"pure","access":"public","summary":"Name."},{"name":"step","parameters":["index"],"kind":"pure","access":"public","summary":"Step."}]}"#,
        )
        .unwrap(),
    );
    let source = r#"
import names
state out = ""
state scale = 1
func line(i, w) = join(map(range(w), k => str(k * i)), " ")
func named(i) = join(map(range(1500), k => l10n("Word") + str(k * i)), " ")
func counted(i) = join(map(range(1500), k => formatNumber(k * i + 1000)), " ")
func inside(i) = join(map(range(1500), k => names.of(k) + str(k * i)), " ")
on name(i) { out = named(i) }
on number(i) { out = counted(i) }
on host(i) { out = inside(i) }
on argument(i) { out = line(names.step(i), 1500) }
on word() { out = line(count(l10n("Word")) + (l10n("Word") == "two" ? 4 : 0), 1500) }
on slot() { out = line(scale, 1500) }
VStack { Text("views") }
"#;
    let bytes = compile_doc(source, Some(&libraries));

    struct ViewHost {
        name: &'static str,
        step: i64,
    }
    impl PureHost for ViewHost {
        fn reply(
            &self,
            name: &str,
            _values: Values<'_>,
            _args: &[Value],
        ) -> RuntimeResult<Option<Input<'_>>> {
            Ok(Some(match name {
                "names.of" => Input::Text(self.name),
                "names.step" => Input::Int(self.step),
                _ => Input::Null,
            }))
        }
    }

    let bindings = [
        Binding {
            name: "names.of",
            kind: Kind::Pure,
            access: Trust::Untrusted,
            min_arguments: 1,
            max_arguments: 1,
            replies: &[],
        },
        Binding {
            name: "names.step",
            kind: Kind::Pure,
            access: Trust::Untrusted,
            min_arguments: 1,
            max_arguments: 1,
            replies: &[],
        },
    ];
    let host_a = ViewHost { name: "a", step: 3 };
    let host_b = ViewHost { name: "b", step: 5 };
    let loc_a = LocaleHost::new(',');
    let loc_b = LocaleHost::new('.');
    let mut view_a = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(1), Input::Int(2))],
        &bindings,
        Environment::default()
            .with_translation_lookup(|_| Some("one".to_owned()))
            .with_fact_host(&[55], &loc_a)
            .with_pure_host(&host_a),
    )
    .unwrap();
    let mut view_b = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(1), Input::Int(6))],
        &bindings,
        Environment::default()
            .with_translation_lookup(|_| Some("two".to_owned()))
            .with_fact_host(&[55], &loc_b)
            .with_pure_host(&host_b),
    )
    .unwrap();

    let expected_a: [(&str, &[Input<'_>], &str); 6] = [
        ("name", &[Input::Int(2)], "one0 one2 "),
        ("number", &[Input::Int(2)], "1,000 1,002 "),
        ("host", &[Input::Int(2)], "a0 a2 "),
        ("argument", &[Input::Int(2)], "0 3 6 "),
        ("word", &[], "0 3 6 "),
        ("slot", &[], "0 2 4 "),
    ];
    let expected_b: [(&str, &[Input<'_>], &str); 6] = [
        ("name", &[Input::Int(2)], "two0 two2 "),
        ("number", &[Input::Int(2)], "1.000 1.002 "),
        ("host", &[Input::Int(2)], "b0 b2 "),
        ("argument", &[Input::Int(2)], "0 5 10 "),
        ("word", &[], "0 7 14 "),
        ("slot", &[], "0 6 12 "),
    ];
    for _ in 0..3 {
        for &(handler, args, start) in &expected_a {
            let shown = call_text(&mut view_a, handler, args);
            assert!(shown.starts_with(start), "a {handler}: {shown}");
        }
        for &(handler, args, start) in &expected_b {
            let shown = call_text(&mut view_b, handler, args);
            assert!(shown.starts_with(start), "b {handler}: {shown}");
        }
    }
}

#[test]
fn limits_errors_and_statistics_are_the_same_with_and_without_kept_calls() {
    let source = r#"
state out = ""
state seed = 1
state rounds = 0
func line(i, w) = "M0 0 " + join(map(range(w), k => str(k * i) + " " + str(k % 7)), " ")
func endless(i) = join(map(range(3000), k => join(map(range(3000), j => str(j * k * i)), "")), "")
on draw(i) { out = line(i, 1500); seed = i }
on many(n) { for x in range(n) { out = line(x % 3 + 1, 1500); rounds = rounds + 1 } }
on fail(i) { out = endless(i) }
VStack { Text(line(seed, 1500)); for i in range(4) { Text(line(i + seed % 2, 1500)) } }
"#;
    let bytes = compile_doc(source, None);
    let run = |clear_each_round: bool| -> Vec<String> {
        let mut session =
            Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let mut seen = Vec::new();
        for round in 0..20i64 {
            if clear_each_round {
                session.refresh_environment(Environment::default()).unwrap();
            }
            session
                .step(&[Event::Handler("draw", &[Input::Int(round % 3 + 1)])])
                .unwrap();
            let mut fail_err = String::from("-");
            if round % 10 == 0 {
                let many_res = session.step(&[Event::Handler("many", &[Input::Int(20)])]);
                let fail_res = session.step(&[Event::Handler("fail", &[Input::Int(round)])]);
                fail_err = format!("{:?}|{:?}", many_res.err(), fail_res.err());
            }
            let out = session.values().text(session.state()[0]).unwrap();
            let rounds = session.values().text(session.state()[2]).unwrap();
            seen.push(format!(
                "{} {} {fail_err} {rounds} {}",
                session.instances().len(),
                all_texts(&session).len(),
                out.len()
            ));
        }
        seen
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn builtins_with_another_answer_in_another_environment_are_known() {
    let env_dependent = [
        Builtin::L10n,
        Builtin::L10nPlural,
        Builtin::Plural,
        Builtin::Random,
        Builtin::FormatNumber,
        Builtin::FormatCurrency,
        Builtin::FormatDate,
        Builtin::RelativeDate,
        Builtin::FormatFileSize,
        Builtin::FormatDuration,
        Builtin::DateFormat,
        Builtin::DateDayRange,
        Builtin::DateParts,
        Builtin::ShortTime,
        Builtin::Uses12HourClock,
        Builtin::DatePattern,
        Builtin::FormatPercent,
        Builtin::CurrencyName,
        Builtin::FormatUnits,
    ];
    let exprs = [
        "count([1, 2, 3])",
        "str(1234.5)",
        "upper(\"Word\")",
        "lower(\"Word\")",
        "min(3, 5)",
        "max(3, 5)",
        "abs(-3)",
        "round(1234.5)",
        "floor(1234.5)",
        "ceil(1234.5)",
        "fixed(1234.5, 2)",
        "clamp(3, 0, 2)",
        "contains(\"Word\", \"or\")",
        "join([\"b\", \"a\"], \",\")",
        "range(3)",
        "first([\"b\", \"a\"])",
        "last([\"b\", \"a\"])",
        "sum([1, 2, 3])",
        "sort([\"b\", \"a\"])",
        "reverse([\"b\", \"a\"])",
        "slice([\"b\", \"a\"], 0, 1)",
        "trim(\" Word \")",
        "isEmpty(\"\")",
        "hex(255)",
        "utf16(\"Word\")",
        "capitalize(\"word\")",
    ];
    let list_body = exprs
        .iter()
        .map(|e| format!("str({e})"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!("state out = [{list_body}]\nText(\"\")");
    let bytes = compile_doc(&source, None);
    let loc_a = LocaleHost::new(',');
    let loc_b = LocaleHost::new('.');
    let env_a = Environment::default()
        .with_translation_lookup(|_| Some("one".to_owned()))
        .with_fact_host(&[55], &loc_a);
    let env_b = Environment::default()
        .with_translation_lookup(|_| Some("two".to_owned()))
        .with_fact_host(&[55], &loc_b);
    let s_a = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[],
        env_a,
    )
    .unwrap();
    let s_b = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[],
        env_b,
    )
    .unwrap();
    assert_eq!(
        s_a.values().text(s_a.state()[0]).unwrap(),
        s_b.values().text(s_b.state()[0]).unwrap()
    );
    assert!(env_dependent.len() > 10);
}

#[test]
fn a_failed_call_is_not_kept() {
    let source = r#"
state out = ""
func deep(n) = n <= 0 ? "" : deep(n - 1) + "x"
func endless(i) = join(map(range(3000), k => join(map(range(3000), j => str(j * k * i)), "")), "")
on fail(i) { out = endless(i) }
on fine() { out = deep(8) }
VStack { Text("limits") }
"#;
    let bytes = compile_doc(source, None);
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    for _ in 0..2 {
        session
            .step(&[Event::Set(SlotId(0), Input::Null)])
            .unwrap();
        let _ = session.step(&[Event::Handler("fail", &[Input::Int(2)])]);
        assert_eq!(session.state()[0], Value::Null);
        assert_eq!(call_text(&mut session, "fine", &[]), "xxxxxxxx");
    }
}

#[test]
fn screens_that_repeat_a_call_show_the_same_texts_with_and_without_kept_calls() {
    let source = r#"
state out = ""
state row = 1
func points(i) = join(map(range(1500), k => str(k * i) + " " + str(k % 7)), " ")
func path(i) = "M" + points(i)
on draw(i) { row = i }
component Line(shape) { VStack { Text(shape); Text(shape); Text(count(shape) > 0 ? shape : "") } }
VStack { Line(shape: path(row)); Text(path(row)); Text(path(row + 1)) }
"#;
    let bytes = compile_doc(source, None);
    let shown = |reset_each_step: bool| -> Vec<String> {
        let mut session =
            Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let mut out = Vec::new();
        for step in 0..40i64 {
            if reset_each_step {
                session.refresh_environment(Environment::default()).unwrap();
            }
            session
                .step(&[Event::Handler("draw", &[Input::Int(step % 4)])])
                .unwrap();
            out.extend(all_texts(&session));
        }
        out
    };
    let expected = shown(true);
    assert_eq!(expected.len(), 200);
    assert_eq!(shown(false), expected);
}

#[test]
fn repeated_costly_calls_keep_exact_outputs_under_memory_limit() {
    let bytes = compile_doc(SOURCE, None);
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let _ = call_text(&mut session, "draw", &[Input::Int(1), Input::Int(1500)]);
    for i in 2..=200i64 {
        assert_eq!(
            call_text(&mut session, "draw", &[Input::Int(i), Input::Int(1500)]),
            expected_line(i, 1500)
        );
    }
    session.refresh_environment(Environment::default()).unwrap();
    assert_eq!(
        call_text(&mut session, "draw", &[Input::Int(3), Input::Int(1500)]),
        expected_line(3, 1500)
    );
}

#[test]
fn views_on_several_threads_get_their_own_texts() {
    let bytes = compile_doc(SOURCE, None);
    let expected: Vec<String> = (0..24i64).map(|i| expected_line(i, 1500)).collect();
    let wrong: Mutex<Vec<String>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for thread in 0..8usize {
            let bytes = &bytes;
            let expected = &expected;
            let wrong = &wrong;
            scope.spawn(move || {
                let mut session =
                    Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App)
                        .unwrap();
                for step in 0..96usize {
                    let i = (step * 5 + thread) % 24;
                    let handler = if step % 2 == 0 { "draw" } else { "again" };
                    let ok = session
                        .step(&[Event::Handler(
                            handler,
                            &[Input::Int(i as i64), Input::Int(1500)],
                        )])
                        .is_ok();
                    let matches = ok
                        && matches!(
                            session.state()[0],
                            Value::String(id) if session.values().string(id).ok() == Some(expected[i].as_str())
                        );
                    if !matches {
                        wrong.lock().unwrap().push(format!("{thread} {step}"));
                    }
                }
            });
        }
    });
    assert!(wrong.lock().unwrap().is_empty());
}
