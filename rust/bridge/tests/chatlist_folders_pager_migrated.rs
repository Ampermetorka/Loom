#![forbid(unsafe_code)]

use loom_compiler::{ModuleSource, Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        style::flag,
        tree::{Kind, Tree, bit},
    },
    model::{Frame, SlotId, Trust, Value},
    session::{EvaluatedProperty, Event, Input, ListOp, Session},
};
use std::{collections::HashMap, fs, path::PathBuf};

#[derive(Default)]
struct Measurer {
    calls: usize,
    segment_calls: Vec<String>,
    measured_texts: Vec<String>,
    wrapped: HashMap<InstanceId, bool>,
}

impl Measurer {
    fn measure_text(text: &str, font_size: f64, line_limit: i64, max_width: f64) -> Size {
        let advance = (font_size / 2.0).ceil();
        let mut lines = 1.0_f64;
        let mut line = 0.0_f64;
        let mut widest = 0.0_f64;
        for word in text.split(' ').filter(|w| !w.is_empty()) {
            let w = word.chars().count() as f64 * advance;
            if line == 0.0 {
                line = w;
            } else if line + advance + w <= max_width {
                line += advance + w;
            } else {
                widest = widest.max(line);
                if line_limit > 0 && lines as i64 >= line_limit {
                    line = 0.0;
                    break;
                }
                lines += 1.0;
                line = w;
            }
        }
        let width = widest.max(line).min(max_width).ceil();
        let line_height = (font_size * 1.3).ceil();
        Size { width, height: lines * line_height }
    }
}

impl TextHost for Measurer {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        self.calls += 1;
        self.measured_texts.push(item.text.to_owned());
        TextAnswer {
            size: Self::measure_text(item.text, 13.0, item.line_limit, max_width),
            reusable: true,
        }
    }

    fn page_text(
        &mut self,
        item: TextItem<'_>,
        width: f64,
        session: &Session<'_>,
        _: &[EvaluatedProperty],
        _: Value,
        _: Option<bool>,
    ) -> TextAnswer {
        let id = session.instances()[item.instance as usize].identity;
        let natural = Self::measure_text(item.text, 13.0, item.line_limit, f64::INFINITY).width;
        self.wrapped.insert(id, natural > width);
        self.text(item, width)
    }

    fn text_broke(&mut self, id: InstanceId) -> Option<bool> {
        self.wrapped.get(&id).copied()
    }

    fn segment_width(&mut self, label: &str, size: f32) -> Option<f64> {
        self.segment_calls.push(label.to_owned());
        Some(Self::measure_text(label, f64::from(size), 1, f64::INFINITY).width)
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20.0, height: 20.0 }
    }
}

fn compile_chatlist_folders() -> Vec<u8> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Benchmarks/LoomLayoutBench/Scenes/Scenarios");
    let source = fs::read_to_string(folder.join("chatlist-folders.loom")).unwrap();
    let resolver = |path: &str, _: Option<&str>| {
        let name = std::path::Path::new(path).file_name().unwrap();
        let full = folder.join(name);
        fs::read_to_string(&full)
            .map(|text| ModuleSource { id: full.display().to_string(), text })
            .map_err(|e| e.to_string())
    };
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolver),
        source_id: Some("chatlist-folders.loom"),
        lints: false,
        pixels: false,
    };
    compile(&source, &options).unwrap().document.encoded().unwrap()
}

struct OwnedChat {
    id: i64,
    order: i64,
    title: String,
    hue: i64,
    online: bool,
    secret: bool,
    verified: bool,
    muted: bool,
    sent: bool,
    read: bool,
    text: String,
    unread: i64,
    pinned: bool,
}

impl OwnedChat {
    fn new(i: i64, prefix: &str) -> Self {
        Self {
            id: i,
            order: i,
            title: format!("{prefix} {i}"),
            hue: i * 17 % 360,
            online: i % 3 == 0,
            secret: false,
            verified: i % 5 == 0,
            muted: i % 4 == 0,
            sent: i % 2 == 0,
            read: true,
            text: format!("preview {prefix} {i} with several words here"),
            unread: if i % 3 == 0 { i + 1 } else { 0 },
            pinned: i < 4,
        }
    }

