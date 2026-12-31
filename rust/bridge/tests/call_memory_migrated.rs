#![forbid(unsafe_code)]

use loom_compiler::{
    Options, PropKey, Trust as CompileTrust, compile,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    host::{Binding, Effect, Kind, PureHost, SourceHost},
    layout::tree::Kind as LayoutKind,
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
    values::{Result as RuntimeResult, Values},
};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

const WORK: &str = "func work(x) = [1, 2, 3].map(a => [a, x].map(b => [b, a].reduce(0, (c, d) => c + d)).reduce(0, (c, d) => c + d)).reduce(0, (c, d) => c + d)";

struct ProbeHost {
    calls: AtomicUsize,
    raised: AtomicI64,
}

impl ProbeHost {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
            raised: AtomicI64::new(0),
        }
    }
}

impl PureHost for ProbeHost {
    fn reply(
        &self,
        name: &str,
        _values: Values<'_>,
        args: &[Value],
    ) -> RuntimeResult<Option<Input<'_>>> {
        if name == "probe.count" {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let raised = self.raised.load(Ordering::Relaxed);
            let first = args.first().copied().unwrap_or(Value::Null);
            return Ok(Some(match first {
                Value::Int(n) => Input::Int(n + raised),
                Value::Null => Input::Null,
                other => panic!("unexpected probe.count arg: {other:?}"),
            }));
        }
        Ok(None)
    }
}

impl SourceHost for ProbeHost {
    fn initial(
        &self,
        name: &str,
        values: Values<'_>,
        args: &[Value],
    ) -> RuntimeResult<Option<Input<'_>>> {
        if name == "probe.echo" {
            let first = args.first().copied().unwrap_or(Value::Null);
            return Ok(Some(match first {
                Value::Int(n) => Input::Int(n),
                Value::String(id) => {
                    let leaked: &'static str =
                        Box::leak(values.string(id)?.to_owned().into_boxed_str());
                    Input::Text(leaked)
                }
                Value::Null => Input::Null,
                other => panic!("unexpected probe.echo arg: {other:?}"),
            }));
        }
        Ok(None)
    }
}

fn probe_libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"probe","summary":"Counts calls","functions":[{"name":"count","parameters":["x"],"kind":"pure","access":"public","summary":"Count"},{"name":"raise","parameters":[],"kind":"action","access":"public","summary":"Raise"},{"name":"echo","parameters":["x"],"kind":"source","access":"public","summary":"Echo"}]}"#,
        )
        .unwrap(),
    );
    libraries
}

fn probe_bindings() -> [Binding<'static>; 3] {
    [
        Binding {
            name: "probe.count",
            kind: Kind::Pure,
            access: Trust::Untrusted,
            min_arguments: 1,
            max_arguments: 1,
            replies: &[],
        },
        Binding {
            name: "probe.raise",
            kind: Kind::Action,
            access: Trust::Untrusted,
            min_arguments: 0,
            max_arguments: 0,
            replies: &[],
        },
        Binding {
            name: "probe.echo",
            kind: Kind::Source,
            access: Trust::Untrusted,
            min_arguments: 1,
            max_arguments: 1,
            replies: &[],
        },
    ]
}

fn compile_probe(source: &str) -> Vec<u8> {
    let libraries = probe_libraries();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let full = format!("import probe\n{WORK}\n{source}");
    compile(&full, &options).unwrap().document.encoded().unwrap()
}

fn open_probe<'a>(
    bytes: &'a [u8],
    trust: Trust,
    host: &'a ProbeHost,
) -> Session<'a> {
    let env = Environment::default()
        .with_pure_host(host)
        .with_source_host(host);
    let bindings = probe_bindings();
    if trust == Trust::App {
        Session::open_with_environment(
            decode(bytes, DecodeProfile::Bundled).unwrap(),
            Trust::App,
            &[],
            &bindings,
            env,
        )
        .unwrap()
    } else {
        Session::open_restricted_with_environment(bytes, trust, &[], &bindings, env).unwrap()
    }
}

