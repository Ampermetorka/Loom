mod common;

use common::Json;
use loom_motion::*;

fn edges(furthest: f64, bounces: bool) -> Edges {
    Edges { furthest, length: 600.0, bounces_at_start: bounces, bounces_at_end: bounces }
}

fn plan(velocity: f64, furthest: f64, bounces: bool) -> GlidePlan {
    GlidePlan::new(10.0, 500.0, velocity, edges(furthest, bounces), 2.0, None)
}

fn moments(plan: &GlidePlan, rate: f64) -> impl Iterator<Item = f64> {
    let finish = plan.finish();
    (0..).map(move |frame| 10.0 + f64::from(frame) / rate).take_while(move |time| *time <= finish)
}

#[test]
fn a_glide_moves_one_way_and_rests() {
    let plan = plan(3000.0, 100_000.0, false);
    assert!((plan.offset(10.0) - 500.0).abs() < 0.001);
    let offsets: Vec<f64> = moments(&plan, 60.0).map(|time| plan.offset(time)).collect();
    assert!(offsets.len() > 10 && offsets.is_sorted());
    assert_eq!((plan.offset(plan.finish()), plan.speed(plan.finish())), (plan.rest(), 0.0));
}

#[test]
fn a_stiff_edge_stops_the_glide() {
    let stopped = plan(6000.0, 700.0, false);
    assert_eq!(stopped.rest(), 700.0);
    assert!(stopped.offset(stopped.finish() - 0.001) <= 700.0);
    assert!(stopped.finish() < plan(6000.0, 100_000.0, false).finish());
}

#[test]
fn a_bouncing_edge_overshoots_and_returns() {
    let plan = plan(6000.0, 700.0, true);
    assert!(moments(&plan, 120.0).any(|time| plan.offset(time) > 700.0));
    assert_eq!(plan.rest(), 700.0);
    assert!(plan.is_bouncing(plan.finish()));
}

#[test]
fn sampled_keys_replay_the_plan() {
    let plan = plan(3000.0, 100_000.0, false);
    let mut samples = GlideSamples::default();
    plan.samples(10.0, None, &mut samples);
    let GlideSamples { times, offsets } = &samples;
    assert_eq!((times[0], times[times.len() - 1]), (10.0, plan.finish()));
    assert_eq!(offsets[offsets.len() - 1], plan.rest());
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
    for index in 1..=20 {
        let time = plan.frames().frame(f64::from(index));
        let key = times.iter().rposition(|key| *key <= time).unwrap();
        assert!((offsets[key] - plan.offset(time)).abs() < 0.001);
    }
}

#[test]
fn momentum_overshoots_the_edge_and_returns() {
    let track = Edges { furthest: 1000.0, length: 400.0, bounces_at_start: true, bounces_at_end: true };
    let plan = GlidePlan::new(0.0, 1000.0, 3000.0, track, 1.0, None);
    let offsets: Vec<f64> = (1..=120).map(|frame| plan.offset(f64::from(frame) / 60.0)).collect();
    let peak = offsets.iter().copied().fold(0.0, f64::max);
    assert!((peak - (1000.0 + 0.31 * 3000.0 / 12.5 * (-1_f64).exp())).abs() <= 1.5);
    assert_eq!(offsets[119], 1000.0);
}

#[test]
fn the_time_of_a_place_is_the_time_when_the_glide_is_there() {
    let plan = plan(3000.0, 100_000.0, false);
    let half = (plan.anchor() + plan.rest()) / 2.0;
    let time = plan.time_reaching(half);
    assert!(time > 10.0 && time < plan.finish());
    assert!((plan.offset(time) - half).abs() <= 1.0);
    assert_eq!(plan.time_reaching(400.0), 10.0);
    assert_eq!(plan.time_reaching(plan.rest() + 1.0), f64::INFINITY);
}

#[test]
fn a_moved_glide_keeps_its_course() {
    let first = plan(3000.0, 100_000.0, false);
    let moved = first.translated(300.0, 100_300.0);
    assert_eq!(moved.finish(), first.finish());
    assert_eq!(moved.rest(), first.rest() + 300.0);
    for time in moments(&first, 120.0) {
        assert_eq!(moved.offset(time), first.offset(time) + 300.0);
    }
}

