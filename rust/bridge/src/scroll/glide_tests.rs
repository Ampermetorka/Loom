use super::*;
use crate::free;

fn edges(limit: f64, bounces: bool) -> ScrollEdges {
    ScrollEdges {
        limit,
        length: 600.,
        top: bounces,
        bottom: bounces,
    }
}

fn plan(velocity: f64, limit: f64, bounces: bool) -> GlideResult {
    glide(
        10.,
        500.,
        velocity,
        edges(limit, bounces),
        2.,
        10.,
        1. / 120.,
    )
}

fn offset(plan: &GlideResult, time: f64) -> f64 {
    with::<GlidePlan, _>(plan.plan.id, |p| p.offset(time)).unwrap_or_default()
}

fn moments(plan: &GlideResult, rate: f64) -> impl Iterator<Item = f64> {
    let finish = plan.finish;
    (0..)
        .map(move |frame| 10. + f64::from(frame) * (1. / rate))
        .take_while(move |time| *time <= finish)
}

#[test]
fn a_bridge_glide_moves_one_way_and_rests() {
    let plan = plan(3000., 100_000., false);
    assert!((offset(&plan, 10.) - 500.).abs() <= 0.001);
    let offsets: Vec<f64> = moments(&plan, 60.)
        .map(|time| offset(&plan, time))
        .collect();
    assert!(offsets.len() > 10);
    assert!(offsets.is_sorted());
    assert_eq!(offset(&plan, plan.finish), plan.rest);
    let speed = with::<GlidePlan, _>(plan.plan.id, |p| p.speed(plan.finish));
    assert_eq!(speed, Some(0.));
    free(plan.plan.id);
}

#[test]
fn a_stiff_edge_stops_a_bridge_glide() {
    let stopped = plan(6000., 700., false);
    let free_run = plan(6000., 100_000., false);
    assert_eq!(stopped.rest, 700.);
    assert!(offset(&stopped, stopped.finish - 0.001) <= 700.);
    assert!(stopped.finish < free_run.finish);
    free(stopped.plan.id);
    free(free_run.plan.id);
}

#[test]
fn a_bouncing_edge_carries_a_bridge_glide_over_and_back() {
    let plan = plan(6000., 700., true);
    let peak = moments(&plan, 120.)
        .map(|time| offset(&plan, time))
        .fold(0., f64::max);
    assert!(peak > 700.);
    assert_eq!(plan.rest, 700.);
    let bouncing = with::<GlidePlan, _>(plan.plan.id, |p| p.is_bouncing(plan.finish));
    assert_eq!(bouncing, Some(true));
    free(plan.plan.id);
}

#[test]
fn a_moved_bridge_glide_keeps_its_course() {
    let first = plan(3000., 100_000., false);
    let moved = translate(first.plan.id, 300., 100_300.);
    assert_eq!(moved.finish, first.finish);
    assert_eq!(moved.rest, first.rest + 300.);
    let times: Vec<f64> = moments(&first, 120.).collect();
    assert!(times.len() > 10);
    for time in times {
        assert_eq!(offset(&moved, time), offset(&first, time) + 300.);
    }
    free(first.plan.id);
    free(moved.plan.id);
}

#[test]
fn a_bridge_glide_with_broken_numbers_ends() {
    for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let still = plan(broken, 100_000., false);
        assert_eq!(
            [still.finish, offset(&still, 10.), offset(&still, 20.)],
            [10., 500., 500.]
        );
        let bounded = plan(3000., broken, true);
        assert!(bounded.finish.is_finite());
        free(still.plan.id);
        free(bounded.plan.id);
    }
    let endless = glide(
        f64::INFINITY,
        500.,
        3000.,
        edges(100_000., false),
        2.,
        10.,
        1. / 120.,
    );
    let keys = samples(endless.plan.id, 10., endless.finish);
    let times = find::<GlideSamples>(keys.id).map(|s| s.times.clone());
    assert_eq!(times, Some(vec![10., f64::INFINITY]));
    free(keys.id);
    free(endless.plan.id);
}

fn display_plan(
    start: f64,
    anchor: f64,
    velocity: f64,
    limit: f64,
    phase: f64,
    rate: f64,
) -> GlideResult {
    let track = ScrollEdges {
        length: 400.,
        ..edges(limit, true)
    };
    glide(start, anchor, velocity, track, 2., phase, 1. / rate)
}

