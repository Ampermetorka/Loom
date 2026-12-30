#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    controls::child_document::ChildValue,
    display::{Grid, HostWallpaper},
    document::{Document, decode},
    environment::Environment,
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        rows::{Rows, is_measured},
        tree::{Kind, ScrollState},
    },
    model::{SlotId, Trust},
    page::{HostPlacement, LoopPause, Page, Surface},
    session::{Event, HostRows, Input, Session},
};
use std::collections::BTreeSet;

const PRELUDE: &str = r#"state query = ""
state chats = []
state messages = []
func matches(text, q) = q == "" || contains(lower(text), q)
func at(text, q) = q == "" ? -1 : indexOf(lower(text), q)
func marked(text, q) = at(text, q) < 0 ? [["text": text]] : [
    ["text": substring(text, 0, at(text, q))],
    ["text": substring(text, at(text, q), at(text, q) + count(q)), "color": "accent"],
    ["text": substring(text, at(text, q) + count(q))]
]
"#;

const TYPING: &str = r#"state foundChats = []
state foundMessages = []
state marks = []
on run() {
    let q = lower(trim(query))
    foundChats = filter(chats, c => matches(c.title, q) || matches(c.text, q))
    foundMessages = filter(messages, m => matches(m.text, q))
    marks = map(foundMessages, m => marked(m.text, q))
}
Text("x")
"#;

const RESULTS: &str = r#"VStack(spacing: 0) {
    let q = lower(trim(query))
    let foundChats = filter(chats, c => matches(c.title, q) || matches(c.text, q))
    let foundMessages = filter(messages, m => matches(m.text, q))
    Text("\(count(foundChats) + count(foundMessages))")
    ScrollView {
        List(spacing: 0) {
            for c, i in foundChats key "c\(c.id)" {
                if i == 0 { Text("CHATS").sticky() }
                VStack(spacing: 2) {
                    Text(spans: marked(c.title, q)).lineLimit(1)
                    Text(spans: marked(c.text, q)).lineLimit(1)
                }.padding(v: c.tall ? 18 : 7)
            }
            for m, i in foundMessages key "m\(m.id)" {
                if i == 0 { Text("MESSAGES").sticky() }
                VStack(spacing: 2) {
                    Text(m.sender)
                    Text(spans: marked(m.text, q)).lineLimit(m.tall ? 3 : 1)
                }.padding(v: 8)
            }
        }
    }.grow().id("results")
}
"#;

const SIZE: Size = Size { width: 520., height: 1360. };

type Fields = Vec<(&'static str, Input<'static>)>;

#[derive(Default)]
struct Measurer {
    calls: usize,
}

impl AccessHost for Measurer {}

