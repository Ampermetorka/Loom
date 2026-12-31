use loom_animation_clock::{FramePacer, Reason};

const NATIVE: f64 = 1.0 / 120.0;
const WARMUP: f64 = 0.125;
const DWELL: f64 = 1.0;

fn recovery_seconds() -> f64 {
    FramePacer::default().recovery_delay
}

struct Sim {
    pacer: FramePacer,
    now: f64,
    misses_after_switch: usize,
    switches: Vec<f64>,
    misses: usize,
    levels: Vec<i64>,
}

impl Sim {
    fn new() -> Self {
        Self { pacer: FramePacer::default(), now: 100.0, misses_after_switch: 0, switches: Vec::new(), misses: 0, levels: Vec::new() }
    }

    fn frame(&mut self, work: f64) -> bool {
        let period = self.pacer.divisor as f64 / 120.0;
        let changed = self.pacer.frame(self.now, period, self.now + work, work, NATIVE);
        let mut next = self.now + period;
        if work > period {
            self.misses += 1;
            if !self.switches.is_empty() {
                self.misses_after_switch += 1;
            }
            while next < self.now + work {
                next += period;
            }
        }
        if changed {
            self.switches.push(self.now);
            self.levels.push(self.pacer.divisor);
        }
        self.now = next;
        changed
    }

    fn run(&mut self, seconds: f64, mut work: impl FnMut(f64) -> f64) {
        let start = self.now;
        while self.now - start < seconds {
            let load = work(self.now - start);
            self.frame(load);
        }
    }

    fn halve(&mut self) {
        while !self.pacer.halved() {
            self.frame(0.011);
        }
    }

    fn recover(&mut self, seconds: f64) {
        let start = self.now;
        let from = self.pacer.divisor;
        while self.pacer.divisor == from && from > 1 && self.now - start < seconds {
            self.frame(0.002);
        }
    }

    fn first_switch(&self) -> f64 {
        self.switches.first().copied().unwrap_or(f64::INFINITY)
    }
}

#[test]
fn ramping_load_halves_the_rate_before_the_first_missed_frame() {
    let mut sim = Sim::new();
    sim.run(1.2, |t| 0.003 + 0.008 * t);
    let budget_reached = 100.0 + (1.0 / 120.0 - 0.003) / 0.008;
    assert!(sim.switches.first().is_some());
    assert_eq!(sim.pacer.reason, Reason::Projected as u8);
    assert!(sim.first_switch() < budget_reached - 0.15);
    assert_eq!(sim.switches.len(), 1);
    assert_eq!(sim.misses, 0);
}

#[test]
fn steady_load_near_the_budget_halves_before_misses() {
    let mut sim = Sim::new();
    sim.run(0.5, |_| 0.0072);
    assert!(sim.pacer.halved());
    assert_eq!(sim.misses, 0);
    assert!(sim.first_switch() - 100.0 <= 0.2);
}

#[test]
fn sustained_over_budget_frames_halve_the_rate_within_half_a_second() {
    let mut sim = Sim::new();
    sim.run(2.0, |_| 0.011);
    assert!(sim.pacer.halved());
    assert!(sim.first_switch() - 100.0 <= 0.5);
    assert_eq!(sim.switches.len(), 1);
    assert_eq!(sim.pacer.transitions, 1);
}

#[test]
fn missed_vsyncs_halve_the_rate_even_when_frames_are_light() {
    let mut pacer = FramePacer::default();
    let mut now = 100.0;
    let mut halved = false;
    for i in 0..200 {
        if halved {
            break;
        }
        now += (if i % 4 == 0 { 2.0 } else { 1.0 }) / 120.0;
        halved = pacer.frame(now, 1.0 / 120.0, now + 0.002, 0.002, 1.0 / 120.0);
    }
    assert!(halved);
    assert_eq!(pacer.reason, Reason::Late as u8);
}

#[test]
fn single_spikes_do_not_halve() {
    let mut sim = Sim::new();
    let mut index = 0;
    sim.run(10.0, |_| {
        index += 1;
        if index % 30 == 0 { 0.02 } else { 0.003 }
    });
    assert!(!sim.pacer.halved());
    assert!(sim.switches.is_empty());
    let mut stall = Sim::new();
    stall.run(1.0, |_| 0.002);
    stall.frame(0.25);
    stall.run(2.0, |_| 0.002);
    assert!(stall.switches.is_empty());
}

