use super::{
    loom_drag_offer, loom_drop_action, loom_drop_follow, loom_drop_inside, loom_drop_removed,
    loom_text_service,
};
use loom_runtime::controls::text_drop::DragOffer;

#[test]
fn only_a_place_within_the_dragged_text_is_inside() {
    let inside: Vec<usize> = (3..=8).filter(|&i| loom_drop_inside(i, 4, 3)).collect();
    assert_eq!(inside, [5, 6]);
    assert!(!loom_drop_inside(5, -1, 0));
}

#[test]
fn text_moves_within_its_editor_and_is_copied_from_elsewhere() {
    assert_eq!(loom_drop_action(true, true, false, true), 2);
    assert_eq!(loom_drop_action(true, true, false, false), 1);
    assert_eq!(loom_drop_action(true, false, false, true), 1);
    assert_eq!(loom_drop_action(false, false, true, false), 3);
    assert_eq!(loom_drop_action(false, true, false, false), 0);
}

#[test]
fn the_dragged_text_goes_away_only_when_it_was_moved() {
    assert!(loom_drop_removed(4, 3, true, 7));
    assert!(!loom_drop_removed(4, 3, false, 7));
    assert!(!loom_drop_removed(4, 3, true, 6));
}

#[test]
fn a_read_only_editor_offers_only_a_copy() {
    let offer = |copy, movable, delete| DragOffer {
        copy,
        movable,
        delete,
    };
    assert_eq!(loom_drag_offer(true, true), offer(true, true, false));
    assert_eq!(loom_drag_offer(false, true), offer(true, false, true));
    assert_eq!(loom_drag_offer(true, false), offer(true, false, false));
    assert_eq!(loom_drag_offer(false, false), offer(true, false, false));
}

#[test]
fn dragged_text_follows_edits_around_it_and_is_lost_when_edited() {
    let start = |location, length, delta| loom_drop_follow(4, 3, location, length, delta);
    assert_eq!(start(0, 2, 2), 6);
    assert_eq!(start(1, 0, -2), 2);
    assert_eq!(start(4, 1, 1), 5);
    assert_eq!(start(7, 5, 5), 4);
    assert!(start(5, 1, 1) < 0);
    assert!(start(3, 1, -1) < 0);
}

#[test]
fn a_service_needs_a_selection_to_send_and_an_editor_to_return() {
    assert!(!loom_text_service(false, false, false, false, true, true));
    assert!(loom_text_service(true, true, false, false, true, false));
    assert!(!loom_text_service(true, true, false, false, false, true));
    assert!(!loom_text_service(true, false, false, false, true, true));
    assert!(loom_text_service(false, false, true, true, false, true));
    assert!(!loom_text_service(false, false, true, true, true, false));
    assert!(!loom_text_service(true, true, true, false, true, true));
    assert!(loom_text_service(true, true, true, true, true, true));
}