impl TextHost for Measurer {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        self.calls += 1;
        let ideal = (item.text.chars().count() * 7) as f64;
        let size = if width.is_finite() && ideal > width && width > 0. {
            Size { width, height: 16. * (ideal / width).ceil() }
        } else {
            Size { width: ideal, height: 16. }
        };
        TextAnswer { size, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

struct Screen {
    page: Box<Page<'static>>,
    host: Measurer,
}

fn slot(document: &Document<'_>, name: &str) -> usize {
    document.slots.iter().position(|s| document.constants.string(s.name) == Some(name)).unwrap()
}

fn rows(items: &[Fields]) -> Vec<Input<'_>> {
    items.iter().map(|fields| Input::Record(fields)).collect()
}

fn chat(id: i64, title: &'static str, text: &'static str) -> Fields {
    vec![("id", Input::Int(id)), ("title", Input::Text(title)), ("text", Input::Text(text))]
}

fn message(id: i64, text: &'static str) -> Fields {
    vec![("id", Input::Int(id)), ("text", Input::Text(text))]
}

impl Screen {
    fn open(source: &str, initial: &[(&str, Input<'_>)], eager: bool) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let initial: Vec<_> = initial.iter().map(|&(name, value)| (SlotId(slot(&document, name) as u32), value)).collect();
        let mut environment = Environment::default();
        environment.eager_rows = eager;
        let mut host = Measurer::default();
        let page = Page::prepare_hosted(
            &bytes,
            Trust::App,
            &initial,
            None,
            &[],
            environment,
            Surface::default(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            true,
            false,
            LoopPause::FollowWindow,
            &mut host,
        );
        Self { page: page.unwrap(), host }
    }

    fn typing(chats: &[Fields], messages: &[Fields]) -> Self {
        let initial = [("chats", Input::List(&rows(chats))), ("messages", Input::List(&rows(messages)))];
        let mut screen = Self::open(&format!("{PRELUDE}{TYPING}"), &initial, false);
        screen.search("");
        screen
    }

    fn results(eager: bool) -> Self {
        let text = |text: String| Input::Text(text.leak());
        let chats: Vec<Fields> = (0..600)
            .map(|i| {
                let title = if i % 17 == 0 { format!("Station Hall {i}") } else { format!("Chat {i} plaza") };
                let note = if i % 11 == 0 { "meet at the station".into() } else { format!("preview {i} coffee") };
                vec![("id", Input::Int(i)), ("title", text(title)), ("text", text(note)), ("tall", Input::Bool(i % 5 == 0))]
            })
            .collect();
        let messages: Vec<Fields> = (0..1600)
            .map(|i| {
                let note = if i % 9 == 0 {
                    format!("station coffee {i} with extra words that wrap")
                } else {
                    format!("message {i} later tonight")
                };
                let sender = text(format!("Sender {i}"));
                vec![("id", Input::Int(i)), ("sender", sender), ("text", text(note)), ("tall", Input::Bool(i % 4 == 0))]
            })
            .collect();
        let initial = [("chats", Input::List(&rows(&chats))), ("messages", Input::List(&rows(&messages)))];
        Self::open(&format!("{PRELUDE}{RESULTS}"), &initial, eager)
    }

    fn session(&self) -> &Session<'static> {
        self.page.session()
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        let slot = SlotId(slot(self.session().document(), name) as u32);
        self.page.with_session(|s| s.step(&[Event::Set(slot, value)])).unwrap();
    }

    fn search(&mut self, query: &str) {
        self.set("query", Input::Text(query));
        self.page.with_session(|s| s.step(&[Event::Handler("run", &[])])).unwrap();
    }

    fn value(&self, name: &str) -> ChildValue {
        let session = self.session();
        ChildValue::read(session.values(), session.state()[slot(session.document(), name)]).unwrap()
    }

    fn ids(&self, name: &str) -> Vec<i64> {
        let ChildValue::List(items) = self.value(name) else { panic!("{name} is no list") };
        let id = |item: &ChildValue| match item.field("id") {
            Some(&ChildValue::Int(id)) => id,
            other => panic!("{other:?} is no number"),
        };
        items.iter().map(id).collect()
    }

    fn marks(&self) -> Vec<ChildValue> {
        let ChildValue::List(items) = self.value("marks") else { panic!("the marks are no list") };
        items
    }

    fn texts(&self) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let items = shown.session.instances().iter().enumerate();
        items
            .filter(|(_, item)| item.kind == Kind::Text as u8)
            .map(|(at, _)| shown.layout.content(shown.session, at as u32).unwrap().0)
            .collect()
    }

    fn lists(&self) -> Vec<InstanceId> {
        let session = self.session();
        session.instances().iter().map(|i| i.identity).filter(|&id| session.lazy_rows(id).is_some()).collect()
    }

    fn counts(&self) -> Vec<u32> {
        self.lists().iter().map(|&list| self.session().lazy_rows(list).unwrap().0).collect()
    }

    fn built(&self, list: usize) -> Vec<(u32, InstanceId, ChildValue)> {
        let session = self.session();
        let at = session.instances().iter().position(|i| i.identity == self.lists()[list]).unwrap() as u32;
        let rows = session.instances().iter().filter(|i| i.parent == Some(at));
        let key = |value| ChildValue::read(session.values(), value).unwrap();
        rows.map(|i| (i.row_index.unwrap(), i.identity, key(i.row_key.unwrap()))).collect()
    }

    fn has_row(&self, list: usize, row: u32) -> bool {
        self.built(list).iter().any(|built| built.0 == row)
    }

    fn realized(&self) -> usize {
        (0..self.lists().len()).map(|list| self.built(list).len()).sum()
    }

    fn realized_keys(&self) -> BTreeSet<String> {
        let rows = (0..self.lists().len()).flat_map(|list| self.built(list));
        rows.map(|(_, _, key)| if let ChildValue::String(key) = key { key } else { panic!("{key:?} is no text") }).collect()
    }

    fn scroll_at(&self) -> usize {
        self.session().instances().iter().position(|i| i.kind == Kind::Scroll as u8).unwrap()
    }

    fn scroll(&self) -> &ScrollState {
        let layout = self.page.snapshot().unwrap().layout;
        layout.layout.tree.scroll(layout.element(self.scroll_at()).unwrap()).unwrap()
    }

    fn scroll_height(&self) -> f64 {
        let layout = self.page.snapshot().unwrap().layout;
        layout.layout.tree.n(layout.element(self.scroll_at()).unwrap()).frame.height
    }

    fn row_facts(&self, list: usize) -> &Rows {
        let layout = self.page.snapshot().unwrap().layout;
        let at = self.session().instances().iter().position(|i| i.identity == self.lists()[list]).unwrap();
        layout.layout.tree.rows(layout.element(at).unwrap())
    }

    fn lay_out(&mut self, viewport: Size, offset: Option<f64>) {
        let surface = Surface { viewport, grid: Grid { factor: 1., backing: 2. }, ..Surface::default() };
        let placement = HostPlacement {
            curve: None,
            heights: vec![],
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            margin: 250.,
            least_pass_limit: 16_384,
            measures_per_view: 64,
            fractional: false,
        };
        let previous = offset.map(|y| {
            let item = self.session().instances()[self.scroll_at()];
            let scroll = self.scroll();
            let place = [0., y, 0., 0., 0., f64::NAN];
            (item.node.0, Some(item.identity.0), place, scroll.elastic, scroll.sticks_to_bottom)
        });
        let opening = (false, 0, None);
        self.page.place_host_frames(&mut self.host, surface, placement, previous.as_slice(), vec![], opening).unwrap();
    }

    fn type_and_lay_out(&mut self, query: &str) {
        self.set("query", Input::Text(query));
        self.lay_out(SIZE, None);
    }

    fn visible_texts(&self) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let tree = &shown.layout.layout.tree;
        let items = shown.session.instances();
        let mut texts = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let frame = tree.n(shown.layout.element(at).unwrap()).frame;
            if item.kind != Kind::Text as u8 || frame.height <= 0. {
                continue;
            }
            let mut above = std::iter::successors(item.parent, |&at| items[at as usize].parent);
            let scroll = above.find(|&at| items[at as usize].kind == Kind::Scroll as u8);
            let (top, height) = scroll.map_or((frame.y, SIZE.height), |at| {
                let scroll = shown.layout.element(at as usize).unwrap();
                (frame.y - tree.offset(scroll).y, tree.n(scroll).frame.height)
            });
            if top + frame.height > 0. && top < height {
                texts.push(shown.layout.content(shown.session, at as u32).unwrap().0);
            }
        }
        texts
    }
}

