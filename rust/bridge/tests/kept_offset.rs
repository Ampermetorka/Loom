#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, HostWallpaper};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{TextHost, TextItem};
use loom_runtime::model::{SlotId, Trust};
use loom_runtime::page::{HostPlacement, LoopPause, Page, Scroll, Surface};
use loom_runtime::session::{Event, Input};

struct Rects;

impl AccessHost for Rects {}

impl TextHost for Rects {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size::default(),
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

const LIST: &str = "ScrollView { List(spacing: 0) { for row in rows key row { Rect().frame(width: 50, height: row == tall ? 50 : 20) } } }.frame(width: 50, height: 100)";
const GRID: &str = "ScrollView { LazyGrid(columns: 1, spacing: 0, cellHeight: 20) { for row in rows key row { Rect().frame(width: 50, height: 20) }.rowHeight(20) } }.frame(width: 50, height: 100)";

struct Feed {
    page: Box<Page<'static>>,
    rows: Vec<i64>,
    scrolls: Vec<InstanceId>,
}

fn surface() -> Surface {
    Surface {
        viewport: Size { width: 100., height: 100. },
        grid: Grid { factor: 1., backing: 2. },
        row_keep: Some(4.),
        ..Surface::default()
    }
}

impl Feed {
    fn open(body: &str, offset: f64) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = format!("state rows = range(0, 60)\nstate tall = -1\n{body}");
        let bytes = loom_compiler::compile(&source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let wallpaper = (HostWallpaper::Plain, 0);
        let page = Page::prepare_hosted(
            &bytes,
            Trust::App,
            &[],
            None,
            &[],
            Default::default(),
            Surface::default(),
            None,
            vec![],
            wallpaper,
            true,
            false,
            false,
            LoopPause::FollowWindow,
            &mut Rects,
        );
        let mut feed = Self {
            page: page.unwrap(),
            rows: (0..60).collect(),
            scrolls: vec![],
        };
        feed.place(&[]);
        feed.scrolls = feed
            .page
            .session()
            .instances()
            .iter()
            .filter(|item| item.kind == 12)
            .map(|item| item.identity)
            .collect();
        feed.place(&vec![offset; feed.scrolls.len()]);
        feed
    }

