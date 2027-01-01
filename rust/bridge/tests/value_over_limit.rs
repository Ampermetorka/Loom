#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    model::{SlotId, Trust, Value},
    session::{Event, Input, OpenError, Session},
    values::Error,
};

const PAGES: [(CompileTrust, Trust); 2] = [
    (CompileTrust::User, Trust::User),
    (CompileTrust::Untrusted, Trust::Untrusted),
];

const WORK: &str = "func work(n) = sum(map(range(n), x => 1))\n";

fn open(source: &str, compiled: CompileTrust, trust: Trust) -> Result<Session<'static>, OpenError> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: compiled,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let source = format!("{WORK}{source}");
    let bytes = compile(&source, &options).unwrap().document.encoded().unwrap();
    Session::open_restricted(bytes.leak(), trust, &[], &[])
}

fn texts(session: &Session<'_>) -> Vec<String> {
    session
        .instances()
        .iter()
        .flat_map(|instance| instance.properties.slice(session.properties()).unwrap())
        .filter(|property| property.key == PropKey::Text as u16)
        .map(|property| session.values().text(property.value).unwrap())
        .collect()
}

fn refusal(result: Result<Session<'_>, OpenError>) -> Error {
    match result {
        Err(OpenError::Runtime(error)) => error,
        Err(error) => panic!("{error:?}"),
        Ok(session) => panic!("the page opened: {:?}", texts(&session)),
    }
}

#[test]
fn one_text_over_the_limit_is_nil_when_the_page_opens() {
    for (compiled, trust) in PAGES {
        let page = open(
            "VStack { Text(\"above\"); Text(work(100000)); Text(work(10)) }",
            compiled,
            trust,
        )
        .unwrap();
        assert_eq!(texts(&page), ["above", "", "10"], "{trust:?}");
    }
}

#[test]
fn a_value_that_grows_past_the_limit_turns_nil_and_comes_back() {
    let source = r#"
state items = [1, 2]
state presses = 0
func total(list) = sum(map(list, n => work(n)))
on grow() { items = items + [100000]; presses += 1 }
on shrink() { items = [3]; presses += 1 }
VStack { Text(total(items)); Text(presses) }
"#;
    for (compiled, trust) in PAGES {
        let mut page = open(source, compiled, trust).unwrap();
        assert_eq!(texts(&page), ["3", "0"]);
        page.step(&[Event::Handler("grow", &[])]).unwrap();
        assert_eq!(texts(&page), ["", "1"], "{trust:?}");
        page.step(&[Event::Handler("shrink", &[])]).unwrap();
        assert_eq!(texts(&page), ["3", "2"], "{trust:?}");
    }
}

#[test]
fn a_value_over_the_limit_is_not_left_over_from_the_frame_before_a_set() {
    let source = r#"
state n = 5
VStack { Text(work(n)); Text(n) }
"#;
    for (compiled, trust) in PAGES {
        let mut page = open(source, compiled, trust).unwrap();
        assert_eq!(texts(&page), ["5", "5"]);
        page.step(&[Event::Set(SlotId(0), Input::Int(100000))]).unwrap();
        assert_eq!(texts(&page), ["", "100000"], "{trust:?}");
        page.step(&[Event::Set(SlotId(0), Input::Int(7))]).unwrap();
        assert_eq!(texts(&page), ["7", "7"], "{trust:?}");
    }
}

#[test]
fn one_row_over_the_limit_leaves_the_other_rows() {
    for (compiled, trust) in PAGES {
        let page = open(
            "VStack { for n in [10, 100000, 20] { Text(work(n)) } }",
            compiled,
            trust,
        )
        .unwrap();
        assert_eq!(texts(&page), ["10", "", "20"], "{trust:?}");
    }
}

#[test]
fn a_condition_and_the_arguments_of_a_modifier_and_a_component_are_nil() {
    let source = r#"
component Card(value) { Text("card"); Text(value) }
VStack {
    if work(100000) > 0 { Text("yes") } else { Text("no") }
    Text("faded").opacity(work(100000))
    Card(value: work(100000))
}
"#;
    for (compiled, trust) in PAGES {
        let page = open(source, compiled, trust).unwrap();
        assert_eq!(texts(&page), ["no", "faded", "card", ""], "{trust:?}");
    }
}

