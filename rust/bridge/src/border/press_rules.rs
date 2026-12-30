use super::{loom_shown_extend, loom_shown_unit};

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
