#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    controls::child_document::ChildValue,
    document::decode,
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

const ROWS: SlotId = SlotId(0);
const QUERY: SlotId = SlotId(1);
const HITS: SlotId = SlotId(3);
const OTHER_HITS: SlotId = SlotId(4);
const MATCHES: &str = "let q = lower(query)\nhits = filter(rows, r => matches(r.text, q))";

#[derive(Clone, Copy)]
struct Row {
    id: i64,
    text: &'static str,
    author: &'static str,
    unread: bool,
}

fn row(id: i64, text: &'static str) -> Row {
    Row { id, text, author: "", unread: false }
}

fn document(action: &str) -> Vec<u8> {
    let source = r#"state rows = []
state query = ""
state alternate = ""
state hits = []
state otherHits = []
func matches(text, q) = q == "" || contains(lower(text), q)
func excludes(text, q) = q != "" && !contains(lower(text), q)
on run() {
    ACTION
}
on byAuthor() {
    let q = lower(query)
    hits = filter(rows, r => matches(r.author, q))
}
Text("x")
"#;
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(&source.replace("ACTION", action), &options).unwrap().document.encoded().unwrap()
}

fn with_rows<T>(rows: &[Row], run: impl FnOnce(Input<'_>) -> T) -> T {
    let fields: Vec<_> = rows
        .iter()
        .map(|row| {
            [
                ("id", Input::Int(row.id)),
                ("text", Input::Text(row.text)),
                ("author", Input::Text(row.author)),
                ("unread", Input::Bool(row.unread)),
            ]
        })
        .collect();
    let records: Vec<_> = fields.iter().map(|fields| Input::Record(fields)).collect();
    run(Input::List(&records))
}

fn open<'a>(bytes: &'a [u8], rows: &[Row]) -> Session<'a> {
    let document = decode(bytes, DecodeProfile::Bundled).unwrap();
    with_rows(rows, |rows| Session::open_with_state(document, Trust::App, &[(ROWS, rows)]).unwrap())
}

fn found(page: &Session<'_>, slot: SlotId) -> Vec<Vec<ChildValue>> {
    let ChildValue::List(rows) = ChildValue::read(page.values(), page.state()[slot.0 as usize]).unwrap() else {
        panic!("the result is no list")
    };
    rows.iter().map(values).collect()
}

fn values(row: &ChildValue) -> Vec<ChildValue> {
    let ChildValue::Record(fields) = row else { panic!("{row:?} is no record") };
    assert_eq!(fields.len(), 4);
    ["id", "text", "author", "unread"].map(|name| row.field(name).unwrap().clone()).to_vec()
}

fn expected(rows: &[Row]) -> Vec<Vec<ChildValue>> {
    let text = |text: &str| ChildValue::String(text.into());
    rows.iter().map(|row| vec![ChildValue::Int(row.id), text(row.text), text(row.author), ChildValue::Bool(row.unread)]).collect()
}

fn search(page: &mut Session<'_>, event: &str, query: &str, rows: &[Row], context: &str) {
    page.step(&[Event::Set(QUERY, Input::Text(query))]).unwrap();
    page.step(&[Event::Handler(event, &[])]).unwrap();
    assert_eq!(found(page, HITS), expected(rows), "{context} {query:?}");
}

#[test]
fn similar_predicates_keep_their_own_meaning() {
    let station = Row { unread: true, ..row(1, "station gate") };
    let other = row(2, "elsewhere");
    let extra = row(3, "distant");
    let rows = [station, other, extra, row(4, "offline"), row(5, "offline"), row(6, "offline"), row(7, "offline")];
    for (predicate, empty, matching) in [
        ("matches(r.text, q) && r.unread", &[station][..], &[station][..]),
        ("matches(r.text, q) || r.id == 3", &rows, &[station, extra]),
        ("!matches(r.text, q)", &[], &rows[1..]),
        ("excludes(r.text, q)", &[], &rows[1..]),
        (r#"matches(r.text, "elsewhere")"#, &[other], &[other]),
        ("matches(q, r.text)", &[], &[]),
    ] {
        let bytes = document(&format!("let q = lower(query)\nhits = filter(rows, r => {predicate})"));
        let mut page = open(&bytes, &rows);
        search(&mut page, "run", "", empty, predicate);
        search(&mut page, "run", "station", matching, predicate);
    }
}

#[test]
fn a_predicate_uses_the_captured_query_after_another_local() {
    let rows = [row(1, "station entrance"), row(2, "coffee shop")];
    let bytes = document(
        "let first = lower(alternate)
        let q = lower(query)
        hits = filter(rows, r => matches(r.text, q))
        otherHits = filter(rows, r => matches(r.text, first))",
    );
    let mut page = open(&bytes, &rows);
    search(&mut page, "run", "STATION", &rows[..1], "");
    assert_eq!(found(&page, OTHER_HITS), expected(&rows));
}

#[test]
fn changing_the_searched_field_keeps_all_matches() {
    let both = Row { author: "Alpine", ..row(1, "alpha harbor") };
    let author = Row { author: "Alpha", ..row(2, "subway") };
    let bytes = document(MATCHES);
    let mut page = open(&bytes, &[both, author, row(3, "station"), row(4, "crossing")]);
    search(&mut page, "run", "al", &[both], "");
    search(&mut page, "byAuthor", "alp", &[both, author], "");
    search(&mut page, "run", "alp", &[both], "");
    search(&mut page, "byAuthor", "alp", &[both, author], "");
}

#[test]
fn a_longer_query_can_match_whole_letters_that_the_shorter_one_did_not() {
    let rows = [row(1, "Cafe menu"), row(2, "Cafe\u{301} menu"), row(3, "Alpha\rOmega"), row(4, "Alpha\r\nOmega")];
    let bytes = document(MATCHES);
    let mut page = open(&bytes, &rows);
    for (query, at) in [("cafe", 0), ("cafe\u{301}", 1), ("alpha\r", 2), ("alpha\r\n", 3)] {
        search(&mut page, "run", query, &rows[at..=at], "");
    }
}

#[test]
fn a_repeated_search_uses_the_current_rows_and_their_order() {
    let first = row(1, "Docks west");
    let second = row(2, "Docks east");
    let other = row(3, "Market");
    let fillers = [4, 5, 6, 7].map(|id| row(id, "Harbor"));
    let with_fillers = |rows: [Row; 3]| [&rows[..], &fillers].concat();
    let bytes = document(MATCHES);
    let mut page = open(&bytes, &with_fillers([first, other, second]));
    let replace = |page: &mut Session<'_>, rows| {
        with_rows(&with_fillers(rows), |rows| page.step(&[Event::Set(ROWS, rows)])).unwrap();
    };
    search(&mut page, "run", "doc", &[first, second], "");
    replace(&mut page, [second, other, first]);
    search(&mut page, "run", "doc", &[second, first], "");

    let updated = row(3, "Docks central");
    let moved = row(1, "Market");
    replace(&mut page, [updated, second, moved]);
    search(&mut page, "run", "docks", &[updated, second], "");
}
