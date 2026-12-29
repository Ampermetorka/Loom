use super::*;
use loom_runtime::controls::step_slider::{Lens, fade};

fn track() -> Track {
    let edges = Edges {
        top: 12.,
        leading: 14.,
        bottom: 12.,
        trailing: 14.,
    };
    Track::new(LoomVectorPoint { x: 400., y: 70. }, 4, edges, true, &[], 1.)
}

fn shown(value: f64) -> State {
    let change = State::default().show(value, 4, false, 0.);
    assert!(change.accepted);
    change.state
}

fn press(s: State, index: usize, reduce: bool, time: f64) -> Change {
    let t = track();
    let point = LoomVectorPoint {
        x: t.geometry().center(index),
        y: 47.,
    };
    let change = s.press(t, point, true, reduce, time);
    assert!(change.accepted);
    change
}

fn pick(s: State, index: usize, time: f64) -> Change {
    let release = press(s, index, false, time).state.release(false, time);
    assert!(release.accepted);
    release
}

#[test]
fn drag_preserves_fractional_position_until_release_snaps_to_the_nearest_step() {
    let t = track();
    let miss = shown(0.).press(t, LoomVectorPoint { x: 200., y: 8. }, true, false, 10.);
    assert!(!miss.accepted && !miss.state.pressed);
    let down = press(miss.state, 2, false, 10.);
    assert_eq!(down.from, 0.);
    assert!(down.state.lifted);
    assert_eq!(
        down.state.slider().settle(10.),
        Some(Settle {
            from: 0.,
            to: 2.,
            begin: 10.
        })
    );
    let drag = down.state.drag(t, t.geometry().center(1) + t.per * 0.25);
    assert!(drag.accepted && drag.state.pressed);
    assert_eq!(drag.state.position, 1.25);
    assert_eq!(drag.state.slider().settle(10.), None);
    let up = drag.state.release(false, 11.);
    assert!(up.accepted);
    assert_eq!((up.from, up.index, up.changes), (1.25, 1, true));
    assert_eq!(
        up.state.slider().settle(11.3),
        Some(Settle {
            from: 1.25,
            to: 1.,
            begin: 11.
        })
    );
    assert_eq!(up.state.slider().settle(11.4), None);
    assert!(!up.state.pressed);
    assert_eq!(up.state.position, 1.);
    assert!(!up.state.drag(t, 0.).accepted);
}

#[test]
fn second_press_samples_the_settle_in_progress() {
    let first = press(shown(0.), 3, false, 10.);
    let second = press(first.state, 1, false, 10.1);
    let from = second.from;
    assert!(from > 0.1 && from < 2.9);
    assert_eq!(first.state.slider().position(10.1), from);
    assert_eq!(
        second.state.slider().settle(10.1),
        Some(Settle {
            from,
            to: 1.,
            begin: 10.1
        })
    );
}

#[test]
fn reduced_motion_skips_lift_and_both_settles() {
    let down = press(shown(0.), 3, true, 10.);
    assert_eq!(down.from, 0.);
    assert!(!down.state.lifted);
    assert_eq!(down.state.slider().settle(10.), None);
    assert_eq!(down.state.slider().position(10.), 3.);
    let up = down.state.release(true, 10.);
    assert!(up.accepted && up.changes);
    assert_eq!(up.state.slider().settle(10.), None);
}

#[test]
fn lens_checks_enabled_only_while_lifted_or_installed() {
    let idle = shown(0.);
    let mut checks = 0;
    assert_eq!(
        idle.slider().lens(false, false, || {
            checks += 1;
            true
        }),
        Lens::Unchanged
    );
    assert_eq!(checks, 0);
    let down = press(idle, 2, false, 10.).state;
    assert_eq!(
        down.slider().lens(false, false, || {
            checks += 1;
            true
        }),
        Lens::Update
    );
    assert_eq!(checks, 1);
    assert_eq!(down.slider().lens(true, false, || false), Lens::Remove);
    let up = down.release(false, 10.1);
    assert!(up.accepted);
    assert_eq!(up.state.slider().lens(true, false, || true), Lens::Update);
}

#[test]
fn thumb_fades_fast_at_first_under_the_lens() {
    let samples = [0., 0.05, 0.1, 0.15, 0.2].map(|t| (fade(t) * 100.).round());
    assert_eq!(samples, [0., 38., 68., 91., 100.]);
}

#[test]
fn reduced_motion_on_release_preserves_the_selection_and_removes_the_lens() {
    let down = press(shown(0.), 2, false, 10.).state;
    assert!(down.lifted && down.slider().settle(10.).is_some());
    let up = down.release(true, 10.1);
    assert!(up.accepted && up.changes);
    assert_eq!(up.index, 2);
    assert_eq!(up.state.slider().settle(10.1), None);
    assert_eq!(up.state.slider().lens(true, true, || true), Lens::Remove);
}

