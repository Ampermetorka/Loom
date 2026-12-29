#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, Step};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{TextHost, TextItem};
use loom_runtime::layout::request::{Aim, ScrollRequest};
use loom_runtime::model::Trust;
use loom_runtime::page::{Page, Scroll, Surface};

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
        let source = format!("state rows = range(0, 400)\n{body}");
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

    fn step(&mut self, scrolls: &[Scroll]) {
        self.page
            .step(&[], scrolls, Self::surface(self.now), &mut Rects)
            .unwrap();
    }

    fn frame(&mut self, now: f64) {
        self.now = now;
        self.step(&[]);
    }

    fn jump(&mut self, offset: f64) {
        self.step(&[Scroll {
            instance: self.list(),
            distance: offset - self.offset(),
        }]);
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
        self.step(&[]);
    }

    fn step_to(&mut self, name: &str, top: bool) {
        let aim = Aim::Minimal { top, previous: 0. };
        self.page.request_scroll(ScrollRequest {
            id: name.into(),
            aim,
            animated: true,
        });
        self.step(&[]);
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

    fn middle(&mut self, name: &str) -> f64 {
        let at = self
            .page
            .named_instance(name)
            .unwrap_or_else(|| panic!("{name}"));
        let frame = self.page.inspected_frame(at).unwrap();
        frame.y + frame.height / 2. - 150.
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