    fn fields(&self) -> [(&'static str, Input<'_>); 16] {
        [
            ("id", Input::Int(self.id)),
            ("order", Input::Int(self.order)),
            ("title", Input::Text(&self.title)),
            ("hue", Input::Int(self.hue)),
            ("online", Input::Bool(self.online)),
            ("secret", Input::Bool(self.secret)),
            ("verified", Input::Bool(self.verified)),
            ("muted", Input::Bool(self.muted)),
            ("sent", Input::Bool(self.sent)),
            ("read", Input::Bool(self.read)),
            ("time", Input::Text("12:01")),
            ("typing", Input::Text("")),
            ("author", Input::Text("")),
            ("text", Input::Text(&self.text)),
            ("mention", Input::Bool(false)),
            ("unread", Input::Int(self.unread)),
        ]
    }
}

fn with_chats<T>(count: i64, prefix: &str, work: impl FnOnce(Input<'_>) -> T) -> T {
    let owned: Vec<OwnedChat> = (0..count).map(|i| OwnedChat::new(i, prefix)).collect();
    let fields: Vec<Vec<(&str, Input<'_>)>> = owned
        .iter()
        .map(|chat| {
            let mut list = chat.fields().to_vec();
            list.push(("pinned", Input::Bool(chat.pinned)));
            list
        })
        .collect();
    let records: Vec<Input<'_>> = fields.iter().map(|entry| Input::Record(entry)).collect();
    work(Input::List(&records))
}

#[derive(Debug, Default, PartialEq)]
struct Shot {
    frames: Vec<Option<Frame>>,
    content: Vec<Size>,
    choices: Vec<i32>,
}

fn record_shot(tree: &Tree, e: u32, out: &mut Shot) {
    if tree.style(e).has(flag::HIDDEN) {
        out.frames.push(None);
        return;
    }
    let node = tree.n(e);
    out.frames.push(Some(node.frame));
    if matches!(node.kind, Kind::Scroll | Kind::HScroll) {
        out.content.push(tree.content(e));
    }
    if node.kind == Kind::Fits {
        out.choices.push(node.choice.into());
    }
    for &child in tree.children(e) {
        record_shot(tree, child, out);
    }
}

struct Side<'a> {
    session: Session<'a>,
    layout: PageLayout,
    host: Measurer,
    size: Size,
}

impl<'a> Side<'a> {
    fn open(bytes: &'a [u8], holds: bool, size: Size, page: i64) -> Self {
        let session = with_chats(80, "all", |all| {
            with_chats(60, "people", |people| {
                with_chats(60, "groups", |groups| {
                    with_chats(60, "channels", |channels| {
                        Session::open_with_state(
                            decode(bytes, DecodeProfile::Bundled).unwrap(),
                            Trust::App,
                            &[
                                (SlotId(0), all),
                                (SlotId(1), people),
                                (SlotId(2), groups),
                                (SlotId(3), channels),
                                (SlotId(4), Input::Int(page)),
                                (SlotId(5), Input::Int(page)),
                            ],
                        )
                        .unwrap()
                    })
                })
            })
        });
        let mut layout = PageLayout::default();
        layout.layout.holds_hidden_pages = holds;
        let mut side = Self { session, layout, host: Measurer::default(), size };
        side.place(None);
        side
    }

    fn pager(&self) -> u32 {
        let tree = &self.layout.layout.tree;
        (0..self.session.instances().len())
            .filter_map(|i| self.layout.element(i))
            .find(|&e| tree.is_pager(e))
            .unwrap()
    }

    fn pager_pages(&mut self) -> Vec<u32> {
        let pager = self.pager();
        let laid = self.layout.layout.tree.laid(pager);
        (0..laid.len()).map(|i| self.layout.layout.tree.id(laid, i)).collect()
    }

    fn lazy_for_eaches(&self) -> Vec<u32> {
        self.session
            .instances()
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                (item.kind == Kind::ForEach as u8 && self.session.lazy_rows(item.identity).is_some())
                    .then_some(i as u32)
            })
            .collect()
    }

    fn place(&mut self, size: Option<Size>) {
        let target = size.unwrap_or(self.size);
        self.layout.layout(&self.session, &mut self.host, target).unwrap();
        self.realize(target);
    }

    fn realize(&mut self, target: Size) {
        for _ in 0..16 {
            let mut asks: Vec<(InstanceId, std::ops::Range<u32>)> = Vec::new();
            for fe_idx in self.lazy_for_eaches() {
                let Some(fe) = self.layout.element(fe_idx as usize) else { continue };
                if self.layout.layout.tree.hidden_page(fe).is_some() {
                    continue;
                }
                let fe_id = self.session.instances()[fe_idx as usize].identity;
                let Some((row_count, current)) = self.session.lazy_rows(fe_id) else { continue };
                let tree = &self.layout.layout.tree;
                let list = tree.n(fe).parent;
                if list == u32::MAX || row_count == 0 {
                    continue;
                }
                let offsets = &tree.rows(fe).offsets;
                if offsets.len() != row_count as usize {
                    continue;
                }
                let mut offset = tree.style(list).padding.top;
                let mut node = list;
                let mut scroller = None;
                while tree.n(node).parent != u32::MAX {
                    let parent = tree.n(node).parent;
                    offset += tree.n(node).frame.y;
                    if tree.n(parent).kind == Kind::Scroll {
                        scroller = Some(parent);
                        break;
                    }
                    node = parent;
                }
                let viewport = scroller.map_or(target.height, |s| tree.n(s).frame.height);
                let scroll_y = scroller.and_then(|s| tree.scroll(s)).map_or(0.0, |s| s.offset.y);
                let top = scroll_y - offset;
                let mut end = 0_u32;
                while (end as usize) < offsets.len() && offsets[end as usize] <= top + 2.0 * viewport {
                    end += 1;
                }
                let start = if current.is_empty() { 0 } else { current.start };
                let new_end = current.end.max(end);
                if new_end > current.end {
                    asks.push((fe_id, start..new_end));
                }
            }
            if asks.is_empty() {
                break;
            }
            let events: Vec<Event<'_>> = asks.into_iter().map(|(id, r)| Event::Rows(id, r)).collect();
            self.session.step(&events).unwrap();
            self.layout.layout(&self.session, &mut self.host, target).unwrap();
        }
    }

    fn set_page(&mut self, page: i64) {
        self.session.step(&[Event::Set(SlotId(4), Input::Int(page))]).unwrap();
    }

    fn set_keep(&mut self, keep: i32) {
        let pager = self.pager();
        self.layout.layout.tree.own_scroll(pager).pager_keep = keep;
        self.layout.layout.tree.invalidate(pager);
    }

    fn patch_hidden_folders(&mut self, step: i64) {
        let unread_fields: [[(&str, Input<'_>); 1]; 4] =
            std::array::from_fn(|k| [("unread", Input::Int(step + k as i64 + 40))]);
        let all_ops: Vec<ListOp<'_>> = (0..4)
            .map(|k| {
                let idx = ((step + k as i64 * 5) % 21) as usize;
                ListOp::Patch {
                    key: Input::Int(idx as i64),
                    fields: &unread_fields[k],
                    at: Some(idx),
                }
            })
            .collect();
        let texts: [String; 4] = std::array::from_fn(|k| {
            format!("changed preview {step} {k} that wraps over two lines in the folder row")
        });
        let text_fields: [[(&str, Input<'_>); 1]; 4] =
            std::array::from_fn(|k| [("text", Input::Text(&texts[k]))]);
        let people_ops: Vec<ListOp<'_>> = (0..4)
            .map(|k| {
                let idx = ((step + k as i64 * 5) % 21) as usize;
                ListOp::Patch {
                    key: Input::Int(idx as i64),
                    fields: &text_fields[k],
                    at: Some(idx),
                }
            })
            .collect();
        self.session
            .step(&[
                Event::ListOps { slot: SlotId(0), field: None, generation: None, ops: &all_ops },
                Event::ListOps { slot: SlotId(1), field: None, generation: None, ops: &people_ops },
            ])
            .unwrap();
    }

    fn shown_shot(&mut self) -> Shot {
        let pager = self.pager();
        let pages = self.pager_pages();
        let attached: Vec<u32> = pages
            .into_iter()
            .filter(|&page| self.layout.layout.tree.page_attached(pager, page))
            .collect();
        let tree = &self.layout.layout.tree;
        let mut shot = Shot::default();
        shot.frames.push(Some(tree.n(pager).frame));
        shot.content.push(tree.content(pager));
        for page in attached {
            record_shot(tree, page, &mut shot);
        }
        shot
    }
}

const DEFAULT_SIZE: Size = Size { width: 420.0, height: 800.0 };

#[test]
fn first_layout_leaves_offscreen_folders_unmeasured() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    let pages = live.pager_pages();
    let measured: Vec<bool> = pages
        .iter()
        .map(|&p| live.layout.layout.tree.n(p).has(bit::MEASURED))
        .collect();
    assert_eq!(measured, [true, false, false, false]);
    let first_size = (
        live.layout.layout.tree.n(pages[0]).frame.width,
        live.layout.layout.tree.n(pages[0]).frame.height,
    );
    for &p in &pages {
        let f = live.layout.layout.tree.n(p).frame;
        assert_eq!((f.width, f.height), first_size);
    }
    assert_eq!(live.layout.layout.tree.n(pages[1]).frame.x, first_size.0);
    let lists = live.lazy_for_eaches();
    let child_counts: Vec<usize> = lists
        .iter()
        .map(|&fe| {
            live.session
                .instances()
                .iter()
                .filter(|item| item.parent == Some(fe))
                .count()
        })
        .collect();
    assert!(child_counts[0] > 0);
    assert!(child_counts[1..].iter().all(|&c| c == 0));
}

#[test]
fn hidden_folder_patches_do_not_measure_offscreen_rows() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    live.set_page(2);
    live.place(None);
    live.set_keep(-1);
    live.place(None);
    let measures = live.layout.layout.measure_count;
    let texts = live.host.calls;
    let unread = [1229, 1392, 1553, 1708, 1880, 1940, 1961, 1982];
    live.host.measured_texts.clear();
    live.host.segment_calls.clear();
    for (step, count) in unread.iter().enumerate() {
        live.patch_hidden_folders(step as i64);
        live.place(None);
        assert!(live.host.measured_texts.is_empty());
        assert!(live.host.segment_calls.iter().any(|s| s == &format!("All {count}")));
        live.host.segment_calls.clear();
    }
    assert_eq!(live.host.calls, texts);
    assert!(live.layout.layout.measure_count - measures < 40);
    let pager = live.pager();
    let pages = live.pager_pages();
    let attached = pages
        .iter()
        .filter(|&&p| live.layout.layout.tree.page_attached(pager, p))
        .count();
    assert_eq!(attached, 1);
}

#[test]
fn showing_a_patched_hidden_folder_matches_eager_layout() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    let mut eager = Side::open(&bytes, false, DEFAULT_SIZE, 0);
    live.set_page(2);
    eager.set_page(2);
    live.place(None);
    eager.place(None);
    live.set_keep(-1);
    eager.set_keep(-1);
    live.place(None);
    eager.place(None);
    for step in 0..6 {
        live.patch_hidden_folders(step);
        eager.patch_hidden_folders(step);
        live.place(None);
        eager.place(None);
    }
    live.set_page(0);
    eager.set_page(0);
    live.place(None);
    eager.place(None);
    live.set_keep(-1);
    eager.set_keep(-1);
    live.place(None);
    eager.place(None);
    assert_eq!(live.shown_shot(), eager.shown_shot());
}

#[test]
fn partial_swipe_lays_out_both_visible_folders() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    let mut eager = Side::open(&bytes, false, DEFAULT_SIZE, 0);
    live.set_keep(1);
    eager.set_keep(1);
    live.place(None);
    eager.place(None);
    let pager = live.pager();
    let pages = live.pager_pages();
    let attached: Vec<bool> = pages
        .iter()
        .map(|&p| live.layout.layout.tree.page_attached(pager, p))
        .collect();
    assert_eq!(attached, [true, true, false, false]);
    assert!(live.layout.layout.tree.n(pages[1]).has(bit::MEASURED));
    assert!(!live.layout.layout.tree.n(pages[2]).has(bit::MEASURED));
    assert_eq!(live.shown_shot(), eager.shown_shot());
    live.patch_hidden_folders(3);
    eager.patch_hidden_folders(3);
    live.place(None);
    eager.place(None);
    assert_eq!(live.shown_shot(), eager.shown_shot());
}

#[test]
fn resize_while_hidden_then_show_matches_eager_layout() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    let mut eager = Side::open(&bytes, false, DEFAULT_SIZE, 0);
    let resized = Size { width: 300.0, height: 640.0 };
    live.place(Some(resized));
    eager.place(Some(resized));
    live.set_page(1);
    eager.set_page(1);
    live.place(Some(resized));
    eager.place(Some(resized));
    live.set_keep(-1);
    eager.set_keep(-1);
    live.place(Some(resized));
    eager.place(Some(resized));
    let pages = live.pager_pages();
    assert_eq!(live.layout.layout.tree.n(pages[1]).frame.width, 300.0);
    assert_eq!(live.shown_shot(), eager.shown_shot());
}

