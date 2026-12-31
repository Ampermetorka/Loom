use loom_game::{FixedClock, MAX_TIME_SCALE};

fn run(clock: &mut FixedClock, frame_hz: f64, seconds: f64) -> Vec<i64> {
    (0..(seconds * frame_hz).round() as usize).map(|_| clock.advance(1.0 / frame_hz)).collect()
}

fn near(a: f64, b: f64, accuracy: f64) -> bool {
    (a - b).abs() <= accuracy
}

#[test]
fn steps_are_the_same_at_every_display_rate() {
    let (mut a, mut b) = (FixedClock::default(), FixedClock::default());
    assert!(run(&mut a, 60.0, 3.0).iter().all(|&steps| steps == 2));
    assert!(run(&mut b, 120.0, 3.0).iter().all(|&steps| steps == 1));
    assert_eq!((a.steps(), b.steps(), a.alpha()), (360, 360, 0.0));
    for hz in [30.0, 75.0, 90.0, 144.0, 165.0, 240.0] {
        let mut clock = FixedClock::new(120, 8);
        run(&mut clock, hz, 10.0);
        assert_eq!(clock.steps(), 1200, "{hz} Hz");
    }
}

#[test]
fn pause_time_scale_and_dropped_steps() {
    let mut clock = FixedClock::new(60, 4);
    clock.paused = true;
    assert_eq!(clock.advance(1.0), 0);
    clock.paused = false;
    clock.set_time_scale(0.25);
    run(&mut clock, 60.0, 4.0);
    assert_eq!(clock.steps(), 60);
    clock.set_time_scale(f64::NAN);
    assert_eq!(clock.time_scale(), 1.0);
    clock.set_time_scale(100.0);
    assert_eq!(clock.time_scale(), MAX_TIME_SCALE);
    clock.set_time_scale(1.0);
    let before = clock.steps();
    assert_eq!(clock.advance(10.0), 4);
    assert_eq!(clock.steps() - before, 4);
    assert!(clock.dropped() > 0);
    assert_eq!([60.0, 15.0, 50.0].map(|rate| FixedClock::ticks_every(120, rate)), [2, 8, 3]);
}

#[test]
fn fractional_tick_rates_keep_their_exact_step_interval() {
    for (hz, rate, steps) in [(84, 5.6_f64, 15), (57, 2.28, 25), (120, 120.0 / 13.0, 13)] {
        assert_eq!(FixedClock::ticks_every(hz, rate), steps);
        assert_eq!(FixedClock::ticks_every(hz, rate.next_down()), steps + 1);
        assert_eq!(FixedClock::ticks_every(hz, rate.next_up()), steps);
    }
}

#[test]
fn alpha_between_steps() {
    let mut clock = FixedClock::new(60, 4);
    assert_eq!(clock.advance(1.0 / 120.0), 0);
    assert!(near(clock.alpha().into(), 0.5, 1e-6));
    assert_eq!(clock.advance(1.0 / 120.0), 1);
    assert!(near(clock.alpha().into(), 0.0, 1e-6));
}

#[test]
fn reset_clears_the_time_of_earlier_rates() {
    let mut clock = FixedClock::default();
    assert_eq!(clock.advance(1.0 / 60.0), 2);
    clock.set_hz(60);
    assert_eq!(clock.advance(1.0 / 60.0), 1);
    assert!(near(clock.time(), 1.0 / 30.0, 1e-12));
    clock.reset();
    assert_eq!((clock.time(), clock.steps()), (0.0, 0));
    assert_eq!(clock.advance(1.0 / 60.0), 1);
    assert!(near(clock.time(), 1.0 / 60.0, 1e-12));
}

#[test]
fn numbers_at_the_limits() {
    let mut clock = FixedClock::new(i64::MAX, i64::MIN);
    assert_eq!((clock.hz(), clock.max_steps()), (1000, 1));
    for seconds in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        assert_eq!(clock.advance(seconds), 0);
    }
    assert_eq!(clock.advance(f64::MAX), 1);
    assert_eq!(FixedClock::ticks_every(i64::MAX, 1e-300), i64::MAX);
    assert_eq!(FixedClock::ticks_every(120, f64::NAN), i64::MAX);
}