fn plain(text: &str) -> ChildValue {
    ChildValue::List(vec![ChildValue::Record(vec![("text".into(), ChildValue::String(text.into()))])])
}

fn marked(start: &str, middle: &str, end: &str) -> ChildValue {
    let text = |text: &str| ("text".to_owned(), ChildValue::String(text.into()));
    let accent = ("color".to_owned(), ChildValue::String("accent".into()));
    ChildValue::List(vec![
        ChildValue::Record(vec![text(start)]),
        ChildValue::Record(vec![accent, text(middle)]),
        ChildValue::Record(vec![text(end)]),
    ])
}

#[test]
fn an_empty_query_keeps_every_record() {
    let page = Screen::typing(
        &[chat(1, "Alpha", "station coffee"), chat(2, "Beta", "hello")],
        &[message(1, "meet later"), message(2, "noop")],
    );
    assert_eq!(page.ids("foundChats"), [1, 2]);
    assert_eq!(page.ids("foundMessages"), [1, 2]);
    assert_eq!(page.marks(), [plain("meet later"), plain("noop")]);
}

#[test]
fn typing_letter_by_letter_and_deleting_finds_the_same_records() {
    let mut page = Screen::typing(
        &[chat(1, "Station Hall", "near the bridge"), chat(2, "Cafe", "weekly sync")],
        &[message(1, "the meeting moved"), message(2, "station coffee"), message(3, "plain text")],
    );
    for (query, chats, messages) in [
        ("s", &[1, 2][..], &[2][..]),
        ("st", &[1], &[2]),
        ("sta", &[1], &[2]),
        ("station", &[1], &[2]),
        ("st", &[1], &[2]),
        ("", &[1, 2], &[1, 2, 3]),
        ("MEET", &[], &[1]),
    ] {
        page.search(query);
        assert_eq!(page.ids("foundChats"), chats, "{query}");
        assert_eq!(page.ids("foundMessages"), messages, "{query}");
    }
}