#[test]
fn broken_frame_periods_become_a_sixtieth() {
    for period in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(GlideFrames::new(3.0, period).period(), 1.0 / 60.0);
    }
    assert_eq!(GlideFrames::new(3.0, 0.5).frame(4.0), 5.0);
    assert_eq!(GlideFrames::new(3.0, 0.5).nearest_index(5.2), 4.0);
}

#[test]
fn a_glide_without_a_known_finish_still_ends() {
    let mut samples = GlideSamples::default();
    plan(f64::NAN, 500.0, false).samples(10.0, None, &mut samples);
    assert!(samples.times.len() < 10);
}

fn display_plan(
    start: f64,
    anchor: f64,
    velocity: f64,
    limit: f64,
    phase: f64,
    rate: f64,
) -> GlidePlan {
    let track = Edges { length: 400., ..edges(limit, true) };
    GlidePlan::new(start, anchor, velocity, track, 2., Some(GlideFrames::new(phase, 1. / rate)))
}

fn sampled(plan: &GlidePlan, start: f64, limit: f64) -> GlideSamples {
    let mut track = GlideSamples::default();
    plan.samples(start, Some(limit), &mut track);
    assert_eq!(track.times.len(), track.offsets.len());
    track
}

fn shown(track: &GlideSamples, time: f64) -> f64 {
    let index = track.times.iter().rposition(|&t| t <= time).unwrap_or(0);
    track.offsets[index]
}

#[test]
fn a_stretched_release_toward_the_far_edge_starts_at_the_teleported_position() {
    let plan = display_plan(3., -10., 900., 100., 3., 120.);
    assert!(plan.finish() > 3.);
    assert_eq!((plan.rest(), plan.offset(3.)), (100., 90.));
    let track = sampled(&plan, 3., plan.finish());
    assert_eq!(track.offsets.first(), Some(&90.));
}

#[test]
fn the_render_server_shows_whole_points_and_the_exact_destination() {
    let plan = display_plan(0., 800., 2000., 100_000., 0., 120.);
    let track = sampled(&plan, 0., plan.finish());
    assert_eq!(track.times.first(), Some(&0.));
    assert_eq!(track.times.last(), Some(&plan.finish()));
    assert_eq!(track.offsets.last(), Some(&plan.rest()));
    assert!(track.offsets.iter().all(|&y| y == y.round()));
    assert!(
        track.offsets[..track.offsets.len() - 1]
            .windows(2)
            .all(|pair| pair[0] < pair[1])
    );
    assert!(track.times.len() <= (plan.finish() * 120.) as usize + 2);
    let partial = sampled(&plan, 0.1, 0.35);
    assert_eq!(partial.times.first(), Some(&0.1));
    assert_eq!(partial.times.last(), Some(&0.35));
    assert_eq!(partial.offsets.last(), Some(&plan.offset(0.35)));
}

