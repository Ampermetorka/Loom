#![forbid(unsafe_code)]
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        drops::{DropContents, DropKinds},
    },
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input},
};

const RECORDING: &str = include_str!("fixtures/drops.txt");
const SLOTS: [&str; 4] = ["seen", "shown", "locked", "waits"];

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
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

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn nothing() -> DropContents {
    DropContents {
        kinds: DropKinds::NONE,
        files: Vec::new(),
        text: String::new(),
        board: String::new(),
    }
}

struct Drag<'a> {
    page: Page<'a>,
    surface: Surface,
    contents: DropContents,
    heard: usize,
}

impl<'a> Drag<'a> {
    fn open(data: &'a [u8], trust: &str) -> Self {
        let trust = match trust {
            "untrusted" => Trust::Untrusted,
            "user" => Trust::User,
            "app" => Trust::App,
            _ => panic!("{trust}"),
        };
        let surface = Surface {
            viewport: Size {
                width: 400.,
                height: 300.,
            },
            ..Surface::default()
        };
        Self {
            page: Page::open_bytes(data, trust, &[], &[], surface, &mut Host).unwrap(),
            surface,
            contents: nothing(),
            heard: 0,
        }
    }

    fn leave(&mut self) {
        self.page
            .drag_left(&self.contents, self.surface, &mut Host)
            .unwrap();
    }

    fn play(&mut self, event: &[&str]) -> Option<bool> {
        let point = |x: &str, y: &str| Point {
            x: x.parse().unwrap(),
            y: y.parse().unwrap(),
        };
        match *event {
            ["carry", files, image, text, board] => {
                self.leave();
                self.contents = DropContents::new(
                    files
                        .split('|')
                        .filter(|file| !file.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    image == "1",
                    text.strip_prefix('+').map(str::to_owned),
                    board.to_owned(),
                );
                None
            }
            ["set", name, value] => {
                let slot = SLOTS.iter().position(|slot| *slot == name).unwrap();
                let event = Event::Set(SlotId(slot as u32), Input::Bool(value == "true"));
                self.page
                    .step(&[event], &[], self.surface, &mut Host)
                    .unwrap();
                None
            }
            ["over", x, y] => Some(
                self.page
                    .drag_over(point(x, y), &self.contents, self.surface, &mut Host)
                    .unwrap(),
            ),
            ["drop", x, y] => Some(
                self.page
                    .drop_at(point(x, y), &self.contents, self.surface, &mut Host)
                    .unwrap(),
            ),
            ["leave"] => {
                self.leave();
                None
            }
            _ => panic!("{event:?}"),
        }
    }

    fn newly_seen(&mut self) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let values = shown.session.values();
        let Value::List(seen) = shown.session.state()[0] else {
            panic!("no list");
        };
        let seen = values.list(seen).unwrap();
        let new = seen[self.heard..]
            .iter()
            .map(|&value| values.text(value).unwrap())
            .collect();
        self.heard = seen.len();
        new
    }
}

#[test]
fn a_drag_is_answered_as_in_the_recording_of_swift() {
    let (document, events) = RECORDING.split_once('\n').unwrap();
    let data = bytes(document.trim_end());
    let mut drag = None;
    let mut case = "";
    let mut played = 0;
    for line in events.lines() {
        if let Some(name) = line.strip_prefix("case\t") {
            case = name;
            continue;
        }
        let (event, expected) = line.split_once("\t=\t").unwrap();
        let fields: Vec<_> = event.split('\t').collect();
        let answer = if let ["open", trust] = *fields {
            drag = Some(Drag::open(&data, trust));
            None
        } else {
            drag.as_mut().unwrap().play(&fields)
        };
        let mut shown = answer.map_or("-".to_owned(), |answer| answer.to_string());
        for call in drag.as_mut().unwrap().newly_seen() {
            shown.push('\t');
            shown.push_str(&call);
        }
        assert_eq!(shown, expected, "{case}: {event}");
        played += 1;
    }
    assert_eq!(played, 120);
}

const AUTOSCROLL: &str = include_str!("fixtures/drop-autoscroll.txt");