#[test]
fn chosen_step_waits_for_host_confirmation_or_hold_expiry() {
    let choose = |s| {
        let up = press(s, 2, false, 10.).state.release(true, 10.);
        assert!(up.accepted);
        up.state
    };
    let end = 10. + 0.42 + 1.;
    let first = choose(shown(0.));
    assert_eq!(first.slider().held_until(), Some(end));
    let held = first.show(0., 4, false, end);
    assert!(!held.accepted);
    assert_eq!(held.state.current, 2);
    let expired = held.state.show(0., 4, false, end + 0.01);
    assert!(expired.accepted);
    assert_eq!(expired.state.current, 0);
    let confirmed = choose(expired.state).show(2., 4, false, 10.5);
    assert!(!confirmed.accepted);
    let next = confirmed.state.show(1., 4, false, 10.6);
    assert!(next.accepted);
    assert_eq!(next.state.current, 1);
    let shorter = choose(next.state).show(1., 2, true, 10.1);
    assert!(shorter.accepted);
    assert_eq!(shorter.state.current, 1);
    let dropped = choose(shorter.state)
        .drop_commit()
        .state
        .show(0., 4, false, 10.1);
    assert!(dropped.accepted);
    assert_eq!(dropped.state.current, 0);
}

#[test]
fn releasing_on_the_host_step_leaves_the_next_update_free() {
    let same = pick(shown(1.), 1, 10.);
    assert!(!same.changes);
    let next = same.state.show(3., 4, false, 10.);
    assert!(next.accepted);
    assert_eq!(next.state.current, 3);
}

#[test]
fn returning_to_host_step_changes_only_while_another_step_is_reported() {
    let first = pick(shown(0.), 3, 10.);
    assert!(first.changes);
    let back = pick(first.state, 0, 10.1);
    assert!(!back.changes);
    let third = pick(back.state, 3, 10.2);
    assert!(third.changes);
    let pending = third.state.report(3).state.show(0., 4, false, 10.7);
    assert!(!pending.accepted);
    let back = pick(pending.state, 0, 10.8);
    assert!(back.changes);
    let confirmed = back.state.report(0).state.show(0., 4, false, 11.3);
    assert!(!confirmed.accepted);
    let same = pick(confirmed.state, 0, 11.4);
    assert!(!same.changes);
    let third = pick(same.state, 3, 11.5);
    assert!(third.changes);
    let changed = third.state.report(3).state.show(3., 4, true, 11.6);
    assert!(changed.accepted);
    assert!(!pick(changed.state, 3, 11.7).changes);
}

#[test]
fn refused_step_is_forgotten_after_hold() {
    let pending = pick(shown(0.), 3, 10.).state.report(3);
    let expired = pending.state.show(0., 4, false, 60.);
    assert!(expired.accepted);
    assert!(!pick(expired.state, 0, 61.).changes);
}

#[test]
fn cancellation_restores_the_host_position_and_ends_the_press() {
    let idle = shown(1.).cancel();
    assert!(!idle.accepted);
    let cancelled = press(idle.state, 3, false, 10.).state.cancel();
    assert!(cancelled.accepted);
    assert_eq!(cancelled.state.current, 1);
    assert_eq!(cancelled.state.slider().position(10.), 1.);
    assert!(!cancelled.state.release(false, 10.).accepted);
}

#[test]
fn release_without_steps_ends_the_press() {
    let empty = press(shown(1.), 3, false, 10.).state.show(1., 0, true, 10.);
    assert!(empty.accepted);
    let up = empty.state.release(false, 11.);
    assert!(!up.accepted && !up.state.pressed);
    let restored = up.state.show(1., 4, true, 12.);
    assert!(restored.accepted);
    assert_eq!(restored.state.slider().position(12.), 1.);
}

#[test]
fn nudges_stop_at_both_ends_and_on_an_empty_track() {
    let top = shown(2.).nudge(5);
    assert!(top.accepted);
    assert_eq!(top.index, 3);
    let beyond = top.state.nudge(1);
    assert!(!beyond.accepted);
    let bottom = beyond.state.nudge(-9);
    assert!(bottom.accepted);
    assert_eq!(bottom.index, 0);
    assert!(!bottom.state.nudge(-1).accepted);
    let empty = State::default().show(0., 0, false, 0.);
    assert!(empty.accepted);
    assert!(!empty.state.nudge(1).accepted);
}