fn sampled(plan: &GlideResult, start: f64, limit: f64) -> std::sync::Arc<GlideSamples> {
    let answer = samples(plan.plan.id, start, limit);
    let track = find::<GlideSamples>(answer.id).unwrap();
    assert!(free(answer.id));
    assert_eq!(track.times.len(), answer.length);
    assert_eq!(track.offsets.len(), answer.length);
    track
}

fn shown(track: &GlideSamples, time: f64) -> f64 {
    let index = track.times.iter().rposition(|&t| t <= time).unwrap_or(0);
    track.offsets[index]
}

#[test]
fn a_stretched_release_toward_the_far_edge_starts_at_the_teleported_position() {
    let plan = display_plan(3., -10., 900., 100., 3., 120.);
    assert!(plan.finish > 3.);
    assert_eq!(plan.rest, 100.);
    assert_eq!(offset(&plan, 3.), 90.);
    let track = sampled(&plan, 3., plan.finish);
    assert_eq!(track.offsets.first(), Some(&90.));
    assert!(free(plan.plan.id));
}

#[test]
fn the_render_server_shows_whole_points_and_the_exact_destination() {
    let plan = display_plan(0., 800., 2000., 100_000., 0., 120.);
    let track = sampled(&plan, 0., plan.finish);
    assert_eq!(track.times.first(), Some(&0.));
    assert_eq!(track.times.last(), Some(&plan.finish));
    assert_eq!(track.offsets.last(), Some(&plan.rest));
    assert!(track.offsets.iter().all(|&y| y == y.round()));
    assert!(
        track.offsets[..track.offsets.len() - 1]
            .windows(2)
            .all(|pair| pair[0] < pair[1])
    );
    assert!(track.times.len() <= (plan.finish * 120.) as usize + 2);
    let partial = sampled(&plan, 0.1, 0.35);
    assert_eq!(partial.times.first(), Some(&0.1));
    assert_eq!(partial.times.last(), Some(&0.35));
    assert_eq!(partial.offsets.last(), Some(&offset(&plan, 0.35)));
    assert!(free(plan.plan.id));
}

#[test]
fn every_display_frame_shows_the_position_appkit_computes_for_it() {
    for rate in [60., 120.] {
        for velocity in [400., 3000., 12_000., 40_000., -3000.] {
            let plan = display_plan(5., 100_000., velocity, 400_000., 5.0031, rate);
            let track = sampled(&plan, 5., plan.finish);
            assert!(track.times.len() <= ((plan.finish - 5.) * rate) as usize + 3);
            let frames = (0..).map(|k| 5.0031 + f64::from(k) * (1. / rate));
            for time in frames.take_while(|&time| time < plan.finish + 0.1) {
                for jitter in [-0.45, 0., 0.45] {
                    assert_eq!(
                        shown(&track, time + jitter / rate),
                        offset(&plan, time),
                        "rate={rate} velocity={velocity} time={time} jitter={jitter}"
                    );
                }
            }
            assert!(free(plan.plan.id));
        }
    }
}

#[test]
fn momentum_end_keeps_the_frame_due_before_the_stop_is_displayed() {
    for rate in [60., 120.] {
        let frame = |k: f64| 5.0031 + k * (1. / rate);
        for velocity in [-3000., 3000.] {
            let plan = display_plan(5., 5000., velocity, 10_000., 5.0031, rate);
            let track = sampled(&plan, 5., plan.finish);
            let stop = frame(4.) + 0.0007;
            let next = frame(5.);
            assert_ne!(shown(&track, stop), shown(&track, next));
            for time in [stop, next - 0.0007, next] {
                let sample =
                    with::<GlidePlan, _>(plan.plan.id, |p| p.momentum_end_sample_time(time))
                        .unwrap();
                assert_eq!(shown(&track, sample), shown(&track, next));
            }
            assert!(free(plan.plan.id));
        }
    }
}

#[test]
fn a_bounce_is_sampled_at_the_display_frames_too() {
    let plan = display_plan(0., 1500., 3000., 1600., 0., 60.);
    assert!(!plan.bounce.is_nan());
    let track = sampled(&plan, 0., plan.finish);
    for k in 0..=(plan.finish * 60.) as usize + 6 {
        let time = k as f64 / 60.;
        assert_eq!(shown(&track, time), offset(&plan, time), "frame {k}");
    }
    assert_eq!(shown(&track, plan.finish + 1.), 1600.);
    assert!(free(plan.plan.id));
}