fn fixture(name: &str) -> Vec<u8> {
    let line = AUTOSCROLL
        .lines()
        .find(|line| line.split(' ').next() == Some(name))
        .unwrap();
    bytes(&line[name.len() + 1..])
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn files() -> DropContents {
    DropContents::new(vec!["/a".into()], false, None, String::new())
}

fn viewport(width: f64, height: f64, now: f64) -> Surface {
    Surface {
        viewport: Size { width, height },
        now,
        ..Surface::default()
    }
}

fn scroll_of(page: &Page<'_>, id: &str) -> (u32, u32) {
    let shown = page.snapshot().unwrap();
    for instance in 0..shown.session.instances().len() {
        let Some(element) = shown.layout.element(instance) else {
            continue;
        };
        if shown.layout.id(shown.session, element) == id {
            return (instance as u32, element);
        }
    }
    panic!("missing scroll {id}");
}

fn offset_y(page: &Page<'_>, id: &str) -> f64 {
    let (_, element) = scroll_of(page, id);
    page.snapshot().unwrap().layout.layout.tree.offset(element).y
}

fn offset_x(page: &Page<'_>, id: &str) -> f64 {
    let (_, element) = scroll_of(page, id);
    page.snapshot().unwrap().layout.layout.tree.offset(element).x
}

fn max_y(page: &Page<'_>, id: &str) -> f64 {
    let (_, element) = scroll_of(page, id);
    page.snapshot().unwrap().layout.layout.tree.max_offset(element)
}

fn max_x(page: &Page<'_>, id: &str) -> f64 {
    let (_, element) = scroll_of(page, id);
    let tree = &page.snapshot().unwrap().layout.layout.tree;
    (tree.content(element).width - tree.n(element).frame.width).max(0.0)
}

fn seen_list(page: &Page<'_>) -> Vec<String> {
    let shown = page.snapshot().unwrap();
    let values = shown.session.values();
    let Value::List(list) = shown.session.state()[0] else {
        panic!("no list");
    };
    values
        .list(list)
        .unwrap()
        .iter()
        .map(|&value| values.text(value).unwrap())
        .collect()
}

fn scroll_to(page: &mut Page<'_>, id: &str, target: f64, horizontal: bool, surface: Surface) {
    let (instance, _) = scroll_of(page, id);
    let current = if horizontal {
        offset_x(page, id)
    } else {
        offset_y(page, id)
    };
    let delta = target - current;
    if delta != 0.0 {
        page.step(
            &[],
            &[loom_runtime::page::Scroll {
                instance,
                distance: delta,
            }],
            surface,
            &mut Host,
        )
        .unwrap();
    }
}

#[test]
fn a_list_is_pulled_only_near_an_edge_and_only_where_it_can_go_on() {
    let data = fixture("vertical_insets");
    let contents = files();
    let measure = |offset: f64, points: &[(f64, f64)]| -> Vec<f64> {
        let mut results = Vec::new();
        for &(x, y) in points {
            let mut surface = viewport(400., 300., 1.0);
            let mut page =
                Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Host).unwrap();
            scroll_to(&mut page, "page", offset, false, surface);
            page.drag_over(Point { x: 50., y: 150. }, &contents, surface, &mut Host)
                .unwrap();
            let before = offset_y(&page, "page");
            page.drag_over(Point { x, y }, &contents, surface, &mut Host)
                .unwrap();
            surface.now += 0.3;
            page.step(&[], &[], surface, &mut Host).unwrap();
            results.push((offset_y(&page, "page") - before).round());
        }
        results
    };
    let probe: Vec<_> = [-1., 30., 60., 90., 100., 200., 260., 280., 299., 301.]
        .into_iter()
        .map(|y| (50., y))
        .collect();
    let page = Page::open_bytes(&data, Trust::App, &[], &[], viewport(400., 300., 0.0), &mut Host)
        .unwrap();
    let furthest = max_y(&page, "page");
    assert_eq!(furthest, 1760.);
    assert_eq!(
        measure(500., &probe),
        [0., -24., -24., -6., 0., 0., 0., 12., 23., 0.]
    );
    assert_eq!(
        measure(0., &probe),
        [0., 0., 0., 0., 0., 0., 0., 12., 23., 0.]
    );
    assert_eq!(
        measure(furthest, &probe),
        [0., -24., -24., -6., 0., 0., 0., 0., 0., 0.]
    );
    assert_eq!(measure(500., &[(401., 280.)]), [0.]);
}

