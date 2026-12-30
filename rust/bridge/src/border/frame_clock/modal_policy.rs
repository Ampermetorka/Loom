use super::order::{Choice, Member, Order, Overlay, Request};
use super::presentation::Entrance;
use super::{
    Frame, LandingPlace, Point, Rect, Style, loom_modal_end, loom_modal_flight, loom_modal_order, loom_modal_overlay, loom_modal_player, loom_modal_presentation,
    loom_modal_redirect, loom_modal_track,
};

#[test]
fn a_passive_modal_has_no_effect_no_content_below_and_takes_no_mouse() {
    let passive = loom_modal_presentation(true, true, true, true, false, false, Entrance::default());
    assert!(!passive.visual_effect);
    assert!(!passive.content_below);
    assert!(!passive.redirects_mouse);
    assert!(!passive.releases_pointer_lock);
    let active = loom_modal_presentation(true, true, true, false, false, false, Entrance::default());
    assert!(active.visual_effect);
    assert!(active.content_below);
    assert!(active.redirects_mouse);
    assert!(active.releases_pointer_lock);
}

#[test]
fn a_modal_blocks_scroll_unless_it_redirects() {
    assert!(loom_modal_presentation(false, false, false, false, false, false, Entrance::default()).blocks_scroll);
    assert!(!loom_modal_presentation(false, false, true, false, false, false, Entrance::default()).blocks_scroll);
}

#[test]
fn a_full_screen_modal_is_not_repositioned_and_a_sheet_only_without_content_below() {
    assert!(!loom_modal_presentation(false, false, false, false, true, false, Entrance::default()).repositions);
    assert!(loom_modal_presentation(false, false, false, false, false, true, Entrance::default()).repositions);
    assert!(!loom_modal_presentation(false, true, false, false, false, true, Entrance::default()).repositions);
    assert!(!loom_modal_presentation(false, false, false, false, false, false, Entrance::default()).repositions);
}

#[test]
fn a_modal_hears_keys_unless_passive_and_presses_only_when_it_redirects() {
    let heard = |redirects, passive| {
        let modal = loom_modal_presentation(false, false, redirects, passive, false, false, Entrance::default());
        (modal.monitors_keys, modal.monitors_presses, modal.binds_escape)
    };
    assert_eq!(heard(false, true), (false, false, false));
    assert_eq!(heard(true, true), (false, false, false));
    assert_eq!(heard(false, false), (true, false, true));
    assert_eq!(heard(true, false), (true, true, false));
}

#[test]
fn only_a_rising_animated_sheet_grows_from_a_picture() {
    for bits in 0..32 {
        let bit = |index: i32| bits & (1 << index) != 0;
        let entrance = Entrance { rises: bit(0), animated: bit(1), reduced: bit(4) };
        let modal = loom_modal_presentation(false, bit(3), false, false, bit(2), false, entrance);
        assert_eq!(modal.grows, bits == 0b00011);
        assert_eq!(modal.morphs, bits & 0b01110 == 0b00010);
    }
    let passive = loom_modal_presentation(false, true, false, true, false, false, Entrance { animated: true, rises: true, reduced: false });
    assert!(passive.morphs && passive.grows);
}

#[test]
fn the_stack_is_read_and_marked_in_place() {
    let sheet = Member { here: true, shown: true, blocks: true, attached: true, alpha: 0.6, ..Member::default() };
    let mut members = [sheet, Member { blur: true, sets_blur: true, alpha: 0., ..sheet }, sheet];
    let answer = loom_modal_order(members.as_mut_ptr(), 3, 2, false);
    assert_eq!(answer, Order { keys: 2, top: 2, blur: 1, dimmed: 0 });
    assert_eq!(members.map(|member| member.sets_blur), [false, true, false]);
    assert_eq!(loom_modal_order(std::ptr::null_mut(), 3, 2, false), Order::NONE);
    let overlays = [Overlay { window: 4, main: 1, source: 2 }];
    let child = Request { window: 2, parent: 1, ..Request::default() };
    assert_eq!(loom_modal_overlay(overlays.as_ptr(), 1, child), Choice { existing: 0, creates: false });
    assert_eq!(loom_modal_overlay(std::ptr::null(), 1, child), Choice::NONE);
}

