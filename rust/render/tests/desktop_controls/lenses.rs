use crate::{
    desktop_input::{Screen, near},
    pointer::surface,
    tabs::{chosen, moved, places, shut, slot, swapped},
};
use loom_runtime::{
    controls::{
        Point,
        tab_feedback::{Spring, Stretch},
        tabs::lifted,
    },
    model::Frame,
    page::Surface,
};

const BAR: &str = r##"
meta tabGroup = "tabs"
meta tabGroupState = "group"
state tabs = ["a", "b", "c", "d"]
state group = ["selected": 1, "reorder": false, "hidden": false]
state log = ""
on tabSelect(index, dragged) {
    log = log + "s" + str(index) + (dragged ? "d" : "") + ";"
    group = [...group, "selected": index]
}
on tabRepeat(index) { log = log + "r" + str(index) + ";" }
on tabReorder(from, to) { log = log + "m" + str(from) + str(to) + ";" }
ZStack(alignment: .topLeading) {
    Rect().fill("#ffffff").frame(width: 440, height: 100)
    ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            for i in range(count(tabs)) key tabs[i] {
                ZStack(alignment: .topLeading) {
                    ZStack { Rect().fill("#00c000").frame(width: 24, height: 24) }.frame(width: 24, height: 24).margin(leading: 37, top: 8).id("tabs.icon." + tabs[i])
                }.frame(width: 98, height: 40).margin(leading: 4 + i * 98, top: 4).id("tabs.item." + tabs[i])
            }
        }.id("tabs.items").frame(width: 400, height: 48)
    }.id("tabs").frame(width: 400, height: 48).glass(radius: 24).margin(leading: 20, top: 26)
}.fillWidth().fillHeight()
"##;
const ROW: &str = ".id(\"tabs.items\")";
const HEIGHT: f64 = 50.;
const RESTS: [f64; 4] = [1., 1., 0., 0.];
const SIZE: Point = Point { x: 400., y: 48. };

#[derive(Clone, Copy, Debug)]
struct Look {
    frame: Frame,
    height: f64,
    optics: f64,
    lift: f64,
    moves: bool,
}

fn elastic(source: &str) -> String {
    format!("meta tabGroupElasticSelection = true\n{source}")
}

fn shiny(right_to_left: bool) -> Surface {
    Surface { flat_glass: false, right_to_left, ..surface(440., 100.) }
}

fn open(source: &str, has_lens: bool) -> Screen {
    let mut screen = Screen::open(source, shiny(false));
    screen.lens(has_lens);
    screen.frame();
    screen
}

fn item(index: usize, shift: f64) -> f64 {
    20. + 4. + 98. * index as f64 + 49. + shift
}

fn numbers(stretch: Stretch) -> [f64; 4] {
    [stretch.scale.x, stretch.scale.y, stretch.translation.x, stretch.translation.y]
}

impl Screen {
    fn lens_now(&self) -> Option<Look> {
        let shown = self.page.snapshot().unwrap();
        let ([x, y, width, height, _, own, optics, lift], moves) = shown.layout.tab_lens(self.now)?;
        Some(Look { frame: Frame { x, y, width, height }, height: own, optics, lift, moves })
    }

    fn look(&self) -> Look {
        self.lens_now().unwrap()
    }

    fn picked_lens(&self) -> Option<[f64; 7]> {
        self.page.snapshot().unwrap().layout.picked_tab_lens(self.now)
    }

    fn play_with(&mut self, seconds: f64, mut check: impl FnMut(Look)) -> Look {
        let start = self.now;
        for step in 1..=((seconds * 60.).round() as usize).max(1) {
            self.frame_at(start + step as f64 / 60.);
            check(self.look());
        }
        self.look()
    }

    fn play(&mut self, seconds: f64) -> Look {
        self.play_with(seconds, |_| ())
    }

    fn after(&mut self, pause: f64) {
        self.frame_at(self.now + pause);
    }