#[test]
fn vertical_scroll_waits_for_patience_repeats_every_50ms_and_refreshes_drop_hover() {
    let data = fixture("vertical_hover");
    let contents = files();
    let mut surface = viewport(400., 300., 1.0);
    let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Host).unwrap();
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    assert!(
        page.drag_over(Point { x: 50., y: 280. }, &contents, surface, &mut Host)
            .unwrap()
    );
    assert_eq!(seen_list(&page), ["in:4"]);
    assert_eq!(offset_y(&page, "page"), 0.0);
    assert!(!page.motion_schedule().0);
    assert!(near(page.motion_schedule().1, 1.3));
    surface.now = 1.1;
    assert!(
        page.drag_over(Point { x: 50., y: 290. }, &contents, surface, &mut Host)
            .unwrap()
    );
    assert!(near(page.motion_schedule().1, 1.3));
    surface.now = 1.29;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert_eq!(offset_y(&page, "page"), 0.0);
    assert!(near(page.motion_schedule().1, 1.3));
    surface.now = 1.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 18.0));
    assert!(near(page.motion_schedule().1, 1.35));
    surface.now = 1.34;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 18.0));
    surface.now = 1.35;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 36.0));
    assert!(near(page.motion_schedule().1, 1.40));
    surface.now = page.motion_schedule().1;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 54.0));
    assert_eq!(seen_list(&page), ["in:4", "out:4", "in:5"]);
    let furthest = max_y(&page, "page");
    assert_eq!(furthest, 760.0);
    let mut ticks = 0;
    while page.motion_schedule().1.is_finite() {
        surface.now = page.motion_schedule().1;
        page.step(&[], &[], surface, &mut Host).unwrap();
        ticks += 1;
        assert!(ticks < 200);
    }
    assert_eq!(offset_y(&page, "page"), furthest);
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    surface.now = 10.0;
    page.drag_over(Point { x: 50., y: 30. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(page.motion_schedule().1, 10.3));
    surface.now = 10.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), furthest - 24.0));
    assert!(near(page.motion_schedule().1, 10.35));
    let mut up_ticks = 0;
    while page.motion_schedule().1.is_finite() {
        surface.now = page.motion_schedule().1;
        page.step(&[], &[], surface, &mut Host).unwrap();
        up_ticks += 1;
        assert!(up_ticks < 200);
    }
    assert_eq!(offset_y(&page, "page"), 0.0);
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
}

#[test]
fn horizontal_scroll_autoscrolls_both_edges_refreshes_hover_and_stops_at_bounds() {
    let data = fixture("horizontal");
    let contents = files();
    let mut surface = viewport(400., 300., 2.0);
    let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let furthest = max_x(&page, "strip");
    assert_eq!(furthest, 600.0);
    assert!(
        page.drag_over(Point { x: 380., y: 150. }, &contents, surface, &mut Host)
            .unwrap()
    );
    assert_eq!(seen_list(&page), ["in:7"]);
    assert_eq!(offset_x(&page, "strip"), 0.0);
    assert!(near(page.motion_schedule().1, 2.3));
    surface.now = 2.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_x(&page, "strip"), 12.0));
    assert!(near(page.motion_schedule().1, 2.35));
    surface.now = 2.35;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_x(&page, "strip"), 24.0));
    surface.now = 2.40;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_x(&page, "strip"), 36.0));
    assert_eq!(seen_list(&page), ["in:7", "out:7", "in:8"]);
    let mut ticks = 0;
    while page.motion_schedule().1.is_finite() {
        surface.now = page.motion_schedule().1;
        page.step(&[], &[], surface, &mut Host).unwrap();
        ticks += 1;
        assert!(ticks < 200);
    }
    assert_eq!(offset_x(&page, "strip"), furthest);
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    surface.now = 10.0;
    page.drag_over(Point { x: 20., y: 150. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(page.motion_schedule().1, 10.3));
    surface.now = 10.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_x(&page, "strip"), furthest - 12.0));
    assert!(near(page.motion_schedule().1, 10.35));
    let mut left_ticks = 0;
    while page.motion_schedule().1.is_finite() {
        surface.now = page.motion_schedule().1;
        page.step(&[], &[], surface, &mut Host).unwrap();
        left_ticks += 1;
        assert!(left_ticks < 200);
    }
    assert_eq!(offset_x(&page, "strip"), 0.0);
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
}

