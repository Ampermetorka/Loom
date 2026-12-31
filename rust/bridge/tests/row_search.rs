#![forbid(unsafe_code)]

use loom_compiler::{
    Options,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    access::AccessHost,
    controls::child_document::ChildValue,
    display::{Grid, HostWallpaper},
    environment::Environment,
    host::{Binding, Kind as Call, PureHost},
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::Kind,
    },
    model::{SlotId, Trust, Value},
    page::{HostPlacement, LoopPause, Page, Surface},
    session::{Event, HostRows, Input, Session},
    values::{Result, STRING_BYTES, Values},
};
use std::sync::Mutex;

const ID: u16 = 48;
const REFERENCE: &str = include_str!("../../../Tests/Fixtures/reveal-rows.txt");

struct Measurer;

impl AccessHost for Measurer {}

impl TextHost for Measurer {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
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

struct Sections {
    cells: &'static [Input<'static>],
    reads: Mutex<Vec<i64>>,
}

impl Sections {
    fn new(cells: &'static [Input<'static>]) -> &'static Self {
        Box::leak(Box::new(Self { cells, reads: Mutex::default() }))
    }

    fn take_reads(&self) -> Vec<i64> {
        std::mem::take(&mut self.reads.lock().unwrap())
    }
}

impl PureHost for Sections {
    fn reply(&self, name: &str, _: Values<'_>, args: &[Value]) -> Result<Option<Input<'_>>> {
        let section = if let Some(&Value::Int(section)) = args.first() { section } else { -1 };
        self.reads.lock().unwrap().push(section);
        Ok(Some(if name == "probe.title" { Input::Text("title") } else { Input::List(self.cells) }))
    }
}

struct Screen {
    page: Box<Page<'static>>,
    choice: Option<usize>,
}

fn libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    let functions = ["title", "cells"].map(|name| {
        format!(r#"{{"name": "{name}", "kind": "pure", "access": "public", "parameters": ["section"], "summary": ""}}"#)
    });
    let manifest = format!(r#"{{"name": "probe", "summary": "", "functions": [{}]}}"#, functions.join(","));
    libraries.declare(Library::from_json(&manifest).unwrap());
    libraries
}

fn document(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap_or_else(|_| panic!("{source}")).document.encoded().unwrap()
}

impl Screen {
    fn open(bytes: &[u8], trust: Trust, initial: &[(SlotId, Input<'_>)], sections: Option<&'static Sections>) -> Self {
        let binding = |name| Binding { name, kind: Call::Pure, access: Trust::Untrusted, min_arguments: 1, max_arguments: 1, replies: &[] };
        let bindings = [binding("probe.title"), binding("probe.cells")];
        let mut environment = Environment::default();
        if let Some(sections) = sections {
            environment = environment.with_pure_host(sections);
        }
        let page = Page::prepare_hosted(
            bytes,
            trust,
            initial,
            None,
            if sections.is_some() { &bindings } else { &[] },
            environment,
            Surface::default(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            LoopPause::FollowWindow,
            &mut Measurer,
        );
        Self { page: page.unwrap(), choice: None }
    }

    fn lay_out(&mut self, width: f64, height: f64) {
        let surface = Surface { viewport: Size { width, height }, grid: Grid { factor: 1., backing: 2. }, ..Surface::default() };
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
        self.page.place_host_frames(&mut Measurer, surface, placement, &[], vec![], (false, 0, None)).unwrap();
        let layout = self.page.snapshot().unwrap().layout;
        let tree = &layout.layout.tree;
        let root = layout.element(0).unwrap();
        self.choice = (tree.n(root).kind == Kind::Fits)
            .then(|| tree.children(root).iter().position(|&child| child == tree.chosen(root)).unwrap());
    }

    fn session(&self) -> &Session<'static> {
        self.page.session()
    }

    fn set(&mut self, slot: SlotId, value: Input<'_>) {
        self.page.with_session(|s| s.step(&[Event::Set(slot, value)])).unwrap();
    }

    fn lists(&self) -> Vec<InstanceId> {
        let session = self.session();
        let ids = session.instances().iter().map(|i| i.identity);
        let mut lists: Vec<_> = ids.filter(|&id| session.lazy_rows(id).is_some()).collect();
        lists.sort_by_key(|list| list.0);
        lists
    }

    fn position(&self, id: InstanceId) -> Option<usize> {
        self.session().instances().iter().position(|i| i.identity == id)
    }

    fn is_inactive(&self, list: InstanceId) -> bool {
        let Some(choice) = self.choice else { return false };
        let items = self.session().instances();
        let mut pages = items.iter().enumerate().filter(|(_, i)| i.parent == Some(0)).map(|(at, _)| at);
        let chosen = pages.nth(choice).unwrap();
        let mut at = self.position(list).unwrap();
        while items[at].parent != Some(0) {
            at = items[at].parent.unwrap() as usize;
        }
        at != chosen
    }

    fn built(&self, list: InstanceId) -> Vec<u32> {
        let at = self.position(list).unwrap() as u32;
        let rows = self.session().instances().iter().filter(|i| i.parent == Some(at));
        let mut rows: Vec<_> = rows.map(|i| i.row_index.unwrap()).collect();
        rows.sort_unstable();
        rows
    }

    fn built_rows(&self) -> Vec<Vec<u32>> {
        self.lists().into_iter().map(|list| self.built(list)).collect()
    }

    fn show(&mut self, list: InstanceId, rows: Vec<u32>) {
        let node = self.session().instances()[self.position(list).unwrap()].node.0;
        self.page.project_changes(vec![HostRows::sparse(node, rows).unwrap()], Some(list)).unwrap();
    }

    fn realize(&mut self, list: InstanceId, row: u32) {
        if self.session().lazy_rows(list).is_some_and(|(count, _)| row < count) {
            let mut rows = self.built(list);
            if !rows.contains(&row) {
                rows.push(row);
                self.show(list, rows);
            }
        }
    }

    fn unrealize(&mut self, list: InstanceId, row: u32) {
        let mut rows = self.built(list);
        rows.retain(|&built| built != row);
        self.show(list, rows);
    }

    fn move_row(&mut self, list: InstanceId, from: u32, to: u32) {
        let Some(instance) = self.position(list) else { return };
        let count = self.session().lazy_rows(list).map_or(0, |(count, _)| count);
        if from != to && from.max(to) < count {
            let instance = instance as u32;
            self.page
                .with_session(|s| {
                    s.step(&[Event::Reorder { instance, from, to }])?;
                    s.release_display_order(list);
                    Ok(())
                })
                .unwrap();
        }
    }

    fn realize_row(&mut self, id: &str) -> Option<(InstanceId, u32)> {
        let lists = self.lists();
        self.realize_row_in(&lists, id)
    }

    fn realize_row_in(&mut self, lists: &[InstanceId], id: &str) -> Option<(InstanceId, u32)> {
        for inactive in [false, true] {
            for &list in lists {
                if self.is_inactive(list) != inactive {
                    continue;
                }
                if let Some(row) = self.page.with_session(|s| s.row_with_id(list, id)).unwrap() {
                    self.realize(list, row);
                    return Some((list, row));
                }
            }
        }
        None
    }

    fn key(&self, row: Option<(InstanceId, u32)>) -> Option<ChildValue> {
        let (list, row) = row?;
        let at = self.position(list).unwrap() as u32;
        let session = self.session();
        let item = session.instances().iter().find(|i| i.parent == Some(at) && i.row_index == Some(row)).unwrap();
        Some(ChildValue::read(session.values(), item.row_key.unwrap()).unwrap())
    }

    fn place(&self, row: Option<(InstanceId, u32)>) -> Option<(usize, u32)> {
        row.map(|(list, row)| (self.lists().iter().position(|&id| id == list).unwrap(), row))
    }

    fn ids(&self) -> Vec<String> {
        let session = self.session();
        let mut ids = Vec::new();
        for item in session.instances() {
            let props = item.properties.slice(session.properties()).unwrap();
            if let Some(id) = props.iter().rfind(|p| p.key == ID && p.value != Value::Null) {
                ids.push(session.values().text(id.value).unwrap());
            }
        }
        ids.retain(|id| !id.is_empty());
        ids
    }
}

#[test]
fn a_nested_search_uses_the_displayed_items() {
    let bytes = document(
        r#"
        import probe
        List {
            for section in range(5) key section {
                LazyGrid(columns: 1) {
                    for item in probe.cells(section) key item { Text(item).id("item-" + item) }
                }
            }
        }
        "#,
    );
    let sections = Sections::new(&[Input::Text("first"), Input::Text("second")]);
    let mut page = Screen::open(&bytes, Trust::App, &[], Some(sections));
    let outer = page.lists()[0];
    page.realize(outer, 3);
    let inner = page.lists().into_iter().find(|&list| list != outer).unwrap();
    assert_eq!(sections.take_reads(), [3]);
    let row = page.realize_row_in(&[inner], "item-second");
    assert_eq!(page.key(row), Some(ChildValue::String("second".into())));
    assert_eq!(sections.take_reads(), []);
}

#[test]
fn a_jump_to_a_far_row_reads_no_cells_of_the_rows_before_it() {
    for id in [r#""a." + section + "." + item"#, r#""a.\(section).\(item)""#, "start + item", r#"mark + section + "." + str(item)"#] {
        let source = r#"
            import probe
            state mark = "a."
            state sections = range(50)
            component Cell(section, start, item) {
                let cell = ID
                Text(item).id(cell)
            }
            List {
                for section in sections key section {
                    let start = "a." + section + "."
                    VStack {
                        Text("Header").id("header")
                        if probe.title(section) != "" { Text("Title").id("title." + probe.title(section)) }
                        LazyGrid(columns: 1) {
                            for line in range(3) key line {
                                HStack {
                                    for item in probe.cells(section) key item { Cell(section: section, start: start, item: item) }
                                    if line == 2 { Text("More").id("more.\(section)") }
                                }
                            }
                        }
                    }.id("set_" + section)
                }
            }
        "#;
        let bytes = document(&source.replace("ID", id));
        let sections = Sections::new(&[Input::Text("1"), Input::Text("2"), Input::Text("3")]);
        let mut page = Screen::open(&bytes, Trust::App, &[], Some(sections));
        sections.take_reads();
        let row = page.realize_row("set_40");
        assert_eq!(page.key(row), Some(ChildValue::Int(40)), "{id}");
        assert!(sections.take_reads().iter().all(|&section| section == 40), "{id}");
        assert_eq!(page.realize_row("none"), None, "{id}");
        assert_eq!(sections.take_reads(), [], "{id}");
        let row = page.realize_row("a.30.2");
        assert_eq!(page.key(row), Some(ChildValue::Int(30)), "{id}");
        let reads = sections.take_reads();
        assert!(!reads.is_empty() && reads.iter().all(|&section| section == 30), "{id}");
    }
}

#[test]
fn a_search_that_can_skip_nothing_reads_no_more_than_before() {
    for (id, cells, more) in [(r#"row.kind + "." + cell"#, 1, 0), (r#"mark + "." + cell"#, 3, 1)] {
        let bytes = document(&format!(
            r#"state mark = "k"
            state rows = []
            List {{ for row in rows key row.key {{ VStack {{ for cell in range({cells}) key cell {{ Text("Cell").id({id}) }} }} }} }}"#
        ));
        let rows: Vec<_> = (0..20).map(|key| [("key", Input::Int(key)), ("kind", Input::Text("k"))]).collect();
        let rows: Vec<_> = rows.iter().map(|row| Input::Record(row)).collect();
        let [app, untrusted] = [Trust::App, Trust::Untrusted].map(|trust| {
            let mut page = Screen::open(&bytes, trust, &[(SlotId(1), Input::List(&rows))], None);
            let before = page.session().evaluations();
            assert_eq!(page.realize_row("k.none"), None, "{id}");
            page.session().evaluations() - before
        });
        assert_eq!(app, untrusted + more, "{id}");
    }
}

#[test]
fn an_id_that_loses_or_changes_its_start_is_found() {
    use Input::{Int, Null, Text};
    let key = |asked: &str, id: &str, start: Input<'_>, cells: &[Input<'_>]| {
        let bytes = document(&format!(
            r#"state rows = []
            List {{ for row in rows key row.key {{ VStack {{ for cell in row.cells {{ VStack {{ Text("Cell").id({id}) }}.id("fixed") }} }} }} }}"#
        ));
        let rows = [
            [("key", Int(0)), ("start", Text("other")), ("cells", Input::List(&[Text("1"), Text("2")]))],
            [("key", Int(1)), ("start", start), ("cells", Input::List(cells))],
        ];
        let rows = rows.each_ref().map(|row| Input::Record(row));
        let mut page = Screen::open(&bytes, Trust::App, &[(SlotId(0), Input::List(&rows))], None);
        let row = page.realize_row(asked);
        page.key(row)
    };
    let long = "s".repeat(STRING_BYTES - 2);
    let numbers = [Text("1"), Text("2")];
    for (asked, id, start, cells, expected) in [
        ("x2", r#""a." + row.start + "." + cell"#, Text(&long), &[Text("x1"), Text("x2")], Some(1)),
        ("2", r#""a." + row.start + cell + cell"#, Text(&long), &numbers, Some(1)),
        ("K2", "row.start + cell", Text("\u{212A}"), &numbers, Some(1)),
        ("\u{E9}2", "row.start + cell", Text("e"), &[Text("1"), Text("\u{301}2")], Some(1)),
        ("\u{E9}2", r#""e" + cell"#, Null, &[Text("1"), Text("\u{301}2")], Some(1)),
        ("3", "row.start + cell", Int(1), &[Int(1), Int(2)], Some(1)),
        ("2", "row.start + cell", Null, &numbers, Some(1)),
        ("", "row.start + cell", Text(""), &[Text("1"), Text("")], Some(1)),
        ("", r#""a" + row.start + cell"#, Text(&long), &[Text("1"), Text("22")], Some(1)),
        ("true", "row.start == cell", Text("a"), &[Text("b"), Text("a")], Some(1)),
        ("true2", r#"(row.start == (cell == "1" ? "x" : "a")) + cell"#, Text("a"), &numbers, Some(1)),
        ("fixed", r#""a." + row.start + cell"#, Text("b"), &numbers, Some(0)),
        ("other2", "row.start + cell", Text("other"), &numbers, Some(0)),
        ("other3", "row.start + cell", Text("other"), &numbers, None),
    ] {
        assert_eq!(key(asked, id, start, cells), expected.map(ChildValue::Int), "{asked:?} in {id}");
    }
}

struct Random {
    seed: u64,
    names: usize,
}

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.seed >> 33) % count as u64) as usize
    }

    fn pick<T: Clone>(&mut self, values: &[T]) -> T {
        values[self.below(values.len())].clone()
    }

    fn name(&mut self, kind: &str) -> String {
        self.names += 1;
        format!("{kind}{}", self.names)
    }

    fn id(&mut self, records: &[String], texts: &[String]) -> String {
        let start = self.pick(&["a.", "u.", "a", "set_", "e", "\u{212A}", ""]);
        let one = self.pick(records);
        let other = self.pick(records);
        let mut forms = vec![
            format!(r#""{start}1""#),
            format!("{one}.id"),
            format!("{one}.n"),
            format!(r#""{start}" + {one}.id"#),
            format!(r#""{start}\({one}.id)""#),
            format!(r#""{start}" + {one}.id + "." + {other}.id"#),
            format!(r#""\({one}.id).\({other}.id)""#),
            format!("mark + {one}.id"),
            format!("mark + {one}.id + {other}.id"),
            format!("dotted({one}.id, {other}.id)"),
            format!(r#"({one}.flag ? "{start}1" : {other}.id)"#),
            format!(r#""{start}" + ({one}.flag ? {other}.id : "1")"#),
            format!("({one}.missing ?? {other}.id)"),
            format!(r#"str({one}.n) + "." + {other}.id"#),
            format!("{one}.n + {other}.n"),
            format!(r#""{start}" + dotted({one}.id, {other}.n)"#),
        ];
        for text in texts {
            forms.extend([text.clone(), format!(r#""{start}" + {text}"#), format!(r#"{text} + "." + {one}.id"#)]);
        }
        self.pick(&forms)
    }

    fn block(&mut self, depth: usize, records: &[String], texts: &[String]) -> String {
        let with = |items: &[String], item: &String| [items, std::slice::from_ref(item)].concat();
        let mut texts = texts.to_vec();
        let mut lines = Vec::new();
        for _ in 0..=self.below(3) {
            match self.below(if depth == 0 { 4 } else { 11 }) {
                0 | 1 => lines.push(format!(r#"Text("x").id({})"#, self.id(records, &texts))),
                2 | 3 => {
                    let text = self.name("text");
                    lines.push(format!("let {text} = {}", self.id(records, &texts)));
                    texts.push(text);
                }
                4 => {
                    let content = self.block(depth - 1, records, &texts);
                    lines.push(format!("VStack {{\n{content}\n}}.id({})", self.id(records, &texts)));
                }
                5 => lines.push(format!("HStack {{\n{}\n}}", self.block(depth - 1, records, &texts))),
                6 | 7 => {
                    let flag = format!("{}.flag", self.pick(records));
                    let number = format!("{}.n > 1", self.pick(records));
                    let id = format!(r#"{} == "a.1""#, self.id(records, &texts));
                    let condition = self.pick(&[flag, number, id]);
                    let yes = self.block(depth - 1, records, &texts);
                    let no = self.block(depth - 1, records, &texts);
                    lines.push(format!("if {condition} {{\n{yes}\n}} else {{\n{no}\n}}"));
                }
                8 => {
                    let at = self.name("at");
                    let count = self.pick(records);
                    let content = self.block(depth - 1, records, &with(&texts, &at));
                    lines.push(format!("for {at} in range({count}.n) key {at} {{\n{content}\n}}"));
                }
                9 => {
                    let cell = self.name("cell");
                    let at = self.name("at");
                    let cells = self.pick(records);
                    let content = self.block(depth - 1, &with(records, &cell), &with(&texts, &at));
                    lines.push(format!("LazyGrid(columns: 2) {{\nfor {cell}, {at} in {cells}.cells key {cell}.key {{\n{content}\n}}\n}}"));
                }
                _ => {
                    let cell = self.name("cell");
                    let cells = self.pick(records);
                    let content = self.block(depth - 1, &with(records, &cell), &texts);
                    lines.push(format!("for {cell} in {cells}.cells key {cell}.key {{\n{content}\n}}"));
                }
            }
        }
        lines.push(r#"Text("end")"#.into());
        lines.join("\n")
    }

    fn list(&mut self) -> String {
        let section = self.name("section");
        let at = self.name("at");
        let items = self.pick(&["sections", "sections", "filter(sections, x => x.flag)", "sortBy(sections, x => x.n)"]);
        let depth = 2 + self.below(2);
        let content = self.block(depth, std::slice::from_ref(&section), std::slice::from_ref(&at));
        let pinned = self.pick(&[String::new(), format!(".section({section}.flag).sticky()")]);
        let kind = self.pick(&["List", "LazyGrid(columns: 2)"]);
        format!("ScrollView {{\n{kind} {{\nfor {section}, {at} in {items} key {section}.key {{\nVStack {{\n{content}\n}}{pinned}\n}}\n}}\n}}")
    }

    fn record(&mut self, key: usize, depth: usize) -> Record {
        use Input::{Bool, Int, Null, Text};
        let ids = [
            "", "a", "a.", "1", "a.1", "u.", "u.1", ".", "e", "\u{301}1", "\u{E9}1", "\u{212A}", "K", "set_1",
        ];
        let ids: Vec<_> = ids.map(Text).into_iter().chain([Null, Int(1), Int(2), Bool(true)]).collect();
        let count = if depth == 0 { 0 } else { self.below(4) };
        let cells = (0..count).map(|key| self.record(key, depth - 1)).collect();
        Record { key, id: self.pick(&ids), n: self.below(3), flag: self.below(2) == 0, cells }
    }

    fn records(&mut self) -> Vec<Record> {
        (0..COUNT).map(|key| self.record(key, 2)).collect()
    }
}

struct Record {
    key: usize,
    id: Input<'static>,
    n: usize,
    flag: bool,
    cells: Vec<Record>,
}

const COUNT: usize = 12;

fn with_records<T>(records: &[Record], run: &mut dyn FnMut(Input<'_>) -> T) -> T {
    fn collect<T>(left: &[Record], done: &mut Vec<Input<'_>>, run: &mut dyn FnMut(&[Input<'_>]) -> T) -> T {
        let Some((record, rest)) = left.split_first() else { return run(done) };
        with_records(&record.cells, &mut |cells| {
            let fields = [
                ("key", Input::Int(record.key as i64)),
                ("id", record.id),
                ("n", Input::Int(record.n as i64)),
                ("flag", Input::Bool(record.flag)),
                ("cells", cells),
            ];
            let mut done = done.clone();
            done.push(Input::Record(&fields));
            collect(rest, &mut done, run)
        })
    }
    collect(records, &mut Vec::new(), &mut |items| run(Input::List(items)))
}

#[test]
fn random_lists_give_the_row_of_the_search_that_reads_every_id() {
    let mut random = Random { seed: 7, names: 0 };
    let others = ["", "a", "a.1", "u.1", "set_1", "K", "\u{E9}1", "none"].map(str::to_owned);
    let mut reference = REFERENCE.split_whitespace().map(|row| row.parse::<i64>().unwrap());
    let (mut found, mut missing, mut evaluations) = (0, 0, [0, 0]);
    for _ in 0..150 {
        let views = if random.below(2) == 0 {
            random.list()
        } else {
            let first = random.list();
            format!("ViewThatFits {{\n{first}.frame(width: 600)\n{}\n}}", random.list())
        };
        let source = format!("state sections = []\nstate mark = \"a.\"\nfunc dotted(a, b) = a + \".\" + b\n{views}");
        let bytes = document(&source);
        let mut sections = random.records();
        let mut mark = "a.";
        let open = |trust, sections: &[Record], mark| {
            with_records(sections, &mut |sections| {
                let mut page = Screen::open(&bytes, trust, &[(SlotId(0), sections), (SlotId(1), Input::Text(mark))], None);
                page.lay_out(200., 30.);
                page
            })
        };
        let every_id = |sections: &[Record], mark| {
            let mut whole = open(Trust::App, sections, mark);
            for _ in 0..4 {
                for list in whole.lists() {
                    for row in 0..whole.session().lazy_rows(list).map_or(0, |(count, _)| count) {
                        whole.realize(list, row);
                    }
                }
            }
            whole.ids()
        };
        let mut pages = [Trust::App, Trust::Untrusted].map(|trust| open(trust, &sections, mark));
        for row in [(); 4].map(|_| random.below(COUNT) as u32) {
            for page in &mut pages {
                for list in page.lists() {
                    page.realize(list, row);
                }
            }
        }
        let mut known = [&others[..], &every_id(&sections, mark)].concat();
        for _ in 0..12 {
            match random.below(8) {
                0 => {
                    let from = random.below(COUNT) as u32;
                    let to = random.below(COUNT) as u32;
                    for page in &mut pages {
                        for list in page.lists() {
                            page.move_row(list, from, to);
                        }
                    }
                }
                1 => {
                    if random.below(2) == 0 {
                        mark = random.pick(&["u.", "a", ""]);
                        pages.iter_mut().for_each(|page| page.set(SlotId(1), Input::Text(mark)));
                    } else {
                        sections = random.records();
                        pages.iter_mut().for_each(|page| with_records(&sections, &mut |rows| page.set(SlotId(0), rows)));
                    }
                    known = [&others[..], &every_id(&sections, mark)].concat();
                }
                _ => {}
            }
            assert_eq!(pages[0].ids(), pages[1].ids(), "{source}");
            let mut asked = if random.below(3) == 0 { random.pick(&others) } else { random.pick(&known) };
            if random.below(6) == 0 {
                asked.push('1');
            }
            let before = pages.each_ref().map(|page| page.session().evaluations());
            let rows = pages.each_mut().map(|page| page.realize_row(&asked));
            let after = pages.each_ref().map(|page| page.session().evaluations());
            let places = [pages[0].place(rows[0]), pages[1].place(rows[1])];
            let expected = places[1].map_or(-1, |(list, row)| (list * COUNT) as i64 + i64::from(row));
            assert_eq!(reference.next(), Some(expected), "{asked:?}\n{source}");
            assert_eq!(places[0], places[1], "{asked:?}\n{source}");
            assert_eq!(pages[0].built_rows(), pages[1].built_rows(), "{asked:?}\n{source}");
            if places[1].is_none() {
                missing += 1;
                for (sum, (after, before)) in evaluations.iter_mut().zip(after.into_iter().zip(before)) {
                    *sum += after - before;
                }
                continue;
            }
            found += 1;
            if random.below(3) > 0 {
                for (page, row) in pages.iter_mut().zip(rows) {
                    let (list, row) = row.unwrap();
                    page.unrealize(list, row);
                }
            }
        }
    }
    assert_eq!(reference.next(), None);
    assert!(found > 400);
    assert!(missing > 400);
    assert!(evaluations[0] < evaluations[1]);
}

#[test]
fn a_row_is_found_by_the_id_of_its_shown_branch() {
    let shown = |body: &str, count: usize| {
        let bytes = document(&format!("import probe\nList {{ for item, index in range({count}) key item {{\n{body}\n}} }}"));
        let sections = Sections::new(&[]);
        let page = Screen::open(&bytes, Trust::App, &[], Some(sections));
        sections.take_reads();
        (page, sections)
    };
    let even = "let label = probe.title(item)
let number = item + 1
if number % 2 == 0 {
    let suffix = \"\\(number)-\\(index)\"
    Text(label).id(\"even-\\(suffix)\")
} else {
    Text(label).id(number)
}";
    let (mut page, sections) = shown(even, 1000);
    for id in ["998", "even-999-998", "odd-998"] {
        assert_eq!(page.realize_row(id), None, "{id}");
    }
    assert_eq!(sections.take_reads(), []);
    for (id, key) in [("even-998-997", 997), ("999", 998)] {
        let row = page.realize_row(id);
        assert_eq!(page.key(row), Some(ChildValue::Int(key)), "{id}");
        assert_eq!(sections.take_reads(), [key], "{id}");
    }
    let (mut page, sections) = shown("Text(\"Item\").id(probe.title(item))", 40);
    assert_eq!(page.realize_row("missing"), None);
    assert_eq!(sections.take_reads(), (0..40).collect::<Vec<i64>>());
}
