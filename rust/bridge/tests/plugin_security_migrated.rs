#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    host::Effect,
    model::{Trust, Value},
    session::{Event, Input, OpenError, Session},
    values::{Error, STRING_BYTES},
};
use std::time::{Duration, Instant};

fn compile_user(source: &str) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::User,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

#[test]
fn state_memory_limit_stops_the_action_without_crashing() {
    let bytes = compile_user(
        r#"
state blocks = []
state finished = false
on grow() {
    for i in range(64) { blocks = blocks + [padStart("", 900000, "x")] }
    finished = true
}
Text(count(blocks))
"#,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let err = session.step(&[Event::Handler("grow", &[])]).unwrap_err();
    assert!(matches!(err, Error::Limit(_)), "{err:?}");
    assert_eq!(session.state()[1], Value::Bool(false));
    assert!(matches!(session.state()[0], Value::List(_)));
}

#[test]
fn strings_stay_under_the_string_limit() {
    let bytes = compile_user(
        r#"
state text = "x"
on grow() { for i in range(40) { text = text + text } }
Text(count(text))
"#,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let _ = session.step(&[Event::Handler("grow", &[])]);
    let bytes_len = match session.state()[0] {
        Value::String(id) => session.values().string(id).unwrap().len(),
        Value::Null => 0,
        other => panic!("expected string or null, got {other:?}"),
    };
    assert!(bytes_len <= STRING_BYTES);
}

#[test]
fn timer_limit_stops_the_action() {
    let bytes = compile_user(
        r#"
state scheduled = 0
on start() {
    for i in range(100) {
        after(60) { scheduled = 0 }
        scheduled += 1
    }
}
Text(scheduled)
"#,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let action = session.document().handlers[0].action;
    session
        .step(&[Event::ActionFor(action, &[], "")])
        .unwrap();
    assert!(
        session
            .effects()
            .iter()
            .any(|effect| matches!(effect, Effect::ActionStopped("timer limit")))
    );
    assert_eq!(session.state()[0], Value::Int(32));
}

#[test]
fn runaway_recursion_ends_as_nil() {
    let bytes = compile_user(
        r#"
func down(n) = down(n + 1)
state result = 1
on run() { result = down(0) }
Text(result)
"#,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    session.step(&[Event::Handler("run", &[])]).unwrap();
    assert_eq!(session.state()[0], Value::Null);
}

#[test]
fn restricted_frame_work_is_bounded() {
    let bytes = compile_user(
        r#"
state n = 200000
VStack { Text(sum(map(range(n), x => x * 2))) }
"#,
    );
    match Session::open_restricted(&bytes, Trust::User, &[], &[]) {
        Ok(_) | Err(OpenError::Runtime(Error::Limit(_))) => {}
        Err(other) => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn json_and_date_parsers_reject_hostile_input() {
    let bytes = compile_user(
        r#"
state out = nil
on parseJson(s) { out = jsonParse(s) }
on encodeJson(v) { out = jsonEncode(v) }
on parseDate(s) { out = dateParse(s) }
on dayRange(s, tz) { out = dateDayRange(dateParse(s), tz) }
Text("")
"#,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let started = Instant::now();

    let deep_brackets = "[".repeat(60_000);
    let deep_objects = format!("{}{}{}", "{\"a\":".repeat(30), "1", "}".repeat(30));
    let wide_array = format!(
        "[{}]",
        std::iter::repeat_n("0", 9000).collect::<Vec<_>>().join(",")
    );
    let spaces = " ".repeat(70_000);
    for bad_json in [
        deep_brackets.as_str(),
        deep_objects.as_str(),
        wide_array.as_str(),
        spaces.as_str(),
        "\"\\ud800\"",
    ] {
        session
            .step(&[Event::Handler("parseJson", &[Input::Text(bad_json)])])
            .unwrap();
        assert_eq!(session.state()[0], Value::Null);
    }

    let huge_text = "x".repeat(70_000);
    session
        .step(&[Event::Handler("encodeJson", &[Input::Text(&huge_text)])])
        .unwrap();
    assert_eq!(session.state()[0], Value::Null);
    assert!(started.elapsed() < Duration::from_secs(2));

    let nines = "9".repeat(29);
    for bad_date in [
        "",
        "2026-02-30T00:00:00Z",
        "2026-01-01T00:00:00.1234Z",
        "9999-12-31T23:59:59-23:59",
        "0000-01-01T00:00:00Z",
        "2026-01-01T00:00:00+24:00",
        "2026-01-01T24:00:00Z",
        "2026-01-01T00:00:00.Z",
        nines.as_str(),
    ] {
        session
            .step(&[Event::Handler("parseDate", &[Input::Text(bad_date)])])
            .unwrap();
        assert_eq!(session.state()[0], Value::Null, "{bad_date}");
    }

    let long_zone = "A".repeat(65);
    for bad_zone in ["../../etc/localtime", long_zone.as_str()] {
        session
            .step(&[Event::Handler(
                "dayRange",
                &[Input::Text("2026-03-08T12:00:00Z"), Input::Text(bad_zone)],
            )])
            .unwrap();
        assert_eq!(session.state()[0], Value::Null, "{bad_zone}");
    }
}

#[test]
fn state_memory_limit_counts_rich_text_attributes() {
    let bytes = compile_user(
        r#"
state stored = nil
on put(v) { stored = v }
Text("")
"#,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let link = "x".repeat(100_000);
    let header = "h".repeat(50_000);
    let quote = [
        ("id", Input::Text("")),
        ("color", Input::Text("accent")),
        ("header", Input::Text(&header)),
    ];
    let run = [
        ("text", Input::Text("a")),
        ("link", Input::Text(&link)),
        ("quote", Input::Record(&quote)),
    ];
    let span = [Input::Record(&run)];
    let many: Vec<Input<'_>> = (0..200).map(|_| Input::List(&span)).collect();
    let err = session
        .step(&[Event::Handler("put", &[Input::List(&many)])])
        .unwrap_err();
    assert!(matches!(err, Error::Limit(_)), "{err:?}");
}
