use super::{loom_shown_extend, loom_shown_origin, loom_shown_pressed, loom_shown_unit};
use crate::scroll::ControlRect;

#[test]
fn a_shift_click_extends_the_selection_both_ways() {
    for (index, start, end) in [(2, 2, 8), (11, 5, 11), (6, 5, 8), (-1, 5, 8)] {
        let range = loom_shown_extend(5, 8, index);
        assert_eq!((range.start, range.end), (start, end));
    }
}

#[test]
fn only_the_third_click_takes_the_paragraph() {
    let units = |whole| {
        (1..=5)
            .map(|clicks| loom_shown_unit(clicks, whole))
            .collect::<Vec<u8>>()
    };
    assert_eq!(units(false), [0, 1, 2, 1, 1]);
    assert_eq!(units(true), [0, 3, 2, 3, 3]);
}

#[test]
fn a_small_move_is_still_a_press() {
    assert!(loom_shown_pressed(10.2, 20.2, 11.9, 20.));
    assert!(!loom_shown_pressed(10.2, 20.2, 13., 20.));
    assert!(!loom_shown_pressed(10.2, 20.2, 10., 23.));
}

#[test]
fn text_is_placed_in_its_content_like_the_renderer() {
    let origin = |width, height, center, end| {
        let content = ControlRect {
            x: 8.,
            y: 4.,
            width: 100.,
            height: 30.,
        };
        let origin = loom_shown_origin(content, width, height, center, end);
        (origin.x, origin.y)
    };
    assert_eq!(origin(61., 16., false, false), (8., 11.));
    assert_eq!(origin(61., 16., true, false), (28., 11.));
    assert_eq!(origin(61., 16., false, true), (47., 11.));
    assert_eq!(origin(161., 46., false, true), (8., 4.));
}