#[test]
fn noisy_light_load_keeps_the_native_rate() {
    let mut sim = Sim::new();
    let mut seed: u64 = 7;
    sim.run(20.0, |_| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let noise = (seed >> 40) as f64 / (1u64 << 24) as f64;
        0.0015 + 0.0025 * noise
    });
    assert!(sim.switches.is_empty());
}

#[test]
fn fast_oscillating_load_does_not_flap() {
    let mut sim = Sim::new();
    sim.run(10.0, |t| if t % 0.6 < 0.3 { 0.011 } else { 0.002 });
    assert_eq!(sim.switches.len(), 1);
    assert!(sim.pacer.halved());
}

#[test]
fn slow_oscillating_load_backs_off_and_dwells() {
    let mut sim = Sim::new();
    sim.run(40.0, |t| if t % 3.0 < 2.5 { 0.002 } else { 0.011 });
    let shortest = sim.switches.windows(2).map(|pair| pair[1] - pair[0]).reduce(f64::min);
    assert!(shortest.unwrap_or(1.0) >= DWELL);
    assert!(sim.switches.len() <= 7);
    assert!(sim.pacer.recovery_delay > recovery_seconds());
}

#[test]
fn recovery_after_the_load_ends() {
    let mut sim = Sim::new();
    sim.halve();
    sim.run(1.9, |_| 0.002);
    assert!(sim.pacer.halved());
    sim.recover(1.0);
    assert!(!sim.pacer.halved());
    assert_eq!(sim.switches.len(), 2);
    assert!(sim.switches[1] - sim.switches[0] >= recovery_seconds() - 1e-6);
    assert!(sim.pacer.probing());
    sim.run(3.0, |_| 0.002);
    assert!(!sim.pacer.halved());
    assert!(!sim.pacer.probing());
}

#[test]
fn an_over_budget_frame_restarts_recovery() {
    let mut sim = Sim::new();
    sim.halve();
    sim.run(1.5, |_| 0.002);
    sim.frame(0.009);
    sim.run(1.9, |_| 0.002);
    assert!(sim.pacer.halved());
    sim.run(1.0, |_| 0.002);
    assert!(!sim.pacer.halved());
}

#[test]
fn frames_over_half_the_native_budget_hold_sixty() {
    let mut sim = Sim::new();
    sim.halve();
    sim.run(10.0, |_| 0.005);
    assert!(sim.pacer.halved());
    let mut index = 0;
    sim.run(10.0, |_| {
        index += 1;
        if index % 5 == 0 { 0.005 } else { 0.003 }
    });
    assert!(sim.pacer.halved());
    sim.run(3.0, |_| {
        index += 1;
        if index % 20 == 0 { 0.005 } else { 0.003 }
    });
    assert!(!sim.pacer.halved());
}

#[test]
fn a_probe_that_finds_no_headroom_returns_at_once_and_waits_longer() {
    let mut sim = Sim::new();
    sim.halve();
    sim.recover(3.0);
    assert!(!sim.pacer.halved());
    assert!(sim.pacer.probing());
    let recovered = sim.now;
    sim.frame(0.002);
    sim.frame(0.0075);
    assert!(sim.pacer.halved());
    assert_eq!(sim.pacer.reason, Reason::Probe as u8);
    assert!(sim.now - recovered < 0.05);
    assert_eq!(sim.pacer.recovery_delay, recovery_seconds() * 2.0);
    sim.run(3.5, |_| 0.002);
    assert!(sim.pacer.halved());
    sim.run(1.0, |_| 0.002);
    assert!(!sim.pacer.halved());
}

#[test]
fn the_rate_needs_a_warm_window_before_halving() {
    let mut sim = Sim::new();
    sim.run(0.25, |_| 0.011);
    let first = sim.first_switch() - 100.0;
    assert!(first >= WARMUP);
    assert!(first < 0.2);
}

#[test]
fn recovery_after_idle_still_needs_light_frames() {
    let mut sim = Sim::new();
    sim.halve();
    sim.now += 30.0;
    sim.pacer.resume(sim.now);
    sim.run(0.4, |_| 0.002);
    assert!(sim.pacer.halved());
    sim.run(0.3, |_| 0.002);
    assert!(!sim.pacer.halved());
}