#[test]
fn every_display_frame_shows_the_position_appkit_computes_for_it() {
    for rate in [60., 120.] {
        for velocity in [400., 3000., 12_000., 40_000., -3000.] {
            let plan = display_plan(5., 100_000., velocity, 400_000., 5.0031, rate);
            let track = sampled(&plan, 5., plan.finish());
            assert!(track.times.len() <= ((plan.finish() - 5.) * rate) as usize + 3);
            let frames = (0..).map(|k| 5.0031 + f64::from(k) * (1. / rate));
            for time in frames.take_while(|&time| time < plan.finish() + 0.1) {
                for jitter in [-0.45, 0., 0.45] {
                    assert_eq!(
                        shown(&track, time + jitter / rate),
                        plan.offset(time),
                        "rate={rate} velocity={velocity} time={time} jitter={jitter}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_sample_track_ends_at_its_rest() {
    let edges = Edges { furthest: 2000., length: 500., bounces_at_start: true, bounces_at_end: true };
    let plan = GlidePlan::new(1.02, 120., 500., edges, 2., Some(GlideFrames::new(1., 1. / 120.)));
    assert!(plan.finish() > 1.02 && plan.rest() > 120.);
    let track = sampled(&plan, 1.02, plan.finish());
    assert_eq!(track.times.len(), track.offsets.len());
    assert_eq!(track.offsets.last(), Some(&plan.rest()));
    let endless = GlidePlan::new(f64::INFINITY, 500., 3000., edges, 2., Some(GlideFrames::new(10., 1. / 120.)));
    let track = sampled(&endless, 10., endless.finish());
    assert_eq!(track.times, [10., f64::INFINITY]);
    assert_eq!(track.offsets.last(), Some(&endless.rest()));
}

#[test]
fn momentum_end_keeps_the_frame_due_before_the_stop_is_displayed() {
    for rate in [60., 120.] {
        let frame = |k: f64| 5.0031 + k * (1. / rate);
        for velocity in [-3000., 3000.] {
            let plan = display_plan(5., 5000., velocity, 10_000., 5.0031, rate);
            let track = sampled(&plan, 5., plan.finish());
            let stop = frame(4.) + 0.0007;
            let next = frame(5.);
            assert_ne!(shown(&track, stop), shown(&track, next));
            for time in [stop, next - 0.0007, next] {
                let sample =
                    plan.momentum_end_sample_time(time);
                assert_eq!(shown(&track, sample), shown(&track, next));
            }
        }
    }
}

#[test]
fn a_bounce_is_sampled_at_the_display_frames_too() {
    let plan = display_plan(0., 1500., 3000., 1600., 0., 60.);
    assert!(plan.bounce_time().is_some());
    let track = sampled(&plan, 0., plan.finish());
    for k in 0..=(plan.finish() * 60.) as usize + 6 {
        let time = k as f64 / 60.;
        assert_eq!(shown(&track, time), plan.offset(time), "frame {k}");
    }
    assert_eq!(shown(&track, plan.finish() + 1.), 1600.);
}

fn recorded(group: &str) -> Vec<(GlidePlan, Json)> {
    let Json::Record(mut groups) = Json::fixture("swift-glide.json") else { panic!("no groups") };
    let (furthest, far) = if group == "stiff" {
        (vec![1600.], false)
    } else {
        (vec![20_000., 20_000., 10_000., 100_000., 5000., 5000., 5000., 5000., 1600., 1600.], true)
    };
    let Some(Json::List(models)) = groups.remove(group) else { panic!("no {group}") };
    assert_eq!(models.len(), furthest.len());
    let start = if far { 10. } else { 0. };
    let plan = |model: &Json, furthest| {
        let track = Edges { furthest, length: 400., bounces_at_start: true, bounces_at_end: far };
        GlidePlan::new(start, model.get("origin").number(), model.get("velocity").number(), track, 2., None)
    };
    models.into_iter().zip(furthest).map(|(model, furthest)| (plan(&model, furthest), model)).collect()
}

#[test]
fn a_plan_is_the_recorded_momentum_of_appkit() {
    for (plan, model) in recorded("basic") {
        let name = format!("{} {}", plan.anchor(), plan.momentum().input().velocity);
        let duration = model.get("durationUntilStop").number();
        assert_eq!(plan.anchor(), model.get("origin").number(), "{name}");
        assert_eq!(plan.momentum().input().velocity, model.get("velocity").number(), "{name}");
        assert!((plan.finish() - 10. - duration).abs() <= 1e-12, "{name}");
        assert!((plan.rest() - model.get("destinationOrigin").number()).abs() <= 1e-9, "{name}");
        let positions = model.get("positions").numbers();
        assert!(positions.len() >= (duration * 1000.) as usize + 6, "{name}");
        for (i, position) in positions.iter().enumerate() {
            assert!((plan.offset(10. + i as f64 / 1000.) - position).abs() <= 1e-9, "{name} ms {i}");
        }
    }
}

#[test]
fn a_stiff_edge_stops_the_recorded_glide_where_it_arrives() {
    for (plan, model) in recorded("stiff") {
        assert_eq!((plan.rest(), plan.bounce_time()), (1600., None));
        assert!(plan.finish() < model.get("durationUntilStop").number());
        for step in 0..=((plan.finish() + 0.5) * 100.) as usize {
            assert!(plan.offset(step as f64 / 100.) <= 1600.);
        }
        assert_eq!(plan.offset(plan.finish()), 1600.);
        assert!((plan.offset(plan.finish() - 0.0001) - 1600.).abs() <= 1.);
        assert_eq!(GlidePlan::new(0., 1600., 3000., *plan.edges(), 2., None).finish(), 0.);
    }
}

#[test]
fn a_glide_with_broken_numbers_ends() {
    for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let still = plan(broken, 100_000., false);
        assert_eq!([still.finish(), still.offset(10.), still.offset(20.)], [10., 500., 500.]);
        assert!(plan(3000., broken, true).finish().is_finite());
    }
}