#[test]
fn cyrillic_arabic_and_combined_letters_are_found_and_marked() {
    let records = [
        message(1, "ПРИВЕТ мир"),
        message(2, "привет завтра"),
        message(3, "عندما نلتقي"),
        message(4, "cafe\u{301} station"),
        message(5, "café Station"),
        message(6, "İstanbul"),
        message(7, "plain"),
    ];
    let mut page = Screen::typing(&[chat(1, "Olga", "нет совпадения")], &records);
    page.search("при");
    assert_eq!(page.ids("foundMessages"), [1, 2]);
    assert_eq!(page.marks(), [marked("", "ПРИ", "ВЕТ мир"), marked("", "при", "вет завтра")]);
    page.search("نلتقي");
    assert_eq!(page.ids("foundMessages"), [3]);
    assert_eq!(page.marks(), [marked("عندما ", "نلتقي", "")]);
    page.search("cafe");
    assert_eq!(page.ids("foundMessages"), []);
    page.search("station");
    assert_eq!(page.ids("foundMessages"), [4, 5]);
    assert_eq!(page.marks(), [marked("cafe\u{301} ", "station", ""), marked("café ", "Station", "")]);
    page.search("i");
    assert_eq!(page.ids("foundMessages"), [4, 5, 7]);
}

#[test]
fn a_mark_stands_where_the_lowercase_search_found_the_word() {
    for (text, query, mark) in [
        ("Hello Station", "sta", ["Hello ", "Sta", "tion"]),
        ("ПРИВЕТ мир", "ПРИ", ["", "ПРИ", "ВЕТ мир"]),
        ("  مرحبا بالعالم", "بالعالم", ["  مرحبا ", "بالعالم", ""]),
        ("e\u{301}clair", "clair", ["e\u{301}", "clair", ""]),
        ("A\u{301}\u{316} xyz", "xyz", ["A\u{301}\u{316} ", "xyz", ""]),
        ("Kelvin \u{212A}", "k", ["", "K", "elvin \u{212A}"]),
        ("station station", "station", ["", "station", " station"]),
    ] {
        let mut page = Screen::typing(&[], &[message(1, text)]);
        page.search(query);
        assert_eq!(page.marks(), [marked(mark[0], mark[1], mark[2])], "{text} / {query}");
    }
}

