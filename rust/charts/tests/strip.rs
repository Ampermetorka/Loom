use loom_charts::{
    RangeSelection, Span, page_index, page_range,
    strip::{Drag, Hit, begin, hit, is_changed, snapped},
};

const LEFT: f64 = 16.0;
const WIDTH: f64 = 100.0;

fn at(x: f64, range: Span, paged: bool) -> Hit {
    hit(x, LEFT, WIDTH, range, paged)
}

fn press(x: f64, range: Span, clicks: u32, paged: bool) -> (Option<Drag>, Option<Span>) {
    begin(x, LEFT, WIDTH, range, clicks, paged).expect("a press")
}

fn moved(drag: Option<Drag>, x: f64, range: Span, least: f64) -> Option<Span> {
    drag.expect("a drag").moved(x, LEFT, WIDTH, range, least)
}

fn assert_near(range: Option<Span>, lower: f64, upper: f64) {
    let range = range.expect("a range");
    assert!((range.lower - lower).abs() < 1e-10 && (range.upper - upper).abs() < 1e-10, "{range:?}");
}

#[test]
fn the_middle_of_a_narrow_window_moves_it() {
    let range = Span::new(0.4, 0.45);
    assert_eq!(at(58.5, range, false), Hit::Pan);
    let (drag, next) = press(58.5, range, 1, false);
    assert_eq!(next, None);
    assert!(matches!(drag, Some(Drag::Pan(..))), "{drag:?}");
    assert_near(moved(drag, 68.5, range, 0.01), 0.5, 0.55);
    assert_near(moved(drag, -50.0, range, 0.01), 0.0, 0.05);
    assert_near(moved(drag, 160.0, range, 0.01), 0.95, 1.0);
}

#[test]
fn the_ends_of_a_narrow_window_resize_it_down_to_the_least_range() {
    let range = Span::new(0.4, 0.45);
    assert_eq!(at(55.0, range, false), Hit::Lower);
    assert_eq!(at(62.0, range, false), Hit::Upper);
    let (lower, _) = press(55.0, range, 1, false);
    assert_near(moved(lower, 50.0, range, 0.02), 0.35, 0.45);
    assert_near(moved(lower, 70.0, range, 0.02), 0.43, 0.45);
    let (upper, _) = press(62.0, range, 1, false);
    assert_near(moved(upper, 72.0, range, 0.02), 0.4, 0.55);
    assert_near(moved(upper, 40.0, range, 0.02), 0.4, 0.42);
    assert_eq!(moved(upper, 62.0, range, 0.02), None);
}

#[test]
fn a_press_beside_the_window_brings_it_and_a_double_click_shows_everything() {
    let range = Span::new(0.4, 0.6);
    let (drag, next) = press(17.0, range, 1, false);
    assert_near(next, 0.0, 0.2);
    assert_near(moved(drag, 27.0, Span::new(0.0, 0.2), 0.01), 0.1, 0.3);
    assert_eq!(press(58.0, range, 2, false), (None, Some(Span::new(0.0, 1.0))));
    assert_eq!(begin(0.0, 0.0, 1.0, range, 1, false), None);
}

#[test]
fn a_strip_of_days_does_not_resize_and_stops_at_whole_days() {
    let range = Span::new(0.25, 0.5);
    assert_eq!(at(41.0, range, true), Hit::Pan);
    let (drag, next) = press(41.0, range, 2, true);
    assert_eq!(next, None);
    let day = |x: f64| snapped(drag.unwrap().next(x, LEFT, WIDTH, range, 0.01).unwrap(), 4);
    assert_near(Some(day(66.0)), 0.5, 0.75);
    assert!(!is_changed(range, day(42.0)));
    assert_near(press(110.0, range, 1, true).1.map(|next| snapped(next, 4)), 0.75, 1.0);

    let beside =
        |range: Span, offset: i64| page_range(page_index((range.lower + range.upper) / 2.0, 4) as i64 + offset, 4);
    assert_eq!(beside(range, -1), Span::new(0.0, 0.25));
    assert_eq!(beside(Span::new(0.75, 1.0), 1), Span::new(0.75, 1.0));
    assert_eq!(press(42.0, range, 2, true).1, None);
}

const OUTSIDE: Span = Span::new(0.2, 1.0);
const DRAGGED: Span = Span::new(0.4, 0.8);

fn dragged() -> RangeSelection {
    let mut selection = RangeSelection::default();
    selection.configure(OUTSIDE, false, true);
    selection.select(DRAGGED);
    selection
}

#[test]
fn a_dragged_range_stays_until_the_page_gives_another_range_or_new_data() {
    let mut selection = dragged();
    selection.configure(OUTSIDE, false, false);
    assert_eq!(selection.range(), DRAGGED);
    selection.configure(Span::new(0.1, 0.9), false, false);
    assert_eq!(selection.range(), Span::new(0.1, 0.9));

    let mut selection = dragged();
    selection.configure(OUTSIDE, false, true);
    assert_eq!(selection.range(), OUTSIDE);
}

#[test]
fn the_dragged_range_returns_after_a_day_was_opened() {
    let mut selection = dragged();
    selection.configure(Span::new(0.0, 1.0), true, true);
    assert_eq!(selection.range(), Span::new(0.0, 1.0));
    selection.select(Span::new(0.3, 0.8));
    selection.configure(OUTSIDE, false, true);
    assert_eq!(selection.range(), DRAGGED);
}

#[test]
fn a_drag_inside_a_day_does_not_change_the_range_outside() {
    let mut selection = RangeSelection::default();
    selection.configure(OUTSIDE, false, true);
    selection.configure(OUTSIDE, true, false);
    selection.select(Span::new(0.3, 0.8));
    assert_eq!(selection.range(), Span::new(0.3, 0.8));
    selection.configure(Span::new(0.1, 0.9), false, false);
    assert_eq!(selection.range(), Span::new(0.1, 0.9));
}
