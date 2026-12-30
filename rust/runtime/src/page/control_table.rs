use super::*;
use crate::{
    controls::{batch::Input as Control, wheel::Phase},
    layout::{engine::TextAnswer, page::TextItem, tree::Kind},
};

const PAGE: &str = include_str!("../../tests/fixtures/control-table.txt");
const SHAPE: &str = include_str!("../../tests/fixtures/control-shape.txt");
const STEPS: usize = 250;
const TILT: SlotId = SlotId(2);
const IDLE: SlotId = SlotId(3);

struct Host;

impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.len() as f64 * 7.,
                height: 16.,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 16.,
            height: 16.,
        }
    }
}

impl AccessHost for Host {}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % limit
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }

    fn point(&mut self, size: Size) -> Point {
        Point {
            x: self.below(size.width as u64) as f64,
            y: self.below(size.height as u64) as f64,
        }
    }
}

fn wheel(random: &mut Random, point: Point) -> Control<'static> {
    let precise = random.below(6) != 0;
    let unit = if precise { 1. } else { 0.05 };
    let distance = unit * random.pick(&[-160., -40., -8., -8., -1., 8., 40.]);
    let across = random.below(4) == 0;
    let phase = if precise {
        random.pick(&[Phase::Began, Phase::Changed, Phase::Changed, Phase::Ended])
    } else {
        Phase::None
    };
    Control::Wheel {
        point,
        dx: if across { distance } else { 0. },
        dy: if across { 0. } else { distance },
        phase,
        momentum: Phase::None,
        precise,
        modifiers: 0,
        inverted: false,
    }
}

fn input(random: &mut Random, size: Size) -> Control<'static> {
    let point = random.point(size);
    let keys = ["down", "right", "pagedown", "end", "home", "space", "escape"];
    match random.below(16) {
        0 | 1 => Control::Traverse {
            forward: random.below(4) != 0,
        },
        2 => Control::Key(random.pick(&keys)),
        3 => Control::ClickPress { point, clicks: 1 },
        4 => Control::MovePress {
            point,
            threshold: 3.,
        },
        5 => Control::Release {
            point,
            window_local: Some(point),
            cancelled: random.below(4) == 0,
        },
        6 => Control::Hover {
            point,
            leave_local: None,
            content_changed: random.below(2) == 0,
        },
        _ => wheel(random, point),
    }
}

fn change(random: &mut Random, surface: &mut Surface) {
    match random.below(6) {
        0 => surface.dark = !surface.dark,
        1 => surface.right_to_left = !surface.right_to_left,
        2 => surface.viewport.width = random.pick(&[420., 380., 300.]),
        3 => surface.viewport.height = random.pick(&[700., 500., 333.]),
        4 => surface.grid.backing = random.pick(&[1., 2.]),
        _ => surface.resources += 1,
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    let hex = hex.trim();
    let digits = (0..hex.len()).step_by(2);
    digits
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

fn surface() -> Surface {
    Surface {
        viewport: Size {
            width: 420.,
            height: 700.,
        },
        row_keep: Some(4.),
        ..Default::default()
    }
}

fn tables(view: &mut ControlPage, session: &Session<'_>, layout: &mut PageLayout) -> [String; 2] {
    view.sync(session, layout).unwrap();
    let mut fresh = ControlPage::default();
    fresh.sync(session, layout).unwrap();
    [view.written(), fresh.written()]
}

struct Shown<'a> {
    page: Page<'a>,
    surface: Surface,
    view: ControlPage,
}

impl<'a> Shown<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        let surface = surface();
        Self {
            page: Page::open_bytes(bytes, Trust::App, &[], &[], surface, &mut Host).unwrap(),
            surface,
            view: ControlPage::default(),
        }
    }

    fn step(&mut self) {
        self.page.step(&[], &[], self.surface, &mut Host).unwrap();
    }

    fn set(&mut self, slot: SlotId, value: i64) {
        let event = Event::Set(slot, crate::session::Input::Int(value));
        let page = &mut self.page;
        page.step(&[event], &[], self.surface, &mut Host).unwrap();
    }

    fn is_untouched(&self) -> bool {
        self.view.is_untouched(&self.page.session, &self.page.layout)
    }

    fn table(&mut self) -> String {
        let page = &mut self.page;
        let [kept, fresh] = tables(&mut self.view, &page.session, &mut page.layout);
        assert_eq!(kept, fresh);
        fresh
    }
}

#[test]
fn a_direction_that_moves_no_frame_is_read_again() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    let mut last = shown.table();
    for right_to_left in [true, false, true] {
        shown.surface.right_to_left = right_to_left;
        shown.step();
        let table = shown.table();
        assert_ne!(last, table);
        last = table;
    }
}

#[test]
fn another_choice_of_a_view_that_fits_is_read_again() {
    let bytes = bytes(PAGE);
    let mut shown = Shown::open(&bytes);
    let last = shown.table();
    let tree = &mut shown.page.layout.layout.tree;
    let fits = (0..tree.nodes.len() as u32)
        .find(|&e| tree.n(e).kind == Kind::Fits)
        .unwrap();
    tree.choose(fits, 1 - tree.n(fits).choice);
    assert_ne!(last, shown.table());
}

#[test]
fn children_in_another_order_are_read_again() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    let last = shown.table();
    let tree = &mut shown.page.layout.layout.tree;
    let parent = (0..tree.nodes.len() as u32)
        .find(|&e| tree.children(e).len() == 2)
        .unwrap();
    let mut children = tree.children(parent).to_vec();
    children.reverse();
    tree.set_children(parent, &children);
    assert_ne!(last, shown.table());
}