#[test]
fn the_shown_results_follow_the_query() {
    let source = r#"VStack {
    let q = lower(trim(query))
    let foundChats = filter(chats, c => matches(c.title, q) || matches(c.text, q))
    let foundMessages = filter(messages, m => matches(m.text, q))
    Text("\(count(foundChats) + count(foundMessages))")
    for c in foundChats key c.id {
        Text(spans: marked(c.title, q))
        Text(spans: marked(c.text, q))
    }
    for m in foundMessages key m.id {
        Text(spans: marked(m.text, q))
    }
}
"#;
    let accent = r#""color": "accent""#;
    let prelude = PRELUDE.replace(accent, &format!(r#"{accent}, "background": "accent@0.15", "backgroundPadding": 0"#));
    let chats = [chat(1, "Station Hall", "near the bridge"), chat(2, "Cafe", "weekly sync")];
    let messages = [message(1, "the meeting moved"), message(2, "ПРИВЕТ station"), message(3, "عندما نلتقي")];
    let initial = [("chats", Input::List(&rows(&chats))), ("messages", Input::List(&rows(&messages)))];
    let mut page = Screen::open(&format!("{prelude}{source}"), &initial, false);
    assert!(page.texts().contains(&"weekly sync".to_owned()));
    for query in ["s", "st", "station", "st", "", "при", "نلتقي"] {
        page.set("query", Input::Text(query));
    }
    assert_eq!(page.value("query"), ChildValue::String("نلتقي".into()));
    let texts = page.texts();
    assert!(texts.iter().any(|text| text.contains("نلتقي")));
    assert!(!texts.iter().any(|text| text.contains("weekly sync")));
}

#[test]
fn a_search_forgets_earlier_queries_and_replaced_records() {
    let mut page = Screen::typing(
        &[
            chat(1, "Station Alpha", "bridge meeting"),
            chat(2, "Alpha Cafe", "station coffee"),
            chat(3, "Привет чат", "йогой и и\u{306} утро"),
            chat(4, "Kelvin \u{212A}", "temperature"),
            chat(5, "Café", "cafe\u{301} sync"),
        ],
        &[
            message(1, "station coffee near bridge"),
            message(2, "weekly sync notes"),
            message(3, "ПРИВЕТ и йога"),
            message(4, "hello \u{212A} kelvin"),
        ],
    );
    for (query, chats, messages) in [
        ("a", &[1, 2, 4, 5][..], &[1][..]),
        ("al", &[1, 2], &[]),
        ("alp", &[1, 2], &[]),
        ("alph", &[1, 2], &[]),
        ("alpha", &[1, 2], &[]),
        ("al", &[1, 2], &[]),
        ("a", &[1, 2, 4, 5], &[1]),
        ("s", &[1, 2, 5], &[1, 2]),
        ("st", &[1, 2], &[1]),
        ("sta", &[1, 2], &[1]),
        ("stat", &[1, 2], &[1]),
        ("stati", &[1, 2], &[1]),
        ("statio", &[1, 2], &[1]),
        ("station", &[1, 2], &[1]),
        ("b", &[1], &[1]),
        ("br", &[1], &[1]),
        ("bri", &[1], &[1]),
        ("brid", &[1], &[1]),
        ("bridg", &[1], &[1]),
        ("bridge", &[1], &[1]),
        ("s", &[1, 2, 5], &[1, 2]),
        ("station", &[1, 2], &[1]),
        ("при", &[3], &[3]),
        ("прив", &[3], &[3]),
        ("й", &[3], &[3]),
        ("k", &[4], &[2, 4]),
        ("café", &[5], &[]),
        ("", &[1, 2, 3, 4, 5], &[1, 2, 3, 4]),
    ] {
        page.search(query);
        assert_eq!(page.ids("foundChats"), chats, "chats for {query}");
        assert_eq!(page.ids("foundMessages"), messages, "messages for {query}");
    }

    let north = vec![("id", Input::Int(11)), ("title", Input::Text("Harbor North")), ("text", Input::Int(99))];
    page.set("chats", Input::List(&rows(&[chat(10, "Harbor", "ferry pier"), north])));
    for (query, chats) in [("harbor", &[10, 11][..]), ("harbors", &[]), ("harbor", &[10, 11]), ("ferry", &[10]), ("", &[10, 11])] {
        page.search(query);
        assert_eq!(page.ids("foundChats"), chats, "{query}");
    }
}

#[test]
fn a_filter_written_in_place_finds_the_same_rows() {
    let source = r#"state q = ""
state rows = []
state outLower = []
state outRaw = []
on run() {
    outLower = filter(rows, r => q == "" || contains(lower(r.text), q))
    outRaw = filter(rows, r => q == "" || contains(r.text, q))
}
Text("x")
"#;
    let items = [message(1, "Station Hall"), message(2, "station hall"), message(3, "Привет")];
    let mut page = Screen::open(source, &[("rows", Input::List(&rows(&items)))], false);
    for (query, lower, raw) in [
        ("s", &[1, 2][..], &[2][..]),
        ("st", &[1, 2], &[2]),
        ("station", &[1, 2], &[2]),
        ("st", &[1, 2], &[2]),
        ("S", &[], &[1]),
        ("St", &[], &[1]),
        ("при", &[3], &[]),
        ("", &[1, 2, 3], &[1, 2, 3]),
    ] {
        page.set("q", Input::Text(query));
        page.page.with_session(|s| s.step(&[Event::Handler("run", &[])])).unwrap();
        assert_eq!(page.ids("outLower"), lower, "lower {query}");
        assert_eq!(page.ids("outRaw"), raw, "raw {query}");
    }
}

#[test]
fn a_mark_without_padding_only_repaints_its_text() {
    let mut page = Screen::open("state spans = [[\"text\": \"Station Hall\"]]\nText(spans: spans).id(\"t\")", &[], false);
    let text = |text| ("text", Input::Text(text));
    let accent = ("color", Input::Text("accent"));
    let mark = |padding| [text("Sta"), accent, ("background", Input::Text("accent@0.15")), ("backgroundPadding", Input::Int(padding))];
    let mut only_repaints = |spans: &[Input<'_>]| {
        let revision = page.session().revision();
        page.session().host_changes(None);
        page.set("spans", Input::List(spans));
        let session = page.session();
        assert_eq!(session.instances().len(), 1);
        let (changed, only_paint) = session.host_changes(Some(revision)).unwrap();
        assert_eq!(changed, [0]);
        only_paint
    };
    let hall = [text("tion Hall")];
    assert!(only_repaints(&[Input::Record(&mark(0)), Input::Record(&hall)]));
    assert!(!only_repaints(&[Input::Record(&mark(2)), Input::Record(&hall)]));
    only_repaints(&[Input::Record(&[text("عندما نلتقي")])]);
    assert!(!only_repaints(&[Input::Record(&[text("عندما ")]), Input::Record(&[text("نلتقي"), accent])]));
}

#[test]
fn built_rows_follow_their_keys_when_the_results_change() {
    let source = r#"state items = []
ScrollView {
    LazyVStack {
        for item in items key "c\(item.id)" {
            Text(item.title)
        }
    }
}
"#;
    let row = |id, title| vec![("id", id), ("title", Input::Text(title))];
    let items = [
        row(Input::Int(1), "One"),
        row(Input::Text("042"), "LeadingZero"),
        row(Input::Int(42), "FortyTwo"),
    ];
    let mut page = Screen::open(source, &[("items", Input::List(&rows(&items)))], false);
    let list = page.lists()[0];
    let node = page.session().instances().iter().find(|i| i.identity == list).unwrap().node.0;
    for row in 0..3 {
        let built = HostRows::sparse(node, (0..=row).collect()).unwrap();
        page.page.project_changes(vec![built], Some(list)).unwrap();
    }
    let old: Vec<_> = page.built(0).iter().map(|row| row.1).collect();
    assert_eq!(old.len(), 3);

    let items = [
        row(Input::Int(99), "Inserted"),
        row(Input::Int(42), "FortyTwoUpdated"),
        row(Input::Text("042"), "LeadingZeroUpdated"),
    ];
    page.set("items", Input::List(&rows(&items)));
    assert_eq!(page.lists(), [list]);
    assert_eq!(page.counts(), [3]);
    let built: Vec<_> = page.built(0).iter().map(|row| (row.0, row.1)).collect();
    assert_eq!(built, [(1, old[2]), (2, old[1])]);
}

#[test]
fn a_page_without_lazy_rows_builds_every_result() {
    let page = Screen::results(true);
    assert!(page.session().instances().len() > 8_000);
    assert!(page.lists().is_empty());
}

#[test]
fn a_keystroke_builds_only_the_visible_results() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    assert_eq!(page.counts(), [600, 1600]);
    assert!(page.realized() < 90);
    assert!(!page.has_row(0, 400));
    assert!(!page.has_row(1, 1599));

    page.type_and_lay_out("s");
    assert!(page.realized() < 90);
    assert!(page.realized() > 8);
    assert!(!page.has_row(0, 300));

    page.type_and_lay_out("station");
    assert!(page.realized() < 90);
    assert!(!page.realized_keys().is_empty());
}