    fn rests_on(&self, index: usize) {
        let look = self.look();
        assert_eq!(look.frame, slot(index));
        assert!(look.optics <= 0.001 && !look.moves, "{look:?}");
        assert!(!self.wakes(), "a bar at rest asks for no frames");
    }

    fn press_tab(&mut self, index: usize, shift: f64) {
        self.down(item(index, shift), HEIGHT);
    }

    fn pull_tab(&mut self, index: usize, shift: f64) {
        self.drag_to(item(index, shift), HEIGHT);
    }

    fn leave_tab(&mut self, index: usize, shift: f64) {
        self.up(item(index, shift), HEIGHT);
    }

    fn interaction(&self) -> (Option<[f64; 4]>, Option<bool>, bool) {
        self.page.snapshot().unwrap().layout.tab_interaction().unwrap()
    }

    fn stretch(&self) -> [f64; 4] {
        self.page.snapshot().unwrap().layout.tab_stretch().unwrap()
    }
}

#[test]
fn a_press_lifts_the_lens_and_a_release_drops_it_where_it_lands() {
    let mut screen = open(BAR, true);
    screen.rests_on(1);
    screen.press_tab(1, 0.);
    let early = screen.play(0.05);
    assert!(screen.wakes());
    assert!(early.lift > 0. && early.lift < 1., "{early:?}");
    assert!(early.frame.width > slot(1).width, "{early:?}");
    let held = screen.play(3.);
    assert_eq!((held.frame, held.optics, held.lift), (lifted(slot(1), false), 1., 1.));
    assert!(!screen.wakes(), "a held lens that stands still asks for no frames");
    screen.leave_tab(1, 0.);
    let landing = screen.play(0.1);
    assert!(landing.optics > landing.lift, "the glass stays longer than the size: {landing:?}");
    screen.play(3.);
    screen.rests_on(1);
    assert_eq!(screen.told_log(), "r1;");
}

#[test]
fn only_a_lens_over_a_row_waits_before_it_drops() {
    for (source, waits) in [(BAR.to_owned(), true), (swapped(BAR, ROW, ""), false)] {
        let mut screen = open(&source, true);
        screen.press_tab(1, 0.);
        screen.play(0.05);
        screen.leave_tab(1, 0.);
        assert_eq!(screen.play(0.15).lift > 0.2, waits);
    }
}

#[test]
fn the_lens_follows_the_drag_and_lands_on_the_nearest_tab() {
    let mut screen = open(BAR, true);
    screen.press_tab(0, 0.);
    screen.play(1.);
    screen.pull_tab(0, 60.);
    assert_eq!(screen.play(3.).frame, lifted(moved(slot(0), 60., 0.), false));
    screen.pull_tab(3, 90.);
    assert_eq!(screen.play(3.).frame, lifted(slot(3), false), "the lens ends with the bar");
    screen.pull_tab(2, -20.);
    screen.leave_tab(2, -20.);
    assert_eq!(screen.told_log(), "s2d;");
    screen.play(3.);
    screen.rests_on(2);
}

#[test]
fn a_lens_on_its_way_to_a_pressed_tab_is_squashed() {
    let mut screen = open(BAR, true);
    screen.press_tab(3, 0.);
    let mut flattest = 1_f64;
    let look = screen.play_with(3., |look| flattest = flattest.min(look.frame.height / look.height));
    assert!(flattest < 0.97, "{flattest}");
    assert_eq!(look.frame, lifted(slot(3), false));
}

#[test]
fn a_tab_chosen_by_the_app_is_reached_without_a_lift() {
    let mut screen = open(BAR, true);
    screen.choose(0., 3, false, false);
    let mut seen = Vec::new();
    screen.play_with(3., |look| {
        assert_eq!([look.optics, look.lift], [0., 0.]);
        seen.push(look.frame.x);
    });
    assert!(seen.iter().any(|&x| x > slot(1).x + 20. && x < slot(3).x - 20.), "{seen:?}");
    screen.rests_on(3);
    let mut mirrored = Screen::open(BAR, shiny(true));
    mirrored.frame();
    mirrored.rests_on(2);
}