#[test]
fn a_region_is_selected_only_without_a_source_view() {
    assert!(loom_modal_flight(false, false, true, false).select_region);
    assert!(!loom_modal_flight(false, true, true, false).select_region);
    assert!(!loom_modal_flight(false, false, false, false).select_region);
}

#[test]
fn the_container_is_restored_before_a_morph_starts() {
    assert!(loom_modal_flight(false, false, false, false).restore_container);
    assert!(!loom_modal_flight(true, false, false, false).restore_container);
}

#[test]
fn after_a_morph_the_source_view_is_held_before_the_region() {
    assert!(!loom_modal_flight(false, true, true, false).hold_view);
    assert!(!loom_modal_flight(false, true, true, false).hold_region);
    assert!(loom_modal_flight(true, true, true, false).hold_view);
    assert!(!loom_modal_flight(true, true, true, false).hold_region);
    assert!(!loom_modal_flight(true, false, true, false).hold_view);
    assert!(loom_modal_flight(true, false, true, false).hold_region);
    assert!(!loom_modal_flight(true, false, false, false).hold_view);
    assert!(!loom_modal_flight(true, false, false, false).hold_region);
}

#[test]
fn a_live_landing_neither_dims_nor_fades() {
    let landing = |live| {
        let flight = loom_modal_flight(false, false, false, live);
        (flight.resumes, flight.dim, flight.fade)
    };
    assert_eq!(landing(true), (true, 0., 0.));
    assert_eq!(landing(false), (false, 0.4, 0.15));
}

#[test]
fn a_modal_strips_its_border_full_screen_or_over_content_and_accepts_chrome_or_content() {
    assert!(loom_modal_presentation(false, false, false, false, true, false, Entrance::default()).strip_border);
    assert!(loom_modal_presentation(false, true, false, false, false, false, Entrance::default()).strip_border);
    assert!(!loom_modal_presentation(false, false, false, false, false, false, Entrance::default()).strip_border);
    assert!(loom_modal_presentation(false, false, false, false, false, false, Entrance::default()).accepts_chrome);
    assert!(loom_modal_presentation(false, false, true, false, false, false, Entrance::default()).accepts_content);
    assert!(!loom_modal_presentation(false, false, true, false, false, false, Entrance::default()).accepts_chrome);
}

#[test]
fn only_the_animation_in_play_ends_an_opening_and_only_an_opening_is_retargeted() {
    let control = Rect::new(10., 20., 40., 30.);
    let modal = Rect::new(100., 50., 300., 400.);
    let next = Rect::new(110., 70., 280., 360.);
    let open = |opening, modal: Rect| {
        let style = Style { radius: 18., control_radius: 8., border: 1., alpha: 1., shadow: 0.26, corners: 15, has_control: true };
        let landing =
            LandingPlace { frame: Rect::ZERO, viewport: Rect::ZERO, origin: Point::default(), unit: Point::default(), live: false };
        loom_modal_player(style, control, modal, opening, modal, false, modal.size, Point::default(), landing, false)
    };
    let redirect = |id, to: Rect| loom_modal_redirect(id, to, to.size, 0.1, 0.26);
    let mut frames = [Frame::default(); 256];
    assert_ne!(open(true, Rect::ZERO).state, 0);
    let closing = open(false, modal);
    assert_eq!(closing.state, 0);
    assert!(!redirect(closing.id, next).valid);
    let player = open(true, modal).id;
    let mut track = |capacity| loom_modal_track(player, 1., frames.as_mut_ptr(), capacity);
    let first = track(256);
    assert!(first.count > 2 && first.duration > 0.);
    assert_eq!(track(first.count - 1).count, first.count);
    assert!(!redirect(player, modal).valid);
    assert!(redirect(player, next).valid);
    let second = track(256);
    assert_eq!((frames[0].valid, frames[second.count - 1].valid, frames[second.count].valid), (true, true, false));
    assert_eq!(frames[second.count - 1].rect, next);
    let stale = loom_modal_end(player, first.generation, false);
    assert!(stale.outdated && !stale.restore);
    let ended = loom_modal_end(player, second.generation, false);
    assert!(!ended.outdated && ended.restore && ended.show && ended.remove);
    assert!(!redirect(player, modal).valid);
    assert!(!loom_modal_end(player, 0, true).restore);
    for id in [closing.id, player] {
        crate::loom_bridge_free(id);
    }
}
