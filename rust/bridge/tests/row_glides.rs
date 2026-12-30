#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_motion::{Curve, CurveKind};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, Step};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{TextHost, TextItem};
use loom_runtime::layout::request::{Aim, Anchor, ScrollRequest};
use loom_runtime::model::{SlotId, Trust};
use loom_runtime::page::{Page, Scroll, Surface};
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

const EVEN: &str = "40";
const UNEVEN: &str = "30 + (abs(row) * 37) % 61";

struct Feed {
    page: Page<'static>,
    now: f64,
    scroll: InstanceId,
}

fn list(height: &str, after: &str) -> String {
    format!(
        r#"ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ Rect().frame(height: {height}).fillWidth().id("r\(row)") }} }} }}{after}"#
    )
}

fn scrolls(page: &Page<'_>) -> Vec<InstanceId> {
    let shown = page.snapshot().unwrap();
    shown
        .session
        .instances()
        .iter()
        .filter(|item| item.kind == 12)
        .map(|item| item.identity)
        .collect()
}

impl Feed {
    fn open(height: &str) -> Self {
        Self::show(&list(height, ""))
    }

    fn show(body: &str) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = format!("state rows = range(0, 400)\nstate grown = -100\n{body}");
        let bytes = loom_compiler::compile(&source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let page =
            Page::open_owned(&bytes, Trust::App, &[], &[], Self::surface(0.), &mut Rects).unwrap();
        let scroll = scrolls(&page)[0];
        let mut feed = Self {
            page,
            now: 0.,
            scroll,
        };
        feed.frame(0.);
        feed
    }

    fn surface(now: f64) -> Surface {
        Surface {
            viewport: Size {
                width: 400.,
                height: 300.,
            },
            grid: Grid {
                factor: 1.,
                backing: 1.,
            },
            now,
            ..Surface::default()
        }
    }