#[test]
fn the_steps_of_values_over_the_limit_count_against_the_update() {
    let page = |rows: usize| format!("VStack {{ for i in range({rows}) {{ Text(work(100000 + i)) }} }}");
    for (compiled, trust) in PAGES {
        let opened = open(&page(30), compiled, trust).unwrap();
        assert_eq!(texts(&opened), vec![""; 30], "{trust:?}");
        assert_eq!(
            refusal(open(&page(41), compiled, trust)),
            Error::Limit("frame work"),
            "{trust:?}"
        );
    }
}

#[test]
fn an_update_with_too_many_values_over_the_limit_is_refused_and_changes_nothing() {
    let source = r#"
state rows = 1
on grow() { rows = 41 }
VStack { for i in range(rows) { Text(work(100000 + i)) } }
"#;
    for (compiled, trust) in PAGES {
        let mut page = open(source, compiled, trust).unwrap();
        assert_eq!(
            page.step(&[Event::Handler("grow", &[])]),
            Err(Error::Limit("frame work")),
            "{trust:?}"
        );
        assert_eq!(page.state()[0], Value::Int(1));
        assert_eq!(texts(&page), [""]);
    }
}

#[test]
fn an_action_over_the_limit_is_still_refused_and_changes_nothing() {
    let source = r#"
state result = 1
state presses = 0
on go() { presses += 1; result = work(100000) }
VStack { Text(result); Text(presses) }
"#;
    for (compiled, trust) in PAGES {
        let mut page = open(source, compiled, trust).unwrap();
        assert_eq!(
            page.step(&[Event::Handler("go", &[])]),
            Err(Error::Limit("instruction limit")),
            "{trust:?}"
        );
        assert_eq!(page.state(), [Value::Int(1), Value::Int(0)]);
        assert_eq!(texts(&page), ["1", "0"]);
    }
}

#[test]
fn a_value_that_reads_a_let_turns_nil_and_comes_back_when_the_state_is_set() {
    let source = r#"
state unit = 1
VStack { for n in [1, 2] { let size = n * unit; Text(work(size)); Text(size) } }
"#;
    for (compiled, trust) in PAGES {
        let mut page = open(source, compiled, trust).unwrap();
        assert_eq!(texts(&page), ["1", "1", "2", "2"]);
        page.step(&[Event::Set(SlotId(0), Input::Int(100000))]).unwrap();
        assert_eq!(texts(&page), ["", "100000", "", "200000"], "{trust:?}");
        page.step(&[Event::Set(SlotId(0), Input::Int(3))]).unwrap();
        assert_eq!(texts(&page), ["3", "3", "6", "6"], "{trust:?}");
    }
}

fn counted(name: &str) -> String {
    vec![format!("count({name})"); 5].join(" + ")
}

#[test]
fn a_value_that_goes_on_from_a_kept_start_turns_nil_when_the_state_is_set() {
    let source = format!(
        "state unit = \"x\"\nVStack {{ let size = unit; Text(count(range(7)) + {}); Text(count(size)) }}",
        counted("size")
    );
    let long = "x".repeat(900000);
    for (compiled, trust) in PAGES {
        let mut page = open(&source, compiled, trust).unwrap();
        assert_eq!(texts(&page), ["12", "1"]);
        for (unit, shown, count) in [("xx", "17", "2"), (long.as_str(), "", "900000"), ("xxx", "22", "3")] {
            page.step(&[Event::Set(SlotId(0), Input::Text(unit))]).unwrap();
            assert_eq!(texts(&page), [shown, count], "{trust:?}");
        }
    }
}

#[test]
fn a_row_of_a_lazy_list_over_the_limit_leaves_the_other_rows() {
    let source = r#"
state items = [10, 100000, 20]
ScrollView {
    List(spacing: 0) {
        for n in items key n {
            if work(n) > 0 { Text(work(n)).sticky() } else { Text("over") }
        }
    }
}
"#;
    for (compiled, trust) in PAGES {
        let mut page = open(source, compiled, trust).unwrap();
        let list = page
            .instances()
            .iter()
            .map(|instance| instance.identity)
            .find(|&id| page.lazy_rows(id).is_some())
            .unwrap();
        page.step(&[Event::Rows(list, 0..3)]).unwrap();
        page.row_facts(list).unwrap();
        assert_eq!(texts(&page), ["10", "over", "20"], "{trust:?}");
    }
}