fn texts(session: &Session<'_>) -> Vec<String> {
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

fn tap_text(session: &mut Session<'_>, label: &str) {
    let target = session
        .instances()
        .iter()
        .position(|inst| {
            let props = inst.properties.slice(session.properties()).unwrap();
            props.iter().any(|p| {
                p.key == PropKey::Text as u16
                    && matches!(p.value, Value::String(id) if session.values().string(id).unwrap() == label)
            }) && props.iter().any(|p| p.key == PropKey::OnTap as u16 && p.action.is_some())
        })
        .unwrap();
    session
        .step(&[Event::Activate {
            instance: target as u32,
            property: PropKey::OnTap as u16,
        }])
        .unwrap();
}

#[test]
fn an_answer_that_an_action_changes_in_the_same_update_is_seen() {
    let bytes = compile_probe(
        r#"
state count = 1
state round = 0
func label(n) = str(probe.count(work(n)))
VStack {
    Text(label(count)).onChange(of: count) {
        probe.raise()
        round = count
    }
    Text(label(count) + "/" + str(round))
}
"#,
    );
    let host = ProbeHost::new();
    let mut session = open_probe(&bytes, Trust::App, &host);
    for n in 2..=40i64 {
        session
            .step(&[Event::Set(SlotId(0), Input::Int(n))])
            .unwrap();
        let raised_effects = session
            .effects()
            .iter()
            .filter(|e| matches!(
                e,
                Effect::Action { function, .. }
                    if session.values().string(session.document().functions[*function as usize]).ok() == Some("probe.raise")
            ))
            .count();
        if raised_effects > 0 {
            host.raised
                .fetch_add(raised_effects as i64, Ordering::Relaxed);
            session.step(&[Event::Refresh]).unwrap();
        }
        assert_eq!(
            texts(&session).last().map(String::as_str),
            Some(format!("{}/{n}", 4 * n + 17).as_str())
        );
    }
}

#[test]
fn a_state_that_a_source_fills_in_the_same_update_is_seen() {
    let bytes = compile_probe(
        r#"
state count = 1
state seen = "" from probe.echo(label(count))
state extra = 0 from probe.echo(count)
func label(n) = str(probe.count(work(n) + extra))
VStack { Text(label(count)) Text(label(count) + "!") Text(seen) }
"#,
    );
    let host = ProbeHost::new();
    let mut session = open_probe(&bytes, Trust::App, &host);
    for n in 2..=40i64 {
        session
            .step(&[Event::Set(SlotId(0), Input::Int(n))])
            .unwrap();
        let text = format!("{}", 4 * n + 18);
        assert_eq!(texts(&session), vec![text.clone(), format!("{text}!"), text]);
    }
}

#[test]
fn an_action_makes_every_call() {
    let bytes = compile_probe(
        r#"
state total = 0
func roll(n) = probe.count(work(n))
VStack {
    Text("one").onTap { total = roll(2) * 1000 + roll(2) }
    Text("two").onTap { total = roll(1) * 1000 + roll(1) }.opacity(roll(1) * 1000 + roll(1))
    Text(str(roll(1))) Text(str(total))
}
"#,
    );
    let host = ProbeHost::new();
    let mut session = open_probe(&bytes, Trust::App, &host);
    for tap in 1..=40 {
        host.calls.store(0, Ordering::Relaxed);
        tap_text(&mut session, "one");
        assert_eq!(host.calls.load(Ordering::Relaxed), 2, "one {tap}");
        assert_eq!(texts(&session).last().map(String::as_str), Some("24024"));

        host.calls.store(0, Ordering::Relaxed);
        tap_text(&mut session, "two");
        assert_eq!(host.calls.load(Ordering::Relaxed), 2, "two {tap}");
        assert_eq!(texts(&session).last().map(String::as_str), Some("21021"));
    }
}

#[test]
fn profiling_keeps_results() {
    let source = r#"
state n = 0
state rows = [["id": 1, "title": "a", "marks": [1, 2, 3]], ["id": 2, "title": "b", "marks": []]]
state open = false
func down(k) = k <= 0 ? "." : str(k) + down(k - 1)
func total(row) = row.marks.map(m => m * n + 1).reduce(0, (a, b) => a + b)
func card(row, big) {
    let sum = total(row) + work(n) % 7
    let name = big ? row.title + down(sum) : row.title
    return ["title": name, "sum": sum, "all": row.marks.map(m => str(m) + name), "part": [row, sum]]
}
component Lines(text) {
    VStack { Text(text) Text(text + "1") Text(text + "2") Text(text + "3") Text(text + "4") Text(text + "5") Text(text + "6") Text(text + "7") }
}
component Card(g, side) {
    VStack {
        Text(g.title)
        Text(str(g.sum) + g.all.join("/")).opacity(side.part[1] > 3 ? 1 : 0)
        if g.sum > 6 { for mark in g.all { Text(mark + str(g.sum)) } }
        Text(str(side.part[0].id) + side.title)
    }
}
VStack {
    for row in rows key row.id { Card(g: card(row, open), side: card(["id": n, "title": "x", "marks": [n]], row.id > 1)) }
    Lines(text: down(n)) Text(down(n * 2) + down(n * 2))
}
"#;
    let bytes = compile_probe(source);
    for order in [RowOrder::TitlesFirst, RowOrder::Interleaved] {
        let profiled = {
            #[cfg(feature = "language-server")]
            let probe = loom_runtime::probe::Probe::start();
            profiling_trace(&bytes, order, || {
                #[cfg(feature = "language-server")]
                assert!(probe.take().evaluations > 0);
            })
        };
        let cached = profiling_trace(&bytes, order, || {});
        assert_eq!(profiled.len(), 300);
        assert_eq!(cached.len(), profiled.len());
        for (index, (reference, actual)) in profiled.iter().zip(&cached).enumerate() {
            let step = index + 1;
            assert_eq!(actual, reference, "{order:?} change {step}");
            assert_eq!(reference.1, Ok(()), "{order:?} change {step}");
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum RowOrder {
    TitlesFirst,
    Interleaved,
}

fn profiling_trace(
    bytes: &[u8],
    order: RowOrder,
    check_profile: impl Fn(),
) -> Vec<(Vec<String>, RuntimeResult<()>)> {
    let mut rng: u64 = 7;
    let mut random = |limit: usize| -> usize {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        ((rng >> 33) as usize) % limit
    };
    let mut results = Vec::new();
    for trust in [Trust::App, Trust::Untrusted] {
        let host = ProbeHost::new();
        let mut session = open_probe(bytes, trust, &host);
        check_profile();
        for _ in 0..150 {
            let result = match random(3) {
                0 => session.step(&[Event::Set(SlotId(0), Input::Int(random(40) as i64))]),
                1 => session.step(&[Event::Set(SlotId(2), Input::Bool(random(2) == 0))]),
                _ => {
                    let count = random(4);
                    let mut titles = Vec::with_capacity(count);
                    if matches!(order, RowOrder::TitlesFirst) {
                        titles.extend((0..count).map(|_| format!("t{}", random(3))));
                    }
                    let mut mark_lists: Vec<Vec<Input<'_>>> = Vec::with_capacity(count);
                    for _ in 0..count {
                        if matches!(order, RowOrder::Interleaved) {
                            titles.push(format!("t{}", random(3)));
                        }
                        mark_lists.push(
                            (0..random(5))
                                .map(|_| Input::Int(random(9) as i64))
                                .collect(),
                        );
                    }
                    let recs: Vec<[(&str, Input<'_>); 3]> = (0..count)
                        .map(|i| {
                            [
                                ("id", Input::Int(i as i64)),
                                ("title", Input::Text(titles[i].as_str())),
                                ("marks", Input::List(&mark_lists[i])),
                            ]
                        })
                        .collect();
                    let rows: Vec<Input<'_>> = recs.iter().map(|r| Input::Record(r)).collect();
                    session.step(&[Event::Set(SlotId(1), Input::List(&rows))])
                }
            };
            results.push((texts(&session), result));
        }
        check_profile();
    }
    results
}

#[test]
fn the_depth_limit_stays_where_it_was() {
    let mut lines = vec!["state n = 0".to_owned(), "func f40(x) = work(x)".to_owned()];
    for i in 0..40 {
        lines.push(format!("func f{i}(x) = f{}(x) + 1", i + 1));
    }
    lines.push(
        "VStack { Text(str(f0(n))) Text(str(f0(n)) + \"!\") Text(str(f8(n))) Text(str(f9(n))) Text(str(f10(n))) Text(str(f39(n))) }"
            .to_owned(),
    );
    let bytes = compile_probe(&lines.join("\n"));
    let host_a = ProbeHost::new();
    let host_b = ProbeHost::new();
    let mut plain = open_probe(&bytes, Trust::App, &host_a);
    let mut cached = open_probe(&bytes, Trust::App, &host_b);
    for n in 1..=40i64 {
        plain
            .refresh_environment(Environment::default().with_pure_host(&host_a))
            .unwrap();
        plain.step(&[Event::Set(SlotId(0), Input::Int(n))]).unwrap();
        cached
            .step(&[Event::Set(SlotId(0), Input::Int(n))])
            .unwrap();
        let plain_texts = texts(&plain);
        assert_eq!(
            plain_texts.last().map(String::as_str),
            Some(format!("{}", 3 * n + 19).as_str())
        );
        assert_eq!(texts(&cached), plain_texts, "{n}");
    }
}

#[test]
fn the_step_limit_stays_where_it_was() {
    let source = r#"
state n = 0
func rows(x) = range(0, x).map(a => range(0, 100).map(b => a * b + x).count).count + work(x)
VStack { Text(str(rows(n)) + str(rows(n))) Text(str(rows(n))) Text(str(rows(n + 1))) Text(str(n)) }
"#;
    let bytes = compile_probe(source);
    let host_a = ProbeHost::new();
    let host_b = ProbeHost::new();
    for trust in [Trust::App, Trust::Untrusted] {
        let mut plain = open_probe(&bytes, trust, &host_a);
        let mut cached = open_probe(&bytes, trust, &host_b);
        for n in [1i64, 2_000, 700, 1_400, 3, 1_000, 5] {
            let err_a = plain.step(&[Event::Set(SlotId(0), Input::Int(n))]).err();
            let err_b = cached.step(&[Event::Set(SlotId(0), Input::Int(n))]).err();
            assert_eq!(texts(&cached), texts(&plain), "{trust:?} {n}");
            assert_eq!(err_b, err_a, "{trust:?} {n}");
        }
    }
}

#[test]
fn the_longer_branch_does_not_end_an_expression() {
    let term = (3..=6)
        .map(|k| format!("(r * {k} + k) * (r + {k} + k)"))
        .collect::<Vec<_>>()
        .join(" - ");
    let source = format!(
        "state n = 0\nfunc total(k) = range(0, 1500).map(r => r < 0 ? {term} : k).reduce(0, (a, b) => a + b) + work(k)\nVStack {{ Text(str(total(n)) + \" / \" + str(total(n))) }}"
    );
    let bytes = compile_probe(&source);
    let host = ProbeHost::new();
    let mut session = open_probe(&bytes, Trust::Untrusted, &host);
    for n in 1..=24i64 {
        session
            .step(&[Event::Set(SlotId(0), Input::Int(n))])
            .unwrap();
        let expected = format!("{} / {}", 1503 * n + 18, 1503 * n + 18);
        assert_eq!(texts(&session), vec![expected]);
    }
}

#[test]
fn values_that_a_call_used_are_free_after_the_update() {
    let source = r#"state text = nil
func marks(t) = work(1) > 0 ? [1, 2, 3].map(n => [str(n), str(t == nil)].join("")).join(",") : ""
VStack { Text(marks(text)); Text(marks(text) + "!") }"#;
    let bytes = compile_probe(source);
    let host = ProbeHost::new();
    let mut session = open_probe(&bytes, Trust::App, &host);
    let long = "a".repeat(1 << 20);
    for round in 0..200 {
        session.step(&[Event::Set(SlotId(0), Input::Text(&long))]).unwrap_or_else(|error| panic!("round {round}: {error:?}"));
        assert_eq!(texts(&session), ["1false,2false,3false", "1false,2false,3false!"], "round {round}");
        session.step(&[Event::Set(SlotId(0), Input::Null)]).unwrap();
        assert_eq!(texts(&session), ["1true,2true,3true", "1true,2true,3true!"], "round {round}");
    }
}