#[test]
fn filtering_a_scrolled_page_keeps_the_window_small() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    page.lay_out(SIZE, Some(8_000.));
    assert!(page.realized() < 100);
    let before = page.host.calls;
    page.type_and_lay_out("sta");
    assert!(page.realized() < 100);
    assert!(page.host.calls - before < 220);
    assert!(page.scroll().offset.y > 0.);
}

#[test]
fn the_scroll_height_stays_close_to_a_full_layout() {
    let mut lazy = Screen::results(false);
    let mut full = Screen::results(true);
    let height = |page: &Screen| page.scroll().content.height;
    lazy.lay_out(SIZE, None);
    full.lay_out(SIZE, None);
    assert!(height(&lazy) > SIZE.height);
    assert!((height(&lazy) - height(&full)).abs() <= height(&full) * 0.2);
    lazy.type_and_lay_out("station");
    full.type_and_lay_out("station");
    assert!(height(&lazy) > SIZE.height);
    assert!((height(&lazy) - height(&full)).abs() <= (height(&full) * 0.2).max(80.));
}

#[test]
fn scrolling_down_after_filtering_builds_later_rows() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    page.type_and_lay_out("s");
    let first = page.realized_keys();
    let end = (page.scroll().content.height - page.scroll_height()).max(0.);
    page.lay_out(SIZE, Some(end.min(6_000.)));
    let later = page.realized_keys();
    assert!(!later.is_empty());
    assert_ne!(first, later);
    assert!(page.realized() < 100);
    assert!(page.scroll().content.height > page.scroll_height());
}

