use super::{
    loom_glide_blend_start, loom_glide_blends, loom_glide_frame, loom_glide_matches,
    loom_glide_reach, loom_glide_refresh, loom_wheel_distance,
};

#[test]
fn a_late_frame_target_steps_past_now_by_whole_periods() {
    assert!((loom_glide_frame(1.5, 1.2, 0.016) - 1.5).abs() <= 1e-9);
    assert!((loom_glide_frame(1.0, 1.05, 0.02) - 1.06).abs() <= 1e-9);
    assert!((loom_glide_frame(0.0, 0.01, 0.) - 1.0 / 60.).abs() <= 1e-9);
}

#[test]
fn a_paced_step_blends_only_without_a_glide_a_track_or_overscroll() {
    assert!(loom_glide_blends(false, 2, 1.0 / 60., false, 0.));
    assert!(!loom_glide_blends(true, 2, 1.0 / 60., false, 0.));
    assert!(!loom_glide_blends(false, 1, 1.0 / 60., false, 0.));
    assert!(!loom_glide_blends(false, 2, 1.0 / 60., true, 0.));
    assert!(!loom_glide_blends(false, 2, 1.0 / 60., false, 1.));
}

#[test]
fn a_paced_delta_matches_a_real_move_near_the_requested_one() {
    assert!(!loom_glide_matches(0.5, 0.5, true));
    assert!(loom_glide_matches(4.0, 0., false));
    assert!(loom_glide_matches(4.0, 4.2, true));
    assert!(!loom_glide_matches(4.0, 5.0, true));
}

#[test]
fn a_paced_blend_starts_one_paced_frame_before_the_target_but_not_before_now() {
    assert!((loom_glide_blend_start(2.0, 0.04, 2, 1.95) - 1.98).abs() <= 1e-9);
    assert!((loom_glide_blend_start(2.0, 0.04, 2, 1.99) - 1.99).abs() <= 1e-9);
}

#[test]
fn lookahead_refreshes_half_an_interval_early_and_reaches_no_further_than_what_is_left() {
    assert!(loom_glide_refresh(1.0, 1.0, 1.0, 1.5));
    assert!(!loom_glide_refresh(0.9, 1.0, 1.0, 1.5));
    assert_eq!(loom_glide_reach(20., 50., 0.5, 100., true), 25.);
    assert_eq!(loom_glide_reach(20., 50., 0.5, 10., false), -10.);
    assert_eq!(loom_glide_reach(0.5, 0.5, 1., 10., true), 0.);
}

#[test]
fn a_coarse_wheel_counts_lines_and_a_sideways_move_is_no_distance() {
    assert_eq!(
        loom_wheel_distance(0., -2., true, false, 0., 0., false, false, false, false),
        2.
    );
    assert_eq!(
        loom_wheel_distance(0., -2., false, false, 0., 0., false, false, false, false),
        48.
    );
    assert_eq!(
        loom_wheel_distance(-7., 0., true, false, 0., 0., false, false, false, false),
        0.
    );
}
