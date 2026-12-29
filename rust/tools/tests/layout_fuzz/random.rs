use super::{
    generator::{Shape, WORDS, source},
    text::{Words, font, text_metrics},
};
use crate::{
    dice::Dice,
    layout_support::{open, property},
    page_source::try_page,
};
use loom_runtime::{
    layout::{
        box_model::Size,
        page::PageLayout,
        style::flag,
        tree::{Kind, bit},
    },
    model::{Frame, SlotId, Trust},
    session::{Event, Input, Session},
};
use std::{ops::Range, sync::OnceLock, thread};

const NORMAL: usize = 300;

fn normal_document(seed: usize) -> Option<&'static [u8]> {
    static NORMAL_PAGES: [OnceLock<Option<Vec<u8>>>; NORMAL] = [const { OnceLock::new() }; NORMAL];
    NORMAL_PAGES[seed]
        .get_or_init(|| try_page(&source(seed, Shape::Normal)).ok())
        .as_deref()
}

const NUMBERS: [Input<'static>; 8] = [
    Input::Null,
    Input::Int(0),
    Input::Int(4),
    Input::Int(10),
    Input::Double(37.5),
    Input::Int(80),
    Input::Int(150),
    Input::Int(300),
];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Shot {
    order: Vec<(Kind, u32)>,
    frames: Vec<Option<Frame>>,
    content: Vec<Size>,
    choices: Vec<u16>,
    stale: Vec<usize>,
}

pub(super) fn watch(page: &PageLayout, session: &Session<'_>, check_text: bool) -> Shot {
    let mut result = Shot::default();
    let mut pending = vec![page.root()];
    while let Some(e) = pending.pop() {
        let node = page.layout.n(e);
        let style = page.layout.style(e);
        result.order.push((node.kind, node.row));
        if style.has(flag::HIDDEN) {
            result.frames.push(None);
            continue;
        }
        if node.kind == Kind::Text
            && node.frame.width > 0.0
            && !node.text_width.is_nan()
            && check_text
        {
            let at = page.instance(e).unwrap();
            let laid = if node.text_width == -1.0 {
                page.layout.memo(e).unwrap().text_width
            } else {
                f64::from(node.text_width)
            };
            let inner = (node.frame.width - style.padding.horizontal()).max(0.0);
            if laid != inner {
                let (text, _) = page.content(session, at).unwrap();
                let limit = property(session, at as usize, 27)
                    .and_then(|v| session.values().integer(v))
                    .unwrap_or(0);
                let size = font(session, at as usize);
                if text_metrics(&text, laid, limit, size) != text_metrics(&text, inner, limit, size)
                {
                    result.stale.push(result.frames.len());
                }
            }
        }
        result.frames.push(Some(node.frame));
        if matches!(node.kind, Kind::Scroll | Kind::HScroll) {
            result.content.push(page.layout.content(e));
        }
        if node.kind == Kind::Fits {
            result.choices.push(node.choice);
        }
        pending.extend(page.layout.children(e).iter().rev().copied());
    }
    result
}

fn same_layout(hot: &Shot, cold: &Shot, seed: usize, step: usize, size: Size) {
    let context = || format!("seed {seed}, step {step}, viewport {size:?}");
    assert!(
        hot.stale.is_empty(),
        "{} stale texts {:?}",
        context(),
        hot.stale
    );
    assert_eq!(hot.order, cold.order, "{} element order", context());
    assert_eq!(
        hot.frames.len(),
        cold.frames.len(),
        "{} frame count",
        context()
    );
    for (at, (warm, fresh)) in hot.frames.iter().zip(&cold.frames).enumerate() {
        assert_eq!(warm, fresh, "{} element {at}", context());
    }
    assert_eq!(hot.choices, cold.choices, "{} choices", context());
    assert_eq!(hot.content, cold.content, "{} content sizes", context());
}

fn fresh(session: &Session<'_>, viewport: Size) -> Shot {
    let mut page = PageLayout::default();
    page.layout(session, &mut Words::default(), viewport)
        .unwrap();
    watch(&page, session, false)
}

