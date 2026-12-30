use super::{
    Frame, LandingPlace, Point, Rect, Size, Style, loom_modal_delays_close, loom_modal_end, loom_modal_events, loom_modal_player,
    loom_modal_presentation, loom_modal_redirect, loom_modal_source, loom_modal_track, loom_modal_visibility,
};

#[test]
fn a_passive_modal_has_no_effect_no_content_below_and_takes_no_mouse() {
    let passive = loom_modal_presentation(true, true, true, true, false, false);
    assert!(!passive.visual_effect);
    assert!(!passive.content_below);
    assert!(!passive.redirects_mouse);
    assert!(!passive.releases_pointer_lock);
    let active = loom_modal_presentation(true, true, true, false, false, false);
    assert!(active.visual_effect);
    assert!(active.content_below);
    assert!(active.redirects_mouse);
    assert!(active.releases_pointer_lock);
}

#[test]
fn a_modal_blocks_scroll_unless_it_redirects_and_input_unless_closing_or_passive() {
    assert!(loom_modal_presentation(false, false, false, false, false, false).blocks_scroll);
    assert!(!loom_modal_presentation(false, false, true, false, false, false).blocks_scroll);
    assert!(loom_modal_visibility(false, false, false, false).blocks_input);
    assert!(!loom_modal_visibility(false, true, false, false).blocks_input);
    assert!(!loom_modal_visibility(false, false, true, false).blocks_input);
}

#[test]
fn a_full_screen_modal_is_not_repositioned_and_a_sheet_only_without_content_below() {
    assert!(!loom_modal_presentation(false, false, false, false, true, false).repositions);
    assert!(loom_modal_presentation(false, false, false, false, false, true).repositions);
    assert!(!loom_modal_presentation(false, true, false, false, false, true).repositions);
    assert!(!loom_modal_presentation(false, false, false, false, false, false).repositions);
}

#[test]
fn a_bound_modal_installs_no_events_again() {
    let bound = loom_modal_events(true, false, true, false, false);
    assert!(!bound.install_window_close_observer);
    assert!(!bound.try_window_escape_handler);
    assert!(!bound.monitor_keys);
    assert!(!bound.monitor_presses);
}

#[test]
fn modal_events_follow_the_overlay_the_window_and_the_redirect() {
    let passive = loom_modal_events(false, true, true, true, false);
    assert!(!passive.install_window_close_observer);
    assert!(!passive.try_window_escape_handler);
    assert!(!passive.monitor_keys);
    assert!(!passive.monitor_presses);
    let window = loom_modal_events(false, false, true, false, false);
    assert!(window.install_window_close_observer);
    assert!(window.try_window_escape_handler);
    assert!(window.monitor_keys);
    assert!(!window.monitor_presses);
    let redirect = loom_modal_events(false, false, true, false, true);
    assert!(redirect.install_window_close_observer);
    assert!(!redirect.try_window_escape_handler);
    assert!(redirect.monitor_keys);
    assert!(redirect.monitor_presses);
    let no_window = loom_modal_events(false, false, false, false, false);
    assert!(!no_window.install_window_close_observer);
    assert!(!no_window.try_window_escape_handler);
    assert!(no_window.monitor_keys);
    assert!(!no_window.monitor_presses);
}

#[test]
fn a_modal_closes_unless_closing_morphs_with_a_common_source_and_delays_a_timed_close() {
    assert!(loom_modal_visibility(false, false, false, false).can_close);
    assert!(!loom_modal_visibility(false, true, false, false).can_close);
    assert!(loom_modal_visibility(false, false, false, true).try_morph);
    assert!(!loom_modal_visibility(false, false, false, false).try_morph);
    assert!(loom_modal_delays_close(0.2));
    assert!(!loom_modal_delays_close(0.));
}

#[test]
fn a_region_is_selected_only_without_a_source_view() {
    assert!(loom_modal_source(false, false, true).select_region);
    assert!(!loom_modal_source(false, true, true).select_region);
    assert!(!loom_modal_source(false, false, false).select_region);
}

#[test]
fn the_container_is_restored_before_a_morph_starts_and_an_attached_modal_is_presented() {
    assert!(loom_modal_source(false, false, false).restore_container);
    assert!(!loom_modal_source(true, false, false).restore_container);
    assert!(loom_modal_visibility(true, false, false, false).presented);
    assert!(!loom_modal_visibility(true, true, false, false).presented);
}

#[test]
fn after_a_morph_the_source_view_is_held_before_the_region() {
    assert!(!loom_modal_source(false, true, true).hold_view);
    assert!(!loom_modal_source(false, true, true).hold_region);
    assert!(loom_modal_source(true, true, true).hold_view);
    assert!(!loom_modal_source(true, true, true).hold_region);
    assert!(!loom_modal_source(true, false, true).hold_view);
    assert!(loom_modal_source(true, false, true).hold_region);
    assert!(!loom_modal_source(true, false, false).hold_view);
    assert!(!loom_modal_source(true, false, false).hold_region);
}

#[test]
fn a_modal_strips_its_border_full_screen_or_over_content_and_accepts_chrome_or_content() {
    assert!(loom_modal_presentation(false, false, false, false, true, false).strip_border);
    assert!(loom_modal_presentation(false, true, false, false, false, false).strip_border);
    assert!(!loom_modal_presentation(false, false, false, false, false, false).strip_border);
    assert!(loom_modal_presentation(false, false, false, false, false, false).accepts_chrome);
    assert!(loom_modal_presentation(false, false, true, false, false, false).accepts_content);
    assert!(!loom_modal_presentation(false, false, true, false, false, false).accepts_chrome);
    assert!(loom_modal_visibility(true, false, false, false).presented);
    assert!(!loom_modal_visibility(true, true, false, false).presented);
    assert!(!loom_modal_visibility(false, false, false, false).presented);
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