#[test]
fn pausing_at_center_leaving_and_dropping_stop_autoscroll_with_no_wakeups() {
    let data = fixture("vertical_hover");
    let contents = files();
    let mut surface = viewport(400., 300., 1.0);
    let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Host).unwrap();
    page.drag_over(Point { x: 50., y: 280. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(page.motion_schedule().1, 1.3));
    surface.now = 1.1;
    page.drag_over(Point { x: 50., y: 150. }, &contents, surface, &mut Host)
        .unwrap();
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    surface.now = 2.0;
    page.drag_over(Point { x: 50., y: 280. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(page.motion_schedule().1, 2.3));
    surface.now = 2.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 12.0));
    assert!(near(page.motion_schedule().1, 2.35));
    surface.now = 2.32;
    page.drag_over(Point { x: 50., y: 150. }, &contents, surface, &mut Host)
        .unwrap();
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    surface.now = 2.5;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 12.0));
    surface.now = 3.0;
    page.drag_over(Point { x: 50., y: 280. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(page.motion_schedule().1, 3.3));
    surface.now = 3.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 24.0));
    assert!(near(page.motion_schedule().1, 3.35));
    surface.now = 3.32;
    page.drag_left(&contents, surface, &mut Host).unwrap();
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    surface.now = 3.5;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 24.0));
    surface.now = 4.0;
    page.drag_over(Point { x: 50., y: 280. }, &contents, surface, &mut Host)
        .unwrap();
    surface.now = 4.3;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 36.0));
    assert!(near(page.motion_schedule().1, 4.35));
    surface.now = 4.32;
    assert!(
        page.drop_at(Point { x: 50., y: 280. }, &contents, surface, &mut Host)
            .unwrap()
    );
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
    assert!(seen_list(&page).iter().any(|entry| entry.starts_with("drop:")));
    surface.now = 4.5;
    page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&page, "page"), 36.0));
    assert_eq!(page.motion_schedule(), (false, f64::INFINITY));
}

#[test]
fn scroller_insets_and_non_scrollable_targets_match_swift() {
    let contents = files();
    let inset_data = fixture("scroller_insets");
    let mut surface = viewport(400., 300., 1.0);
    let mut inset_page =
        Page::open_bytes(&inset_data, Trust::App, &[], &[], surface, &mut Host).unwrap();
    scroll_to(&mut inset_page, "page", 200.0, false, surface);
    inset_page
        .drag_over(Point { x: 50., y: 120. }, &contents, surface, &mut Host)
        .unwrap();
    assert_eq!(inset_page.motion_schedule(), (false, f64::INFINITY));
    inset_page
        .drag_over(Point { x: 50., y: 110. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(inset_page.motion_schedule().1, 1.3));
    surface.now = 1.3;
    inset_page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&inset_page, "page"), 194.0));
    surface.now = 2.0;
    inset_page
        .drag_over(Point { x: 50., y: 240. }, &contents, surface, &mut Host)
        .unwrap();
    assert_eq!(inset_page.motion_schedule(), (false, f64::INFINITY));
    inset_page
        .drag_over(Point { x: 50., y: 260. }, &contents, surface, &mut Host)
        .unwrap();
    assert!(near(inset_page.motion_schedule().1, 2.3));
    surface.now = 2.3;
    inset_page.step(&[], &[], surface, &mut Host).unwrap();
    assert!(near(offset_y(&inset_page, "page"), 206.0));
    let sibling_data = fixture("non_scroll_sibling");
    let mut sibling_surface = viewport(400., 200., 1.0);
    let mut sibling_page =
        Page::open_bytes(&sibling_data, Trust::App, &[], &[], sibling_surface, &mut Host).unwrap();
    sibling_page
        .drag_over(Point { x: 250., y: 90. }, &contents, sibling_surface, &mut Host)
        .unwrap();
    assert_eq!(sibling_page.motion_schedule(), (false, f64::INFINITY));
    sibling_page
        .drag_over(Point { x: 50., y: 185. }, &contents, sibling_surface, &mut Host)
        .unwrap();
    assert!(near(sibling_page.motion_schedule().1, 1.3));
    sibling_surface.now = 1.1;
    sibling_page
        .drag_over(Point { x: 250., y: 150. }, &contents, sibling_surface, &mut Host)
        .unwrap();
    assert_eq!(sibling_page.motion_schedule(), (false, f64::INFINITY));
    sibling_surface.now = 1.2;
    sibling_page
        .drag_over(Point { x: 450., y: 185. }, &contents, sibling_surface, &mut Host)
        .unwrap();
    assert_eq!(sibling_page.motion_schedule(), (false, f64::INFINITY));
    sibling_surface.now = 2.0;
    sibling_page.step(&[], &[], sibling_surface, &mut Host).unwrap();
    assert_eq!(offset_y(&sibling_page, "list"), 0.0);
}