#[test]
fn hidden_folder_keeps_its_scroll_offset() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    live.set_page(1);
    live.place(None);
    live.set_keep(-1);
    live.place(None);
    let pages = live.pager_pages();
    let scroll = live.layout.layout.tree.laid(pages[1]);
    let scroll = live.layout.layout.tree.id(scroll, 0);
    live.layout.layout.tree.own_scroll(scroll).offset.y = 180.0;
    live.set_page(3);
    live.place(None);
    live.set_keep(-1);
    live.place(None);
    live.patch_hidden_folders(1);
    live.place(None);
    live.set_page(1);
    live.place(None);
    live.set_keep(-1);
    live.place(None);
    assert_eq!(live.layout.layout.tree.scroll(scroll).unwrap().offset.y, 180.0);
}

#[test]
fn programmatic_jump_measures_the_destination_folder() {
    let bytes = compile_chatlist_folders();
    let mut live = Side::open(&bytes, true, DEFAULT_SIZE, 0);
    let mut eager = Side::open(&bytes, false, DEFAULT_SIZE, 0);
    live.set_page(3);
    eager.set_page(3);
    live.place(None);
    eager.place(None);
    let pages = live.pager_pages();
    assert!(live.layout.layout.tree.n(pages[3]).has(bit::MEASURED));
    live.set_keep(-1);
    eager.set_keep(-1);
    live.place(None);
    eager.place(None);
    assert_eq!(live.shown_shot(), eager.shown_shot());
}