    fn step(&mut self, events: &[Event<'_>], scrolls: &[Scroll]) {
        self.page
            .step(events, scrolls, Self::surface(self.now), &mut Rects)
            .unwrap();
    }

    fn change(&mut self, rows: impl IntoIterator<Item = i64>) {
        let rows: Vec<_> = rows.into_iter().map(Input::Int).collect();
        self.step(&[Event::Set(SlotId(0), Input::List(&rows))], &[]);
    }

    fn frame(&mut self, now: f64) {
        self.now = now;
        self.step(&[], &[]);
    }

    fn jump(&mut self, offset: f64) {
        let scroll = Scroll {
            instance: self.list(),
            distance: offset - self.offset(),
        };
        self.step(&[], &[scroll]);
    }

    fn list(&self) -> u32 {
        let shown = self.page.snapshot().unwrap();
        shown
            .session
            .instances()
            .iter()
            .position(|item| item.identity == self.scroll)
            .unwrap() as u32
    }

    fn reveal(&mut self, name: &str, animated: bool) {
        assert!(self.page.reveal_row(name, 1., animated, true), "{name}");
        self.step(&[], &[]);
    }

    fn step_to(&mut self, name: &str, top: bool) {
        let aim = Aim::Minimal { top, previous: 0. };
        self.page.request_scroll(ScrollRequest {
            id: name.into(),
            aim,
            animated: true,
        });
        self.step(&[], &[]);
    }

    fn offset(&self) -> f64 {
        self.page.scroll_offsets(self.scroll).unwrap().0.y
    }

    fn goal(&self) -> Option<f64> {
        self.page.scroll_offsets(self.scroll).unwrap().1
    }

    fn remaining(&self) -> Option<f64> {
        let shown = self.page.snapshot().unwrap();
        let scroll = shown.layout.element(self.list() as usize).unwrap();
        shown
            .layout
            .scroll_flight(scroll)
            .map(|flight| flight.end() - self.now)
    }

    fn lit(&self) -> Vec<f64> {
        let shown = self.page.snapshot().unwrap();
        let steps = shown
            .display
            .drawing()
            .into_iter()
            .flat_map(|scene| &scene.commands);
        steps
            .filter_map(|command| match command.step {
                Step::Fill { color, .. }
                    if color[..3] == [36. / 255., 129. / 255., 204. / 255.] =>
                {
                    Some(color[3])
                }
                _ => None,
            })
            .collect()
    }

    fn identity(&self, name: &str) -> InstanceId {
        let shown = self.page.snapshot().unwrap();
        let at = self.page.named_instance(name).unwrap();
        shown.session.instances()[at as usize].identity
    }

    fn frame_of(&mut self, name: &str) -> [f64; 4] {
        let at = self
            .page
            .named_instance(name)
            .unwrap_or_else(|| panic!("{name}"));
        let frame = self.page.inspected_frame(at).unwrap();
        [frame.x, frame.y, frame.width, frame.height]
    }

    fn middle(&mut self, name: &str) -> f64 {
        let [_, y, _, height] = self.frame_of(name);
        y + height / 2. - 150.
    }

    fn first_row(&mut self) -> i64 {
        (0..400)
            .find(|row| {
                let name = format!("r{row}");
                self.page.named_instance(&name).is_some() && {
                    let [_, y, _, height] = self.frame_of(&name);
                    y + height > 0.
                }
            })
            .unwrap()
    }

    #[track_caller]
    fn stands(&self, wanted: f64, within: f64) {
        let offset = self.offset();
        assert!(
            (offset - wanted).abs() <= within,
            "{offset}, not {wanted}, at {}",
            self.now
        );
    }
}

fn left(passed: f64) -> f64 {
    1. - loom_motion::slide_curve(0.35).progress(passed)
}

#[test]
fn steps_of_a_minimal_reveal_add_up() {
    let mut feed = Feed::open(EVEN);
    feed.step_to("r8", false);
    assert_eq!(feed.offset(), 0.);
    feed.frame(0.07);
    feed.stands(60. * 0.54478, 0.01);
    feed.step_to("r9", false);
    feed.stands(60. * 0.54478, 0.01);
    feed.frame(0.14);
    feed.stands(100. - (60. * 0.12072 + 40. * 0.45522), 0.01);
    feed.frame(0.36);
    assert_eq!(feed.goal(), Some(100.));
    feed.frame(0.43);
    assert_eq!((feed.offset(), feed.goal()), (100., None));
    assert_eq!(feed.lit(), []);
}

#[test]
fn the_end_of_the_glide_says_what_is_in_sight() {
    let mut feed = Feed::open(EVEN);
    feed.step_to("r9", false);
    feed.frame(0.07);
    feed.step_to("r8", false);
    assert_eq!(feed.goal(), Some(100.));
    feed.step_to("r1", true);
    feed.stands(100. * 0.54478, 0.01);
    feed.frame(0.43);
    assert_eq!((feed.offset(), feed.goal()), (40., None));
    feed.step_to("r9", false);
    feed.step_to("r1", true);
    assert_eq!(feed.goal().unwrap_or(feed.offset()), 40.);
}

#[test]
fn a_held_arrow_key_takes_along_the_steps_that_are_not_over() {
    for every in [0.1, 1. / 30.] {
        let mut feed = Feed::open(EVEN);
        for step in 0..20 {
            feed.frame(f64::from(step) * every);
            feed.step_to(&format!("r{}", 8 + step), false);
            assert_eq!(feed.goal(), Some(60. + 40. * f64::from(step)));
            let way = |at: i32| if at == 0 { 60. } else { 40. };
            let behind: f64 = (0..=step)
                .map(|at| way(at) * left(f64::from(step - at) * every))
                .sum();
            feed.stands(60. + 40. * f64::from(step) - behind, 0.01);
        }
        assert!(feed.goal().unwrap() - feed.offset() < if every == 0.1 { 65. } else { 120. });
        feed.frame(19. * every + 0.36);
        assert_eq!((feed.offset(), feed.goal()), (820., None));
    }
}

#[test]
fn a_reveal_of_the_same_row_keeps_the_glide_and_lights_at_once() {
    for (name, animated) in [("r8", true), ("r8", false), ("r200", true), ("r200", false)] {
        let is_near = name == "r8";
        let mut feed = Feed::open(EVEN);
        feed.reveal(name, true);
        feed.frame(0.07);
        let shown = feed.offset();
        feed.reveal(name, animated);
        assert_eq!(feed.offset(), shown, "{name} {animated}");
        feed.frame(0.1);
        assert_eq!(
            feed.lit().len(),
            if is_near { 2 } else { 1 },
            "{name} {animated}"
        );
        feed.frame(0.35);
        assert_eq!(
            (feed.middle(name), feed.goal()),
            (0., None),
            "{name} {animated}"
        );
        for (start, is_lit) in [(0., is_near), (0.07, true), (0.35, false)] {
            feed.frame(start + 0.5);
            assert_eq!(
                feed.lit().iter().any(|light| (light - 0.2).abs() < 1e-9),
                is_lit,
                "{name} {animated} {start}"
            );
        }
    }
}

#[test]
fn a_row_just_above_the_middle_of_a_point_keeps_its_glide() {
    let mut feed = Feed::open(&format!("row == 0 ? {} : 100", 100.5f64.next_down()));
    feed.jump(300.);
    feed.reveal("r1", true);
    assert_eq!(feed.goal(), Some(0.));
    for step in 1..35 {
        feed.frame(f64::from(step) * 0.01);
        feed.stands(300. * left(feed.now), 0.001);
        feed.reveal("r1", true);
        assert_eq!(feed.goal(), Some(0.), "{step}");
        assert!(
            (feed.remaining().unwrap() - (0.35 - feed.now)).abs() <= 0.001,
            "{step}"
        );
    }
    feed.frame(0.35);
    assert_eq!((feed.offset(), feed.goal()), (0., None));
}

#[test]
fn a_row_of_a_list_in_a_scrolled_page_is_reached_in_its_own_list() {
    let rows = list(EVEN, "").replace(
        "ScrollView { ",
        "ScrollView { VStack(spacing: 0) { Rect().frame(height: 30).fillWidth() ",
    );
    let mut feed = Feed::show(&format!(
        "ScrollView {{ VStack(spacing: 0) {{ Rect().frame(height: 100).fillWidth() {rows} }}.frame(height: 200) Rect().frame(height: 500).fillWidth() }} }}"
    ));
    feed.jump(50.);
    let outer = feed.scroll;
    feed.scroll = scrolls(&feed.page)[1];
    feed.step_to("r8", false);
    assert_eq!(feed.goal(), Some(190.));
    feed.frame(0.07);
    feed.stands(190. * 0.54478, 0.01);
    feed.step_to("r7", false);
    assert_eq!(feed.goal(), Some(190.));
    feed.step_to("r9", false);
    feed.frame(0.14);
    feed.stands(230. - (190. * 0.12072 + 40. * 0.45522), 0.02);
    feed.frame(0.43);
    assert_eq!((feed.offset(), feed.goal()), (230., None));
    assert_eq!(feed.page.scroll_offsets(outer).unwrap().0.y, 50.);
}

#[test]
fn rows_added_above_move_nothing_on_screen() {
    for (height, target) in [("40", 310.), ("40.3", 311.)] {
        let mut feed = Feed::open(&format!("row < 0 ? {height} : 40"));
        feed.reveal("r8", true);
        feed.frame(0.07);
        feed.change(-3..400);
        assert!(feed.goal().is_some());
        let within = if height == "40" { 0.01 } else { 0.51 };
        for passed in [0.07, 0.1, 0.14, 0.175, 0.34] {
            feed.frame(passed);
            let (shown, wanted) = (feed.middle("r8"), 190. * left(passed));
            assert!(
                (shown - wanted).abs() <= within,
                "{height} {passed}: {shown}, not {wanted}"
            );
        }
        feed.frame(0.35);
        assert_eq!((feed.offset(), feed.goal()), (target, None));
    }
}

#[test]
fn a_row_that_moves_on_the_way_is_still_reached_in_time() {
    let cases: [(&str, Vec<i64>, f64); 4] = [
        (
            "added",
            (0..6).chain(500..502).chain(6..400).collect(),
            270.,
        ),
        ("removed", (0..5).chain(7..400).collect(), 110.),
        ("grown", (0..400).collect(), 250.),
        (
            "moved",
            (0..8).chain(9..15).chain(8..9).chain(15..400).collect(),
            430.,
        ),
    ];
    for (name, rows, target) in cases {
        for passed in [0., 0.07] {
            let mut feed = Feed::open("row == grown ? 100 : 40");
            feed.reveal("r8", true);
            feed.frame(passed);
            let shown = feed.offset();
            if name == "grown" {
                feed.step(&[Event::Set(SlotId(1), Input::Int(5))], &[]);
            } else {
                feed.change(rows.iter().copied());
            }
            feed.frame(passed);
            let start = feed.middle("r8");
            feed.stands(shown, 0.01);
            let mut last = start.abs();
            for step in 1..16 {
                feed.frame(passed + f64::from(step) / 60.);
                let way = feed.middle("r8").abs();
                assert!(way <= last, "{name} {step}: {way} after {last}");
                last = way;
            }
            assert!(last < start.abs());
            feed.frame(0.34);
            assert!(feed.goal().is_some(), "{name}");
            feed.frame(0.35);
            assert_eq!(
                (feed.offset(), feed.goal()),
                (target, None),
                "{name} at {passed}"
            );
        }
    }
}

#[test]
fn a_row_that_comes_to_the_middle_by_itself_stays_there() {
    let (mut early, mut late) = (0., 0.35);
    for _ in 0..60 {
        let time = (early + late) / 2.;
        if (1. - left(time)) * 190. < 110. {
            early = time;
        } else {
            late = time;
        }
    }
    let mut feed = Feed::open(EVEN);
    feed.reveal("r8", true);
    feed.frame(early);
    feed.change((0..5).chain(7..400));
    assert!(feed.middle("r8").abs() <= 0.001);
    for passed in [early + 0.01, 0.2, 0.35] {
        feed.frame(passed);
        assert_eq!(feed.offset(), 110.);
    }
    assert_eq!(feed.goal(), None);
    feed.frame(0.5);
    assert_eq!(feed.lit(), [0.2]);
}

#[test]
fn a_glide_goes_on_without_its_row_and_ends_with_its_list() {
    let mut feed = Feed::open(EVEN);
    feed.reveal("r8", true);
    feed.frame(0.07);
    assert_eq!(feed.lit().len(), 1);
    feed.change((0..8).chain(9..400));
    assert_eq!(feed.lit(), []);
    feed.frame(0.35);
    assert_eq!((feed.offset(), feed.goal()), (190., None));
    feed.reveal("r200", true);
    feed.frame(0.4);
    feed.change(0..5);
    feed.frame(0.75);
    assert_eq!((feed.offset(), feed.goal()), (0., None));
}

#[test]
fn a_glide_ends_when_its_list_is_hidden() {
    for gone in [None, Some(8)] {
        let mut feed = Feed::show(&list(EVEN, ".hidden(grown == 5)"));
        feed.reveal("r8", true);
        feed.frame(0.07);
        let shown = feed.offset();
        let rows: Vec<_> = (0..400)
            .filter(|row| Some(*row) != gone)
            .map(Input::Int)
            .collect();
        let events = [
            Event::Set(SlotId(0), Input::List(&rows)),
            Event::Set(SlotId(1), Input::Int(5)),
        ];
        feed.step(&events, &[]);
        feed.frame(0.2);
        assert_eq!((feed.offset(), feed.goal()), (shown, None), "{gone:?}");
    }
}

#[test]
fn a_scroll_to_an_element_ends_when_the_element_goes() {
    let mut feed = Feed::open(EVEN);
    feed.page.request_scroll(ScrollRequest {
        id: "r8".into(),
        aim: Aim::Anchor(Anchor::Start, 0.),
        animated: true,
    });
    feed.step(&[], &[]);
    feed.frame(0.07);
    let shown = feed.offset();
    assert!(shown > 0. && feed.remaining().is_some(), "{shown}");
    feed.change((0..8).chain(9..400));
    assert_eq!((feed.offset(), feed.remaining()), (shown, None));
}

#[test]
fn a_row_that_goes_to_another_list_leaves_the_glide_alone() {
    let side = |rows: &str| list(EVEN, ".frame(width: 200, height: 300)").replace("in rows", rows);
    let mut feed = Feed::show(&format!(
        "state others = []\nHStack(spacing: 0) {{ {} {} }}",
        side("in rows"),
        side("in others")
    ));
    feed.reveal("r8", true);
    feed.frame(0.07);
    assert_eq!(feed.frame_of("r8")[0], 0.);
    let rows: Vec<_> = (0..8).chain(9..400).map(Input::Int).collect();
    let events = [
        Event::Set(SlotId(2), Input::List(&[Input::Int(8)])),
        Event::Set(SlotId(0), Input::List(&rows)),
    ];
    feed.step(&events, &[]);
    feed.frame(0.35);
    assert_eq!((feed.offset(), feed.goal()), (190., None));
    assert_eq!(
        feed.page
            .scroll_offsets(scrolls(&feed.page)[1])
            .unwrap()
            .0
            .y,
        0.
    );
    assert_eq!(feed.frame_of("r8"), [200., 0., 200., 40.]);
    assert_eq!(feed.lit().len(), 1);
}

#[test]
fn the_list_stands_still_when_a_glide_up_through_unseen_rows_starts() {
    let mut feed = Feed::open(UNEVEN);
    feed.jump(9000.);
    let first = feed.first_row();
    let (shown, next) = (format!("r{first}"), format!("r{}", first - 1));
    let before = feed.frame_of(&shown)[1];
    feed.reveal(&next, true);
    let after = feed.frame_of(&shown)[1];
    assert!((after - before).abs() <= 0.01, "{after}, not {before}");
    assert!(feed.goal().is_some());
    let (way, began) = (feed.middle(&next), feed.now);
    feed.frame(began + 0.07);
    let (passed, wanted) = (feed.middle(&next), way * (1. - 0.54478));
    assert!((passed - wanted).abs() <= 0.6, "{passed}, not {wanted}");
    feed.frame(began + 0.36);
    assert!(feed.middle(&next).abs() <= 0.5);
}

#[test]
fn a_held_key_goes_up_through_unseen_rows_without_a_jump() {
    let mut feed = Feed::open(UNEVEN);
    feed.jump(9000.);
    let first = feed.first_row();
    let mut last = (format!("r{first}"), feed.frame_of(&format!("r{first}"))[1]);
    for step in 0..60 {
        feed.frame(f64::from(step) / 60.);
        let moved = feed.frame_of(&last.0)[1] - last.1;
        assert!((-0.01..20.).contains(&moved), "{step}: {moved}");
        let shown = format!("r{}", feed.first_row());
        let before = feed.frame_of(&shown)[1];
        if step % 6 == 0 {
            let chosen = first - 1 - i64::from(step) / 6;
            feed.step_to(&format!("r{chosen}"), true);
            let after = feed.frame_of(&shown)[1];
            assert!(
                (after - before).abs() <= 0.01,
                "{step}: {after}, not {before}"
            );
        }
        last = (shown, before);
    }
    feed.frame(1.5);
    let top = feed.frame_of(&format!("r{}", first - 10))[1];
    assert!(top.abs() <= 0.5, "{top}");
}

#[test]
fn a_row_far_away_glides_on_its_curve_while_its_list_is_built() {
    let far = CurveKind::Bezier([0.5, 1. + 0.4 / 3., 1., 1.]);
    let far = Curve::new(far, 0.35, 0.);
    let mut feed = Feed::open(UNEVEN);
    for (name, side) in [("r200", 1.), ("r90", -1.), ("r300", 1.)] {
        assert!(feed.page.named_instance(name).is_none());
        let began = feed.now;
        feed.reveal(name, true);
        let row = feed.identity(name);
        for step in 0..21 {
            let passed = f64::from(step) / 60.;
            feed.frame(began + passed);
            assert_eq!(feed.identity(name), row, "{name} {passed}");
            let (shown, wanted) = (feed.middle(name), side * 300. * (1. - far.progress(passed)));
            assert!(
                (shown - wanted).abs() <= 0.6,
                "{name} {passed}: {shown}, not {wanted}"
            );
        }
        feed.frame(began + 0.36);
        assert!(feed.middle(name).abs() <= 0.5);
        assert_eq!(feed.goal(), None);
    }
}
