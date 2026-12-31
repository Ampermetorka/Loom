#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_motion::{Curve, CurveKind};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, Step};
use loom_runtime::environment::Environment;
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
const MIXED: &str = "row == 1 ? 52 : row == 7 ? 50 : row == 8 ? 48 : row == 249 ? 60 : row == 250 ? 52 : 40";
const ACCENT: [f64; 4] = [36. / 255., 129. / 255., 204. / 255., 0.4];

struct Feed {
    page: Page<'static>,
    now: f64,
    scroll: InstanceId,
    keep: Option<f64>,
    still: bool,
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
        Self::show_in(body, Environment::default(), None)
    }

    fn show_in(body: &str, environment: Environment<'static>, keep: Option<f64>) -> Self {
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
        let surface = Self::surface(0.);
        let page = Page::open_owned_with_environment(
            &bytes,
            Trust::App,
            &[],
            &[],
            environment,
            surface,
            &mut Rects,
        )
        .unwrap();
        let scroll = scrolls(&page)[0];
        let mut feed = Self {
            page,
            now: 0.,
            scroll,
            keep,
            still: false,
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
        let surface = Surface {
            reduces_motion: self.still,
            row_keep: self.keep,
            ..Self::surface(self.now)
        };
        self.page
            .step(events, scrolls, surface, &mut Rects)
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

    fn put(&mut self, offset: f64) {
        let request = ScrollRequest {
            id: "feed".into(),
            aim: Aim::Offset(offset),
            animated: false,
            duration: None,
        };
        self.page.request_scroll(request);
        self.step(&[], &[]);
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
        self.step_after(name, top, None);
    }

    fn step_after(&mut self, name: &str, top: bool, previous: Option<&str>) {
        let aim = Aim::Minimal { top, previous: 0. };
        let request = ScrollRequest {
            id: name.into(),
            aim,
            animated: true,
            duration: None,
        };
        self.page.request_scroll_after(request, previous);
        self.step(&[], &[]);
    }

    fn offset(&self) -> f64 {
        self.page.scroll_offsets(self.scroll).unwrap().0.y
    }

    fn told(&self) -> bool {
        self.page.moved_by_reveal(self.scroll)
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
        self.lights(ACCENT)
            .into_iter()
            .map(|light| light.2 * ACCENT[3])
            .collect()
    }

    fn lights(&self, ink: [f64; 4]) -> Vec<(InstanceId, [f64; 4], f64)> {
        let shown = self.page.snapshot().unwrap();
        let steps = shown
            .display
            .drawing()
            .into_iter()
            .flat_map(|scene| &scene.commands);
        steps
            .filter_map(|command| match command.step {
                Step::Fill { shell, color } if color[..3] == ink[..3] => {
                    let frame = shell.frame;
                    let host = shown.session.instances()[command.instance as usize].identity;
                    Some((
                        host,
                        [frame.x, frame.y, frame.width, frame.height],
                        color[3] / ink[3],
                    ))
                }
                _ => None,
            })
            .collect()
    }

    fn moves_on(&self) -> bool {
        self.page.snapshot().unwrap().moves_on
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
        duration: None,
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

#[test]
fn a_row_nearby_is_reached_on_the_spring_of_the_mac() {
    let mut feed = Feed::open(EVEN);
    feed.reveal("r8", true);
    assert_eq!(feed.remaining(), Some(0.35));
    for (passed, share) in [
        (0., 0.),
        (0.035, 0.23223),
        (0.07, 0.54478),
        (0.175, 0.94203),
        (0.35, 1.),
    ] {
        feed.frame(passed);
        feed.stands(190. * share, 0.01);
    }
    assert_eq!((feed.offset(), feed.remaining()), (190., None));
}

#[test]
fn a_row_far_away_is_reached_from_one_viewport_away() {
    let mut feed = Feed::open(EVEN);
    for (name, start, target) in [("r200", 7570., 7870.), ("r20", 970., 670.)] {
        let began = feed.now;
        feed.reveal(name, true);
        assert_eq!(feed.offset(), start);
        for (passed, share) in [
            (0.07, 0.39107),
            (0.175, 0.78112),
            (0.28, 0.97727),
            (0.315, 1.00154),
        ] {
            feed.frame(began + passed);
            feed.stands(start + (target - start) * share, 0.05);
        }
        feed.frame(began + 0.36);
        assert_eq!((feed.offset(), feed.remaining()), (target, None));
    }
}

#[test]
fn the_glide_starts_where_a_fractional_scroll_stands() {
    let mut feed = Feed::show(&list(EVEN, r#".id("feed")"#));
    feed.put(20.1);
    assert_eq!(feed.offset(), 20.1);
    feed.reveal("r8", true);
    feed.frame(0.07);
    feed.stands(20.1 + 169.9 * 0.54478, 0.01);
}

#[test]
fn one_late_frame_ends_the_glide() {
    let mut feed = Feed::open(EVEN);
    feed.reveal("r8", true);
    feed.frame(0.4);
    assert_eq!((feed.offset(), feed.remaining()), (190., None));
}

#[test]
fn a_reveal_jumps_where_no_glide_is_wanted() {
    for still in [true, false] {
        let jump = |feed: &mut Feed| {
            feed.still = still;
            feed.reveal("r200", still);
            assert_eq!((feed.offset(), feed.remaining()), (7870., None), "{still}");
        };
        let mut feed = Feed::open(EVEN);
        jump(&mut feed);
        feed.frame(0.5);
        assert_eq!(feed.lit(), [0.2], "{still}: the light does not wait");
        let mut feed = Feed::open(EVEN);
        jump(&mut feed);
        if still {
            feed.step_to("r20", true);
            assert_eq!((feed.offset(), feed.remaining()), (800., None));
        }
    }
}

#[test]
fn a_minimal_reveal_puts_a_row_at_the_edge_it_came_from() {
    let mut feed = Feed::open(MIXED);
    feed.still = true;
    for (start, name, top, previous, wanted) in [
        (30., "r8", true, None, 342.),
        (400., "r8", false, None, 90.),
        (0., "r8", true, Some("r7"), 292.),
        (400., "r8", false, Some("r9"), 130.),
        (0., "r8", true, Some("r250"), 290.),
        (70., "r5", true, None, 70.),
        (70., "r5", false, None, 70.),
        (9000., "r0", false, None, 0.),
    ] {
        feed.jump(start);
        feed.step_after(name, top, previous);
        assert_eq!((feed.offset(), feed.goal()), (wanted, None), "{name} {top} {previous:?}");
    }
    feed.step_to("r399", false);
    assert_eq!(feed.frame_of("r399")[1..], [260., 400., 40.]);
}

#[test]
fn a_minimal_reveal_builds_a_row_far_away_and_meets_the_edge() {
    for (top, previous, wanted) in [(true, None, 0.), (false, None, 248.), (true, Some("r249"), 60.)] {
        let mut feed = Feed::open(MIXED);
        feed.still = true;
        assert_eq!(feed.page.named_instance("r250"), None);
        feed.step_after("r250", top, previous);
        assert_eq!(feed.frame_of("r250")[1..], [wanted, 400., 52.], "{top} {previous:?}");
    }
}

#[test]
fn a_reveal_puts_a_row_in_the_middle() {
    let mut feed = Feed::open(MIXED);
    for (name, wanted) in [("r20", 700.), ("r19", 660.), ("r0", 0.), ("r2", 0.), ("r6", 122.)] {
        feed.reveal(name, false);
        assert_eq!(feed.offset(), wanted, "{name}");
    }
    for name in ["r250", "r40", "r249"] {
        assert_eq!(feed.page.named_instance(name), None, "{name}");
        feed.reveal(name, false);
        assert!(feed.middle(name).abs() <= 0.5, "{name}");
    }
    feed.reveal("r399", false);
    assert_eq!(feed.frame_of("r399")[1..], [260., 400., 40.]);
    assert!(!feed.page.reveal_row("missing", 1., false, true));
}

#[test]
fn a_row_under_the_top_inset_is_reached_at_once() {
    let mut feed = Feed::show(&list(EVEN, ".contentInsets(top: 24, bottom: 16)"));
    feed.jump(100.);
    assert_eq!(feed.offset(), 100.);
    feed.step_after("r0", true, Some("r1"));
    assert_eq!((feed.offset(), feed.remaining()), (0., None));
}

#[test]
fn a_row_far_away_stays_built_while_the_rows_around_it_go() {
    for (rows, target) in [(0..400, 15700.), (-3..400, 15820.)] {
        let body = format!("meta lazyMargin = 0\n{}", list(EVEN, ""));
        let mut feed = Feed::show_in(&body, Environment::default(), Some(0.));
        feed.reveal("r399", true);
        let row = feed.identity("r399");
        feed.frame(0.01);
        feed.change(rows);
        for step in 2..35 {
            feed.frame(f64::from(step) * 0.01);
            assert_eq!(feed.identity("r399"), row);
        }
        assert!(feed.remaining().is_some());
        feed.frame(0.36);
        assert_eq!((feed.offset(), feed.remaining()), (target, None));
        feed.frame(0.85);
        assert_eq!(
            feed.lights(ACCENT),
            [(feed.scroll, [0., 260., 400., 40.], 0.5)]
        );
    }
}

#[test]
fn a_row_that_comes_later_is_reached_in_a_glide() {
    let mut feed = Feed::open(EVEN);
    feed.change(0..5);
    assert!(!feed.page.reveal_row("r8", 1., true, true));
    feed.step(&[], &[]);
    assert_eq!(
        (feed.offset(), feed.remaining(), feed.moves_on()),
        (0., None, false)
    );
    feed.change(0..40);
    feed.reveal("r8", true);
    for (passed, share) in [(0., 0.), (0.07, 0.54478), (0.35, 1.)] {
        feed.frame(passed);
        feed.stands(190. * share, 0.01);
    }
    assert!(!feed.page.reveal_ready("r250"));
    feed.change(0..400);
    feed.step_to("r250", false);
    assert_eq!(feed.offset(), 9440.);
    feed.frame(0.7);
    assert_eq!(feed.offset(), 9740.);
}

#[test]
fn another_scroll_ends_the_glide_and_the_light_that_waits_for_it() {
    for name in ["r8", "r200"] {
        for (act, wanted) in [
            ("wheel", None),
            ("touch", None),
            ("jump", Some(500.)),
            ("offset", Some(600.)),
            ("reveal", Some(3870.)),
        ] {
            let mut feed = Feed::show(&list(EVEN, r#".id("feed")"#));
            feed.reveal(name, true);
            feed.frame(0.07);
            let shown = feed.offset();
            match act {
                "wheel" => feed.jump(shown),
                "touch" => feed.page.interrupt_scroll(feed.scroll, false).unwrap(),
                "jump" => feed.jump(500.),
                "offset" => feed.put(600.),
                _ => {
                    assert!(feed.page.reveal_row("r100", 1., true, false));
                    feed.step(&[], &[]);
                }
            }
            feed.frame(0.5);
            assert_eq!(feed.offset(), wanted.unwrap_or(shown), "{name} {act}");
            feed.frame(0.6);
            feed.jump(if name == "r8" { 190. } else { 7870. });
            assert_eq!(feed.lit().len(), usize::from(name == "r8"), "{name} {act}");
        }
    }
}

#[test]
fn the_light_is_a_pulse_in_the_colour_of_the_focus() {
    let focus = [1., 204. / 255., 0., 0.8];
    for ink in [ACCENT, focus] {
        let palette = [
            ("accent", [ACCENT[0], ACCENT[1], ACCENT[2], 1.]),
            ("focus", focus),
        ];
        let named = if ink == focus { 2 } else { 1 };
        for (name, start) in [("r8", 0.), ("r200", 0.35)] {
            let environment = Environment::default()
                .with_palette(palette[..named].iter().copied())
                .unwrap();
            let mut feed = Feed::show_in(&list(EVEN, ""), environment, None);
            feed.reveal(name, true);
            for (passed, opacity) in [
                (-0.3, 0.),
                (0., 0.),
                (0.05, 0.11612),
                (0.5, 0.5),
                (0.95, 0.11612),
            ] {
                if start + passed < 0. {
                    continue;
                }
                feed.frame(start + passed);
                let lights = feed.lights(ink);
                assert_eq!(lights.len(), usize::from(opacity > 0.), "{name} {passed}");
                assert!(
                    lights
                        .iter()
                        .all(|light| (light.2 - opacity).abs() <= 0.0001),
                    "{name} {passed}: {lights:?}"
                );
                assert!(feed.moves_on());
            }
            feed.frame(start + 1.);
            assert_eq!((feed.lights(ink), feed.moves_on()), (vec![], false));
        }
    }
}

#[test]
fn the_light_lies_in_the_card_or_the_list_of_its_row() {
    let mut feed = Feed::show(
        r#"VStack(spacing: 0) {
            Rect().frame(height: 20).fillWidth().id("above")
            ScrollView {
                VStack(spacing: 0) {
                    Rect().frame(height: 500).fillWidth()
                    VStack(spacing: 0) {
                        Rect().frame(height: 30).fillWidth()
                        HStack(spacing: 0) { Rect().frame(width: 10, height: 40) }.id("inside")
                    }.frame(width: 300).cornerRadius(12).clip().id("card")
                    HStack(spacing: 0) { Rect().frame(width: 10, height: 40) }.id("plain")
                    Rect().frame(height: 500).fillWidth()
                }
            }.fillWidth().fillHeight()
        }.id("root")"#,
    );
    let cases = [
        ("inside", "card", [0., 30., 300., 40.]),
        ("plain", "", [0., 570., 400., 40.]),
        ("above", "root", [0., 0., 400., 20.]),
    ];
    for (name, host, wanted) in cases {
        feed.reveal(name, true);
        for passed in [0., 0.1, 0.4] {
            feed.frame(feed.now + passed);
            let (host, [x, y, ..]) = match host {
                "" => (feed.scroll, [0., 20. - feed.offset(), 0., 0.]),
                host => (feed.identity(host), feed.frame_of(host)),
            };
            let lights = feed.lights(ACCENT);
            let is_lit = passed == 0.4 || passed == 0.1 && name != "inside";
            assert_eq!(lights.len(), usize::from(is_lit), "{name} {passed}");
            for (lit, frame, _) in lights {
                let place = [frame[0] - x, frame[1] - y, frame[2], frame[3]];
                let is_there = place.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-9);
                assert!(lit == host && is_there, "{name} {passed}: {place:?}");
            }
        }
        feed.frame(feed.now + 1.);
        assert!(!feed.moves_on());
    }
    assert!(feed.page.reveal_row("plain", 1., true, false));
    assert!(!feed.page.reveal_row("missing", 1., true, true));
    feed.step(&[], &[]);
    feed.frame(feed.now + 0.5);
    assert_eq!(feed.lights(ACCENT), []);
}

#[test]
fn the_light_of_a_row_takes_the_line_below_it() {
    let mut feed = Feed::show(
        r#"ScrollView {
            VStack(spacing: 0) {
                Rect().frame(height: 10).fillWidth().id("divided")
                Divider()
                Rect().frame(height: 10).fillWidth().id("spaced")
                Spacer().frame(height: 1)
                Rect().frame(height: 10).fillWidth().id("apart")
                Spacer().frame(height: 2)
                Rect().frame(height: 10).fillWidth().id("last")
            }
        }"#,
    );
    let rows = [
        ("divided", 0., 11.),
        ("spaced", 11., 11.),
        ("apart", 22., 10.),
        ("last", 34., 10.),
    ];
    for (name, y, height) in rows {
        feed.reveal(name, true);
        feed.frame(feed.now + 0.1);
        let frames: Vec<_> = feed.lights(ACCENT).iter().map(|light| light.1).collect();
        assert_eq!(frames, [[0., y, 400., height]], "{name}");
        feed.frame(feed.now + 1.);
    }
}

#[test]
fn a_page_that_fits_has_no_place_for_its_row() {
    for (rest, wanted) in [(70, 0.), (100, 10.)] {
        let body = format!(
            r#"VStack {{
                ScrollView {{
                    VStack(spacing: 0) {{
                        Rect().frame(height: 100).fillWidth()
                        Rect().frame(height: 20).fillWidth().id("row")
                        Rect().frame(height: {rest}).fillWidth()
                    }}
                }}.frame(width: 200, height: 200)
            }}"#
        );
        let mut feed = Feed::show(&body);
        feed.reveal("row", false);
        assert_eq!(feed.offset(), wanted, "{rest}");
    }
}

#[test]
fn the_page_tells_the_scroll_of_a_minimal_reveal_from_every_other() {
    let mut feed = Feed::open(EVEN);
    assert!(!feed.told());
    feed.step_to("r8", false);
    for passed in [0.1, 0.2, 0.35] {
        feed.frame(passed);
        assert!(feed.told(), "{passed}");
    }
    let shown = feed.offset();
    for offset in [shown + 40., shown] {
        feed.jump(offset);
        assert!(!feed.told(), "{offset}");
    }
    feed.reveal("r9", true);
    feed.frame(0.4);
    assert!(feed.goal().is_some() && !feed.told());
    feed.step_to("r30", false);
    feed.frame(1.);
    assert!(feed.told());
    feed.change(0..12);
    feed.stands(180., 0.);
    assert!(!feed.told());
}

#[test]
fn a_minimal_reveal_tells_its_first_and_its_only_scroll() {
    let mut feed = Feed::show(&list(UNEVEN, r#".id("feed")"#));
    feed.jump(9000.);
    let first = feed.first_row();
    let mut measured = 0;
    for step in 1..12 {
        let shown = feed.offset();
        feed.step_to(&format!("r{}", first - step), true);
        measured += i32::from(feed.offset() != shown);
        assert!(feed.told(), "{step}");
        feed.frame(step as f64);
    }
    assert!(measured > 0);
    feed.put(4000.);
    assert!(!feed.told());
    feed.still = true;
    feed.step_to("r8", false);
    assert!(feed.goal().is_none() && feed.told());
}