#[test]
fn recovery_after_idle_counts_only_frames_from_the_new_session() {
    for work in [0.002, 0.005] {
        let mut sim = Sim::new();
        sim.halve();
        for _ in 0..29 {
            assert!(!sim.frame(work));
        }
        sim.now += 30.0;
        sim.pacer.resume(sim.now);
        for _ in 0..29 {
            assert!(!sim.frame(0.002));
        }
        assert!(sim.frame(0.002));
        assert!(!sim.pacer.halved());
    }
}

#[test]
fn resume_forgets_the_gap_across_a_stop() {
    let mut sim = Sim::new();
    sim.run(0.5, |_| 0.002);
    for _ in 0..20 {
        sim.now += 0.5;
        sim.pacer.resume(sim.now);
        assert!(!sim.frame(0.002));
    }
    assert_eq!(sim.pacer.late_frames(), 0);
}

#[test]
fn resume_after_a_long_pause_forgets_old_load() {
    let mut sim = Sim::new();
    for _ in 0..3 {
        sim.frame(0.011);
    }
    sim.run(0.2, |_| 0.002);
    sim.now += 0.5;
    sim.pacer.resume(sim.now);
    assert_eq!(sim.pacer.hot_frames(), 3);
    sim.now += 5.0;
    sim.pacer.resume(sim.now);
    assert_eq!(sim.pacer.hot_frames(), 0);
    assert_eq!(sim.pacer.observed_frames(), 0);
}

#[test]
fn heavy_ramp_descends_several_levels_before_missing() {
    let mut sim = Sim::new();
    sim.run(3.0, |t| 0.003 + 0.0118 * t);
    assert_eq!(sim.misses, 0);
    assert_eq!(sim.pacer.divisor, FramePacer::LOWEST);
    let mut sorted = sim.levels.clone();
    sorted.sort();
    assert_eq!(sim.levels, sorted);
    assert!(sim.levels.len() >= 3);
}

#[test]
fn a_step_falls_straight_to_the_rate_that_fits() {
    let mut sim = Sim::new();
    sim.run(0.5, |_| 0.002);
    sim.run(1.0, |_| 0.024);
    assert_eq!(sim.levels.first(), Some(&4));
    assert_eq!(sim.pacer.divisor, 4);
}

#[test]
fn load_that_fits_forty_holds_forty_without_flapping() {
    let mut sim = Sim::new();
    sim.run(12.0, |_| 0.015);
    assert_eq!(sim.pacer.divisor, 3);
    assert!(sim.levels.len() <= 2);
    assert_eq!(sim.misses_after_switch, 0);
}

#[test]
fn recovery_climbs_one_level_at_a_time() {
    let mut sim = Sim::new();
    sim.run(3.0, |t| 0.003 + 0.0118 * t);
    assert_eq!(sim.pacer.divisor, FramePacer::LOWEST);
    let low = sim.switches.len();
    sim.run(14.0, |_| 0.002);
    assert_eq!(sim.pacer.divisor, 1);
    assert_eq!(sim.levels[low..], [4, 3, 2, 1]);
    for pair in sim.switches[low - 1..].windows(2) {
        assert!(pair[1] - pair[0] >= recovery_seconds() - 1e-6);
    }
}

#[test]
fn an_overdue_light_frame_restarts_recovery() {
    let mut sim = Sim::new();
    sim.halve();
    assert_eq!(sim.pacer.divisor, 2);
    sim.run(1.9, |_| 0.002);
    let period = 2.0 * NATIVE;
    assert!(!sim.pacer.frame(sim.now, period, sim.now + period + 0.001, 0.002, NATIVE));
    assert_eq!(sim.pacer.overdue_frames(), 1);
    sim.now += period;
    sim.run(0.4, |_| 0.002);
    assert_eq!(sim.pacer.divisor, 2, "an overdue frame is not recovery headroom");
    sim.run(2.0, |_| 0.002);
    assert_eq!(sim.pacer.divisor, 1);
}

#[test]
fn a_light_frame_finishing_at_the_deadline_keeps_recovery_progress() {
    let mut sim = Sim::new();
    sim.halve();
    sim.run(1.9, |_| 0.002);
    let period = 2.0 * NATIVE;
    assert!(!sim.pacer.frame(sim.now, period, sim.now + period, 0.002, NATIVE));
    assert_eq!(sim.pacer.overdue_frames(), 0);
    sim.now += period;
    sim.run(0.4, |_| 0.002);
    assert_eq!(sim.pacer.divisor, 1);
}