#[test]
fn a_slider_that_moved_without_a_new_state_is_read_again() {
    let bytes = bytes(PAGE);
    let mut shown = Shown::open(&bytes);
    let last = shown.table();
    shown.view.scene().unwrap().sliders[0].current = 9.;
    assert!(shown.view.keeps(&shown.page.session, &shown.page.layout));
    assert_eq!(last, shown.table());
}

#[test]
fn a_state_that_no_control_reads_keeps_the_table() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    shown.table();
    for value in 1..4 {
        shown.set(IDLE, value);
        assert!(shown.is_untouched());
        shown.table();
    }
    shown.set(TILT, 20);
    assert!(!shown.is_untouched());
    shown.table();
}

#[test]
fn a_direction_that_turns_with_an_empty_change_is_read_again() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    let last = shown.table();
    shown.surface.right_to_left = true;
    shown.set(IDLE, 1);
    assert_eq!(shown.page.session.changed(), Some(&[][..]));
    assert_ne!(last, shown.table());
}

#[test]
fn a_change_before_an_empty_one_is_read() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    shown.table();
    shown.set(TILT, 20);
    shown.set(IDLE, 1);
    assert_eq!(shown.page.session.changed(), Some(&[][..]));
    shown.table();
}

#[test]
fn a_table_read_before_the_layout_followed_is_not_kept() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    shown.table();
    let page = &mut shown.page;
    let tilt = Event::Set(TILT, crate::session::Input::Int(20));
    page.session.step(&[tilt]).unwrap();
    shown.view.sync(&page.session, &mut page.layout).unwrap();
    shown.set(IDLE, 1);
    shown.table();
}

#[test]
fn a_pinned_row_is_let_go_when_no_control_changed() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    shown.table();
    shown.view.pin_row(1, 4.).unwrap();
    shown.set(IDLE, 1);
    shown.table();
}

#[test]
fn a_table_whose_read_failed_is_not_kept() {
    let (small, large) = (bytes(SHAPE), bytes(PAGE));
    let mut shown = Shown::open(&small);
    shown.table();
    let mut other = Shown::open(&large);
    other.set(SlotId(3), 1);
    let layout = &mut shown.page.layout;
    assert!(shown.view.sync(&other.page.session, layout).is_err());
    shown.set(IDLE, 1);
    shown.table();
}

#[test]
fn a_new_theme_is_read_again_and_changes_no_control() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    let last = shown.table();
    assert!(shown.view.keeps(&shown.page.session, &shown.page.layout));
    shown.surface.dark = !shown.surface.dark;
    shown.step();
    assert!(!shown.view.keeps(&shown.page.session, &shown.page.layout));
    assert_eq!(last, shown.table());
}

#[test]
fn a_kept_table_of_controls_equals_a_fresh_one() {
    let bytes = bytes(PAGE);
    let actions = ["flip", "lock", "fold", "turn", "next", "drop", "fill"];
    let (mut kept, mut focused, mut untouched) = (0, 0, 0);
    for seed in 1..=6u64 {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut surface = surface();
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
        for step in 0..STEPS {
            surface.now += 1. / 60.;
            if random.below(40) == 0 {
                change(&mut random, &mut surface);
            }
            let row = [crate::session::Input::Int(random.below(20) as i64)];
            let level = [crate::session::Input::Double(random.below(10) as f64 / 10.)];
            let events = match random.below(120) {
                0..8 => vec![Event::Handler(random.pick(&actions), &[])],
                8 => vec![Event::Handler("lift", &row)],
                9 => vec![Event::Handler("slide", &level)],
                _ => Vec::new(),
            };
            let event = match input(&mut random, surface.viewport) {
                Control::Traverse { .. } if seed % 2 == 0 => {
                    let point = random.point(surface.viewport);
                    wheel(&mut random, point)
                }
                event => event,
            };
            let timed = TimedInput {
                time: surface.now,
                event,
            };
            let tap = |_, local: Option<Point>, _| Tap {
                local: local.unwrap_or_default(),
                window: Point::default(),
                modifiers: 0,
            };
            page.step_inputs(&events, &[timed], surface, &mut Host, tap)
                .unwrap();
            let state = page.interaction.as_mut().unwrap();
            if state.view.is_untouched(&page.session, &page.layout) {
                untouched += 1;
            } else if state.view.keeps(&page.session, &page.layout) {
                kept += 1;
                focused += usize::from(state.controls.focus.is_some());
            } else {
                continue;
            }
            let [left, right] = tables(&mut state.view, &page.session, &mut page.layout);
            assert_eq!(left, right, "seed {seed}, step {step}, {event:?}");
        }
    }
    assert!(kept > STEPS && focused > STEPS, "{kept} kept, {focused} focused");
    assert!(untouched > STEPS / 2, "{untouched} untouched");
}

#[test]
fn follow_pointer_survives_non_tracking_control_and_clears_on_draw() {
    let bytes = bytes(SHAPE);
    let mut shown = Shown::open(&bytes);
    assert!(!shown.page.follows_pointer);
    shown.page.follow_pointer();
    assert!(shown.page.follows_pointer);
    let hover = TimedInput {
        time: shown.surface.now,
        event: Control::Hover {
            point: Point { x: 10., y: 10. },
            leave_local: None,
            content_changed: false,
        },
    };
    let tap = |_, local: Option<Point>, _| Tap {
        local: local.unwrap_or_default(),
        window: Point::default(),
        modifiers: 0,
    };
    shown
        .page
        .step_inputs(&[], &[hover], shown.surface, &mut Host, tap)
        .unwrap();
    assert!(shown.page.follows_pointer);
    shown.set(IDLE, 1);
    assert!(!shown.page.follows_pointer);
}