#[test]
fn reduced_motion_moves_the_lens_at_once_and_never_lifts_it() {
    let mut screen = open(&elastic(BAR), true);
    screen.surface.reduces_motion = true;
    screen.frame();
    screen.press_tab(2, 0.);
    screen.play(0.02);
    screen.rests_on(2);
    assert_eq!(screen.interaction(), (None, None, false));
    screen.leave_tab(2, 0.);
    screen.choose(screen.now, 0, false, false);
    screen.play(0.02);
    screen.rests_on(0);
}

#[test]
fn a_picked_tab_carries_a_lens_of_its_own() {
    let mut screen = open(&chosen(BAR, 1, true, false), true);
    screen.press_tab(0, 0.);
    screen.play(1.);
    assert_eq!(screen.picked_lens(), None);
    screen.pull_tab(1, 30.);
    screen.play(1.);
    let Frame { x, y, width, height } = lifted(moved(slot(1), 30., 0.), false);
    assert_eq!(screen.picked_lens(), Some([x, y, width, height, 1., 1., 0.]));
    assert_eq!(screen.marks().unwrap()[5], 0., "the lens of the selected tab waits until the picked one has landed");
    assert!(!screen.asks());
    screen.leave_tab(1, 30.);
    assert_eq!(screen.told_log(), "m01;");
    screen.play(0.05);
    let picked = screen.picked_lens().unwrap();
    assert!(picked[5] < 1. && picked[2] < 98. + 16., "{picked:?}");
    screen.play(3.);
    assert_eq!(screen.picked_lens(), None);
    assert_eq!(screen.marks().unwrap()[5], 1.);
    screen.rests_on(1);
}

#[test]
fn another_answer_of_the_app_ends_the_press_and_changes_the_marker() {
    for wish in [true, false] {
        let mut screen = open(&elastic(BAR), wish);
        let is_pressed = |screen: &Screen| screen.page.snapshot().unwrap().layout.tab_pressed();
        screen.press_tab(2, 0.);
        screen.after(0.5);
        assert!(is_pressed(&screen));
        screen.lens(!wish);
        screen.after(0.5);
        assert_eq!(screen.lens_now().is_none(), wish);
        assert!(!is_pressed(&screen));
        assert_eq!(screen.marker(screen.now), slot(1));
        assert_eq!(shut(&screen.marks().unwrap()), [0., 0.]);
        let shown = screen.page.snapshot().unwrap();
        assert_eq!(shown.layout.tab_pose_for_item(screen.element("tabs.item.c")), None);
        assert_eq!(screen.stretch(), RESTS);
        screen.leave_tab(2, 0.);
        assert_eq!(screen.told_log(), "");
        screen.lens(wish);
        screen.press_tab(2, 0.);
        assert_eq!(screen.lens_now().is_none(), !wish, "a press asks again");
    }
}

#[test]
fn an_elastic_bar_stretches_with_the_finger_and_springs_back() {
    for has_lens in [true, false] {
        let mut screen = open(&elastic(BAR), has_lens);
        let pulled = |shift: f64| {
            let start = Point { x: 53., y: 24. };
            let point = Point { x: 53. + shift, y: 24. };
            Some(numbers(match has_lens {
                true => Stretch::bar(SIZE, start, point),
                false => Stretch::tracking(SIZE, Point { x: shift, y: 0. }, 4.),
            }))
        };
        screen.press_tab(0, 0.);
        assert_eq!(screen.interaction().0, pulled(0.));
        screen.after(0.2);
        assert!(screen.asks());
        screen.pull_tab(0, -40.);
        assert_eq!(screen.interaction().0, pulled(if has_lens { 0. } else { -40. }), "a glass bar first lifts, then follows");
        screen.after(0.6);
        screen.pull_tab(0, -41.);
        assert_eq!(screen.interaction().0, pulled(-41.));
        assert_eq!(screen.interaction().1, has_lens.then_some(true));
        screen.leave_tab(0, -41.);
        assert_eq!(screen.interaction().0, Some(RESTS));
        screen.after(3.);
        screen.after(0.);
        assert_eq!(screen.interaction(), (None, None, false));
        assert!(!screen.asks());
    }
    let mut still = open(BAR, true);
    still.press_tab(0, 0.);
    assert_eq!(still.interaction().0, None, "only a bar that asks for it stretches");
}