#[test]
fn unbounded_pager_still_measures_every_page() {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = compile(
        r#"state page = 0
Pager(selection: page) {
    Text("one two three four five")
    Text("six seven eight nine ten eleven")
}"#,
        &options,
    )
    .unwrap()
    .document
    .encoded()
    .unwrap();
    let mut session = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::Int(0))],
    )
    .unwrap();
    let mut layout = PageLayout::default();
    layout.layout.holds_hidden_pages = true;
    let mut host = Measurer::default();
    session
        .show(&mut layout, &mut host, Size { width: f64::INFINITY, height: f64::INFINITY })
        .unwrap();
    let pager = layout.root();
    assert!(layout.layout.tree.scroll(pager).unwrap().measures_pages);
    let laid = layout.layout.tree.laid(pager);
    let pages: Vec<u32> = (0..laid.len()).map(|i| layout.layout.tree.id(laid, i)).collect();
    assert!(layout.layout.tree.n(pages[0]).has(bit::MEASURED));
    assert!(layout.layout.tree.n(pages[1]).has(bit::MEASURED));
}

#[test]
fn eager_layout_still_measures_hidden_folders() {
    let bytes = compile_chatlist_folders();
    let mut eager = Side::open(&bytes, false, DEFAULT_SIZE, 0);
    let pages = eager.pager_pages();
    let measured: Vec<bool> = pages
        .iter()
        .map(|&p| eager.layout.layout.tree.n(p).has(bit::MEASURED))
        .collect();
    assert_eq!(measured, [true, true, true, true]);
    let first_list = eager.lazy_for_eaches()[0];
    let first_count = eager
        .session
        .instances()
        .iter()
        .filter(|item| item.parent == Some(first_list))
        .count();
    assert!(first_count > 0);
}