#[test]
fn random_widths_match_fresh_layout() {
    for seed in 0..NORMAL {
        let data = normal_document(seed).unwrap_or_else(|| panic!("compile seed {seed}"));
        let session = open(data, &[], Trust::Untrusted);
        let cold = open(data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        let mut words = Words::default();
        let mut dice = Dice(
            0xe8a3_3ad1_024c_137b_u64
                .wrapping_add((seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)),
        );
        for step in 0..32 {
            let area = Size {
                width: dice.next(3200) as f64 / 4.0,
                height: 800.0,
            };
            page.layout(&session, &mut words, area).unwrap();
            same_layout(
                &watch(&page, &session, true),
                &fresh(&cold, area),
                seed,
                step,
                area,
            );
        }
    }
}

fn random_value(dice: &mut Dice, slot: u32) -> Input<'static> {
    match slot {
        0..5 => Input::Text(WORDS[dice.next(WORDS.len())]),
        5..11 => NUMBERS[dice.next(NUMBERS.len())],
        11..15 => Input::Bool(dice.next(2) == 0),
        _ => Input::Int(dice.next(4) as i64),
    }
}

fn random_edits(shape: Shape, seeds: Range<usize>) -> usize {
    let mut compiled = 0;
    for seed in seeds {
        let wide;
        let data = if matches!(shape, Shape::Wide) {
            wide = try_page(&source(seed, shape)).ok();
            wide.as_deref()
        } else {
            normal_document(seed)
        };
        let Some(data) = data else { continue };
        compiled += 1;
        let mut session = open(data, &[], Trust::Untrusted);
        let mut cold = None;
        let mut page = PageLayout::default();
        let mut words = Words::default();
        let mut viewport = Size {
            width: 320.0,
            height: 800.0,
        };
        let mut state = std::collections::BTreeMap::new();
        let mut dice = Dice(
            0xbeef_0000_1234_5678_u64
                .wrapping_add((seed as u64).wrapping_mul(0x2545_f491_4f6c_dd1d)),
        );
        page.layout(&session, &mut words, viewport).unwrap();
        for step in 0..120 {
            let roll = dice.next(10);
            if roll < 2 {
                viewport.width = [90.0, 150.0, 233.5, 320.0, 500.0][dice.next(5)];
                if dice.next(4) == 0 {
                    viewport.height = [260.0, 800.0, f64::INFINITY][dice.next(3)];
                }
            } else {
                for _ in 0..=dice.next(if roll == 9 { 3 } else { 1 }) {
                    let slot = dice.next(17) as u32;
                    let value = random_value(&mut dice, slot);
                    state.insert(slot, value);
                    session.step(&[Event::Set(SlotId(slot), value)]).unwrap();
                }
                cold = None;
            }
            page.layout(&session, &mut words, viewport).unwrap();
            let cold = cold.get_or_insert_with(|| {
                let inputs: Vec<_> = state
                    .iter()
                    .map(|(&slot, &value)| (SlotId(slot), value))
                    .collect();
                open(data, &inputs, Trust::Untrusted)
            });
            same_layout(
                &watch(&page, &session, true),
                &fresh(cold, viewport),
                seed,
                step,
                viewport,
            );
        }
    }
    compiled
}

#[test]
fn random_trees_and_edits_match_fresh_layout() {
    let compiled: usize = thread::scope(|scope| {
        [0..100, 100..200, 200..NORMAL]
            .map(|seeds| scope.spawn(move || random_edits(Shape::Normal, seeds)))
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .sum()
    });
    assert!(compiled > NORMAL * 9 / 10);
}

#[test]
fn grids_wraps_and_strips_match_fresh_layout() {
    assert!(random_edits(Shape::Wide, 0..100) > 90);
}

struct Side<'a> {
    state: Session<'a>,
    layout: PageLayout,
    words: Words,
}

impl<'a> Side<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            state: open(data, &[], Trust::Untrusted),
            layout: PageLayout::default(),
            words: Words::default(),
        }
    }

    fn resize(&mut self, viewport: Size) {
        self.layout
            .layout(&self.state, &mut self.words, viewport)
            .unwrap();
    }

    fn offset(&self) -> f64 {
        self.layout.layout.offset(self.layout.root()).y
    }

    fn max_offset(&self) -> f64 {
        self.layout.layout.max_offset(self.layout.root())
    }

    fn scroll_to(&mut self, y: f64) {
        self.layout.scroll_by(self.layout.root(), y - self.offset());
    }

    fn anchor(&mut self) -> Option<(u32, f64)> {
        let offset = self.offset();
        let column = self.layout.layout.children(self.layout.root())[0];
        let top = self.layout.layout.n(column).frame.y;
        let children = self.layout.layout.laid(column);
        (0..children.len())
            .map(|i| self.layout.layout.id(children, i))
            .find_map(|e| {
                let node = self.layout.layout.n(e);
                (offset > 0.5
                    && !node.has(bit::NEEDS)
                    && top + node.frame.y + node.frame.height > offset)
                    .then_some((e, top + node.frame.y - offset))
            })
    }

    fn shot(&self) -> Shot {
        watch(&self.layout, &self.state, true)
    }
}