#[test]
fn no_results_leave_an_empty_scroll_and_an_empty_query_fills_it_again() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    page.type_and_lay_out("zzzz-no-hit");
    assert_eq!(page.counts(), [0, 0]);
    assert_eq!(page.realized(), 0);
    assert!(page.scroll().content.height.abs() <= 1.);

    page.type_and_lay_out("");
    assert_eq!(page.counts(), [600, 1600]);
    assert!(page.realized() < 90);
    assert!(page.scroll().content.height > 10_000.);
    assert!(!page.visible_texts().is_empty());
}

#[test]
fn fast_typing_and_deleting_keeps_the_window_small() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    for query in ["s", "st", "sta", "stat", "station", "stati", "st", "s", "", "m", "me", "meet", ""] {
        page.type_and_lay_out(query);
        assert!(page.realized() < 90, "{query}");
        assert!(page.counts().iter().sum::<u32>() > 0, "{query}");
    }
    assert_eq!(page.counts()[0], 600);
}

#[test]
fn a_resized_viewport_keeps_its_results_and_its_height() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    page.type_and_lay_out("meet");
    let tall = page.realized();
    page.lay_out(Size { width: 520., height: 640. }, None);
    assert!(page.realized() < 70);
    assert!(page.realized() <= tall + 8);
    page.lay_out(SIZE, None);
    assert!(page.realized() < 90);
    assert!(page.scroll().content.height > 400.);
    assert!(!page.visible_texts().is_empty());
}

#[test]
fn results_of_different_heights_stay_in_a_small_window() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    let heights = page.row_facts(0).heights.iter().copied().filter(|&height| is_measured(height));
    assert!(heights.map(|height| height.round() as i64).collect::<BTreeSet<_>>().len() > 1);
    page.type_and_lay_out("plaza");
    assert!(page.realized() < 90);
    assert!(!page.has_row(0, page.counts()[0] - 1));
}

#[test]
fn the_visible_results_match_a_full_layout() {
    let mut lazy = Screen::results(false);
    let mut full = Screen::results(true);
    lazy.lay_out(SIZE, None);
    full.lay_out(SIZE, None);
    for query in ["", "s", "station", "meet", ""] {
        lazy.type_and_lay_out(query);
        full.type_and_lay_out(query);
        let (some, all) = (lazy.visible_texts(), full.visible_texts());
        assert!(!some.is_empty(), "{query}");
        assert_eq!(some[..some.len().min(6)], all[..all.len().min(6)], "{query}");
    }
}

#[test]
fn a_keystroke_measures_no_more_than_the_viewport() {
    let mut page = Screen::results(false);
    page.lay_out(SIZE, None);
    page.lay_out(SIZE, Some(4_000.));
    page.lay_out(SIZE, Some(0.));
    let mut most = 0;
    for query in ["s", "st", "sta", "station", ""] {
        let before = page.host.calls;
        page.type_and_lay_out(query);
        most = most.max(page.host.calls - before);
        assert!(page.realized() < 90, "{query}");
    }
    assert!(most < 220);
    assert!(most > 10);
}