#[test]
fn the_bar_uses_the_springs_of_its_lens() {
    for has_lens in [true, false] {
        let [lift, drop] = if has_lens { [Spring::BarLift, Spring::BarDrop] } else { [Spring::Lift, Spring::Drop] };
        let mut screen = open(&elastic(BAR), has_lens);
        let timing = |screen: &Screen| screen.page.snapshot().unwrap().layout.tab_stretch_curve();
        screen.press_tab(0, 0.);
        assert_eq!(timing(&screen), Some(lift.curve()));
        screen.after(0.6);
        screen.pull_tab(0, -40.);
        assert_eq!(timing(&screen), has_lens.then_some(lift.curve()));
        screen.leave_tab(0, -40.);
        assert_eq!(timing(&screen), Some(drop.curve()));
    }
}

#[test]
fn a_second_press_lifts_the_bar_from_where_it_is() {
    let mut screen = open(&elastic(BAR), true);
    screen.press_tab(0, 0.);
    screen.play(0.3);
    screen.leave_tab(0, 0.);
    screen.play(0.05);
    let shown = screen.stretch()[0];
    assert!(shown > 1.01, "{shown}");
    screen.press_tab(2, 0.);
    screen.frame();
    assert!(near(screen.stretch()[0], shown, 1e-9));
}

#[test]
fn an_elastic_bar_stretches_without_glass_too() {
    let plain = swapped(BAR, ".glass(radius: 24)", "");
    for has_lens in [true, false] {
        let mut screen = open(&elastic(&plain), has_lens);
        screen.press_tab(0, 0.);
        screen.after(1.);
        assert!(screen.stretch()[0] > 1.);
    }
}

#[test]
fn an_elastic_bar_lets_go_when_a_tab_is_picked() {
    let mut screen = open(&elastic(&chosen(BAR, 1, true, false)), true);
    screen.press_tab(0, 0.);
    screen.play(1.);
    assert!(screen.interaction().0.is_some());
    screen.pull_tab(1, 0.);
    screen.play(3.);
    assert_eq!(screen.interaction(), (None, None, true));
}

#[test]
fn a_press_that_turns_the_lens_on_lifts_it_too() {
    let mut screen = open(BAR, false);
    screen.lens(true);
    screen.press_tab(1, 0.);
    let early = screen.play(0.05);
    assert!(early.lift > 0. && early.lift < 1., "{early:?}");
    let held = screen.play(3.);
    assert_eq!([held.optics, held.lift], [1., 1.]);
}

#[test]
fn the_lens_leans_out_of_an_elastic_bar() {
    let mut screen = open(&elastic(BAR), true);
    screen.press_tab(3, 0.);
    screen.play(1.);
    screen.pull_tab(3, 200.);
    let look = screen.play(3.);
    assert!(look.frame.x > slot(3).x - 8. && look.frame.x < slot(3).x, "{look:?}");
    screen.leave_tab(3, 200.);
    screen.play(3.);
    screen.rests_on(3);
}

#[test]
fn tabs_may_overlap() {
    let source = format!("meta tabGroupOverlap = 10\n{}", chosen(BAR, 2, false, false));
    let place = places(4, 10.)[2];
    assert_ne!(place, slot(2));
    for wish in [true, false] {
        let mut screen = open(&source, wish);
        let marker = screen.marker(0.);
        assert_eq!(marker, place);
        assert_eq!(screen.lens_now().map(|look| look.frame), wish.then_some(place));
    }
}