fn resize_columns(seeds: Range<usize>) -> [usize; 7] {
    let (mut trees, mut resizes, mut deferred, mut anchored, mut history) = (0, 0, 0, 0, 0);
    let (mut live_measures, mut full_measures) = (0, 0);
    for seed in seeds {
        let Ok(bytes) = try_page(&source(seed, Shape::Work)) else {
            continue;
        };
        trees += 1;
        let (mut live, mut full) = (Side::new(&bytes), Side::new(&bytes));
        let mut viewport = Size {
            width: 320.0,
            height: 500.0,
        };
        let mut dice = Dice(
            0x11fe_0000_7e51_0000_u64
                .wrapping_add((seed as u64).wrapping_mul(0x2545_f491_4f6c_dd1d)),
        );
        live.resize(viewport);
        full.resize(viewport);
        for round in 0..12 {
            if dice.next(3) > 0 {
                live.scroll_to(dice.next(live.max_offset().max(1.0) as usize + 1) as f64);
                full.scroll_to(live.offset());
            }
            let before = (
                live.layout.layout.measure_count,
                full.layout.layout.measure_count,
            );
            live.layout.layout.visible_resize_only = true;
            for _ in 0..=dice.next(5) {
                if dice.next(4) == 0 {
                    let slot = dice.next(17) as u32;
                    let input = random_value(&mut dice, slot);
                    for side in [&mut live, &mut full] {
                        side.state.step(&[Event::Set(SlotId(slot), input)]).unwrap();
                    }
                } else if dice.next(5) == 0 {
                    live.scroll_to((live.offset() + dice.next(400) as f64 - 200.0).max(0.0));
                    full.scroll_to(live.offset());
                } else {
                    viewport.width = [90.0, 150.0, 233.5, 320.0, 333.0, 410.0, 500.0][dice.next(7)];
                    if dice.next(5) == 0 {
                        viewport.height = [300.0, 500.0, 800.0][dice.next(3)];
                    }
                }
                live.resize(viewport);
                full.resize(viewport);
                full.scroll_to(live.offset());
            }
            live_measures += live.layout.layout.measure_count - before.0;
            full_measures += full.layout.layout.measure_count - before.1;
            deferred += usize::from(live.layout.layout.has_deferred_resize());
            let held = live.anchor();
            live.layout.layout.visible_resize_only = false;
            if live.layout.layout.take_deferred_resize() {
                live.resize(viewport);
            }
            resizes += 1;
            let (hot, cold) = (live.shot(), full.shot());
            if hot != cold {
                let root = full.layout.root();
                full.layout.layout.tree.invalidate_subtree(root);
                full.resize(viewport);
                if full.shot() != cold {
                    history += 1;
                    break;
                }
                assert_eq!(
                    hot, cold,
                    "seed {seed}, round {round}, viewport {viewport:?}"
                );
            }
            if let Some((e, screen_y)) = held
                && live.offset() < live.max_offset()
                && live.offset() > 0.0
            {
                let column = live.layout.layout.children(live.layout.root())[0];
                assert_eq!(
                    live.layout.layout.n(column).frame.y + live.layout.layout.n(e).frame.y
                        - live.offset(),
                    screen_y,
                    "anchor in seed {seed}, round {round}",
                );
                anchored += 1;
            }
            full.scroll_to(live.offset());
            live.resize(viewport);
            full.resize(viewport);
        }
    }
    [
        trees,
        resizes,
        deferred,
        anchored,
        history,
        live_measures,
        full_measures,
    ]
}

#[test]
fn randomized_visible_resize_matches_full_layout() {
    const SEEDS: usize = 150;
    let mut totals = [0; 7];
    thread::scope(|scope| {
        let workers =
            [0..50, 50..100, 100..SEEDS].map(|seeds| scope.spawn(move || resize_columns(seeds)));
        for worker in workers {
            for (total, count) in totals.iter_mut().zip(worker.join().unwrap()) {
                *total += count;
            }
        }
    });
    let [
        trees,
        resizes,
        deferred,
        anchored,
        history,
        live_measures,
        full_measures,
    ] = totals;
    assert!(trees > SEEDS * 9 / 10);
    assert!(history < trees / 10);
    assert!(deferred > resizes / 2);
    assert!(anchored > resizes / 2);
    assert!(live_measures * 2 < full_measures);
}