    fn place(&mut self, offsets: &[f64]) {
        let options = HostPlacement {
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
        let node = |id| {
            self.page
                .session()
                .instances()
                .iter()
                .find(|item| item.identity == id)
                .unwrap()
                .node
                .0
        };
        let told: Vec<_> = self
            .scrolls
            .iter()
            .zip(offsets)
            .map(|(&id, &y)| (node(id), Some(id.0), [0., y, 0., 0., 0., 0.], false, false))
            .collect();
        self.page
            .place_host_frames(
                &mut Rects,
                surface(),
                options,
                &told,
                vec![],
                (false, 0, None),
            )
            .unwrap();
    }

    fn set(&mut self, rows: Vec<i64>) {
        let items: Vec<_> = rows.iter().map(|&row| Input::Int(row)).collect();
        self.page
            .with_session(|session| session.step(&[Event::Set(SlotId(0), Input::List(&items))]))
            .unwrap();
        self.rows = rows;
    }

    fn update(&mut self, kept: Option<usize>) {
        if let Some(scroll) = kept {
            self.page.keep_offset(self.scrolls[scroll]);
        }
        self.place(&[]);
    }

    fn turn(&mut self, distance: f64) {
        let id = self.scrolls[0];
        let instance = self.page.session().instances().iter().position(|item| item.identity == id).unwrap() as u32;
        self.page.step(&[], &[Scroll { instance, distance }], surface(), &mut Rects).unwrap();
    }

    fn offset(&self, scroll: usize) -> f64 {
        let shown = self.page.snapshot().unwrap();
        let at = shown
            .session
            .instances()
            .iter()
            .position(|item| item.identity == self.scrolls[scroll])
            .unwrap();
        shown
            .layout
            .layout
            .tree
            .offset(shown.layout.element(at).unwrap())
            .y
    }

    fn top(&self, row: i64) -> Option<f64> {
        let shown = self.page.snapshot().unwrap();
        let list = shown
            .session
            .instances()
            .iter()
            .position(|item| shown.session.lazy_rows(item.identity).is_some())
            .unwrap();
        let at = self.rows.iter().position(|&key| key == row)?;
        Some(
            shown
                .layout
                .layout
                .tree
                .rows(shown.layout.element(list).unwrap())
                .offsets[at]
                - self.offset(0),
        )
    }
}

fn joined(first: impl IntoIterator<Item = i64>, then: std::ops::Range<i64>) -> Vec<i64> {
    first.into_iter().chain(then).collect()
}

#[test]
fn an_update_may_keep_the_scroll_offset_in_place_of_the_rows() {
    let cases = [
        ("rows added above", Some(joined(100..103, 0..60)), 60.),
        ("rows removed above", Some(joined([], 3..60)), -60.),
        ("a row above grown", None, 30.),
    ];
    for (name, rows, moved) in cases {
        for kept in [None, Some(0)] {
            let mut feed = Feed::open(LIST, 210.);
            assert_eq!(feed.top(10), Some(-10.), "{name}");
            match &rows {
                Some(rows) => feed.set(rows.clone()),
                None => feed
                    .page
                    .with_session(|session| session.step(&[Event::Set(SlotId(1), Input::Int(2))]))
                    .unwrap(),
            }
            feed.update(kept);
            let (offset, top) = if kept.is_some() {
                (210., -10. + moved)
            } else {
                (210. + moved, -10.)
            };
            assert_eq!(
                (feed.offset(0), feed.top(10)),
                (offset, Some(top)),
                "{name}"
            );
        }
    }
}

#[test]
fn changes_in_the_middle_and_at_the_end_move_nothing_above() {
    for (name, rows) in [
        ("middle", joined(joined(0..12, 100..101), 12..60)),
        ("end", joined(0..60, 100..101)),
    ] {
        let mut feed = Feed::open(LIST, 210.);
        feed.set(rows);
        feed.update(Some(0));
        assert_eq!(
            (feed.offset(0), feed.top(10), feed.top(11)),
            (210., Some(-10.), Some(10.)),
            "{name}"
        );
    }
}

#[test]
fn the_offset_stays_when_the_first_row_shown_leaves() {
    let mut feed = Feed::open(LIST, 210.);
    feed.set(joined(0..10, 11..60));
    feed.update(Some(0));
    assert_eq!(
        (feed.offset(0), feed.top(10), feed.top(11)),
        (210., None, Some(-10.))
    );
}

#[test]
fn a_kept_offset_stays_within_the_content() {
    let mut feed = Feed::open(LIST, 1100.);
    assert_eq!(feed.offset(0), 1100.);
    feed.set((0..30).collect());
    feed.update(Some(0));
    assert_eq!(feed.offset(0), 500.);
}

#[test]
fn only_the_next_update_keeps_the_offset() {
    let mut feed = Feed::open(LIST, 210.);
    feed.set(joined([100], 0..60));
    feed.update(Some(0));
    assert_eq!(feed.offset(0), 210.);
    feed.set(joined([101, 100], 0..60));
    feed.update(None);
    assert_eq!(feed.offset(0), 230.);
}

#[test]
fn only_the_named_scroll_keeps_its_offset() {
    let mut feed = Feed::open(&format!("HStack(spacing: 0) {{ {LIST}\n{LIST} }}"), 210.);
    assert_eq!((feed.offset(0), feed.offset(1)), (210., 210.));
    feed.set(joined([100], 0..60));
    feed.update(Some(0));
    assert_eq!((feed.offset(0), feed.offset(1)), (210., 230.));
}

#[test]
fn a_grid_keeps_the_wheel_step_that_its_host_has_not_heard_of() {
    let added = || joined(100..103, 0..60);
    for (heard, rows, offset, top) in [
        (120., None, 125., -5.),
        (120., Some(added()), 185., -5.),
        (300., None, 300., -180.),
        (300., Some(added()), 360., -180.),
        (0., None, 0., 120.),
    ] {
        let mut feed = Feed::open(GRID, 120.);
        let grid = feed.page.session().instances().iter().map(|item| item.identity)
            .find(|&id| feed.page.session().lazy_rows(id).is_some()).unwrap();
        feed.page.tell_offsets(vec![(feed.scrolls[0], [0., 120.])]);
        feed.turn(5.);
        assert_eq!((feed.offset(0), feed.top(6)), (125., Some(-5.)));
        if let Some(rows) = &rows {
            feed.set(rows.clone());
        }
        feed.page.capture_host_grid(grid, heard);
        feed.place(&[heard]);
        assert_eq!((feed.offset(0), feed.top(6)), (offset, Some(top)), "{heard} {rows:?}");
    }
}
