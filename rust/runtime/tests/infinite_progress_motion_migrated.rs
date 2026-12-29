#![forbid(unsafe_code)]

use loom_runtime::display::Endless;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Style {
    progress: Option<f64>,
    line_width: Option<f64>,
    inset: f64,
}

impl Style {
    fn new(progress: Option<f64>, line_width: Option<f64>, inset: f64) -> Self {
        Self {
            progress: progress.map(|p| p.clamp(0.0, 1.0)),
            line_width,
            inset,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    None,
    Started,
    Updated,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sweep {
    from: f64,
    to: f64,
    begin: f64,
    duration: f64,
}

impl Sweep {
    fn new(from: f64, to: f64, begin: f64) -> Self {
        Self { from, to, begin, duration: Endless::duration(from, to) }
    }

    fn values(self) -> [f64; 4] {
        [self.from, self.to, self.begin, self.duration]
    }
}

#[derive(Clone, Copy, Debug)]
struct Motion {
    style: Style,
    started: bool,
    turning: f64,
    cycling: f64,
    sweep: Sweep,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            style: Style::default(),
            started: false,
            turning: f64::NAN,
            cycling: f64::NAN,
            sweep: Sweep::default(),
        }
    }
}

impl Motion {
    fn active_sweep(&self) -> Option<Sweep> {
        (self.sweep.duration > 0.0).then_some(self.sweep)
    }

    fn apply(&mut self, next: Style) -> Change {
        if self.started && next == self.style {
            return Change::None;
        }
        let was_started = self.started;
        self.started = true;
        self.style = next;
        if was_started { Change::Updated } else { Change::Started }
    }

    fn sweep(&mut self, time: f64, moving: bool) -> Option<Sweep> {
        let was = self.sweep;
        let sweep = match self.style.progress {
            None => Sweep::default(),
            Some(target) => {
                let shown = if moving && was.duration > 0.0 {
                    Endless::fraction(was.values(), time)
                } else {
                    was.to
                };
                Sweep::new(shown, target, time)
            }
        };
        let begin = if moving || sweep.duration > 0.0 { time } else { time - Endless::PAUSED };
        if self.turning.is_nan() {
            self.turning = begin;
        }
        self.cycling = if sweep.duration > 0.0 {
            f64::NAN
        } else if self.cycling.is_nan() {
            begin
        } else {
            self.cycling
        };
        self.sweep = sweep;
        self.active_sweep()
    }

    fn sample(&self, time: f64) -> ([f64; 3], f64) {
        let s = self.sweep;
        let sweep = (s.duration > 0.0).then(|| s.values());
        let arc = Endless::sample(self.turning, self.cycling, sweep, time);
        let wait = if self.turning.is_nan() {
            -1.0
        } else if s.from != s.to && time < s.begin + s.duration {
            0.0
        } else if sweep.is_none() || (s.to > 0.0 && s.to < 1.0) {
            Endless::EVERY
        } else {
            -1.0
        };
        (arc, wait)
    }

    fn arc(&self, time: f64) -> [f64; 3] {
        self.sample(time).0
    }

    fn moves(&self, time: f64) -> bool {
        if self.active_sweep().is_none() {
            self.started
        } else {
            self.sample(time).1 >= 0.0
        }
    }
}

fn style(progress: Option<f64>, line_width: Option<f64>, inset: f64) -> Style {
    Style::new(progress, line_width, inset)
}

fn show(next: Style, motion: &mut Motion, time: f64, moving: bool) {
    if motion.apply(next) != Change::None {
        let _ = motion.sweep(time, moving);
    }
}

fn motion_at(progress: Option<f64>, time: f64, moving: bool) -> Motion {
    let mut motion = Motion::default();
    show(style(progress, None, 0.0), &mut motion, time, moving);
    motion
}

fn sweep_between(from: f64, to: f64, time: f64) -> Option<Sweep> {
    let mut motion = Motion::default();
    let _ = motion.apply(style(Some(from), None, 0.0));
    let _ = motion.sweep(time, false);
    let _ = motion.apply(style(Some(to), None, 0.0));
    motion.sweep(time, false)
}

fn degrees(motion: &Motion, time: f64) -> (f64, f64) {
    let [start, end, turn] = motion.arc(time);
    let from = turn * 180.0 / PI + start * 360.0;
    (from % 360.0, (end - start) * 360.0)
}

fn assert_near(actual: f64, expected: f64, accuracy: f64, label: &str) {
    assert!((actual - expected).abs() <= accuracy, "{label}: {actual} vs {expected}");
}

#[test]
fn the_ring_fills_the_size_it_is_given() {
    assert_eq!(Endless::circle(50.0, None, 0.0), [21.375, 2.25]);
    assert_eq!(Endless::circle(50.0, Some(4.0), 6.0), [20.0, 4.0]);
    assert_eq!(Endless::circle(4.0, None, 0.0), [0.0, 1.6]);
    assert_eq!(Endless::circle(0.0, Some(2.0), 0.0)[0], 0.0);
}

#[test]
fn only_a_changed_style_restarts_the_motion() {
    let mut motion = Motion::default();
    assert_eq!(motion.apply(style(None, None, 0.0)), Change::Started);
    assert!(motion.started);
    assert_eq!(motion.apply(style(None, None, 0.0)), Change::None);
    assert_eq!(motion.apply(style(Some(0.0), None, 0.0)), Change::Updated);
    assert_eq!(motion.apply(style(Some(0.0), None, 2.0)), Change::Updated);
    assert_eq!(motion.apply(style(Some(0.0), Some(2.0), 2.0)), Change::Updated);
    assert_eq!(motion.apply(style(Some(-3.0), Some(2.0), 2.0)), Change::None);
    assert_eq!(motion.apply(style(Some(7.0), Some(2.0), 2.0)), Change::Updated);
    assert_eq!(motion.style.progress, Some(1.0));
}

#[test]
fn a_long_sweep_takes_longer() {
    let duration = |from, to| sweep_between(from, to, 0.0).unwrap().duration;
    assert_eq!(duration(0.0, 0.25), 0.2);
    assert_near(duration(0.0, 0.35), 0.425, 1e-9, "0->0.35");
    assert_near(duration(0.0, 0.5), 0.65, 1e-9, "0->0.5");
    assert_near(duration(0.0, 1.0), 0.65, 1e-9, "0->1");
    assert_eq!(duration(1.0, 0.0), 0.2);
}

#[test]
fn a_sweep_starts_from_what_the_ring_shows() {
    let mut motion = Motion::default();
    let _ = motion.apply(style(Some(0.8), None, 0.0));
    let first = motion.sweep(0.0, false).unwrap();
    assert_eq!(first.from, 0.0);
    let shown = motion.arc(0.2)[1];
    let _ = motion.apply(style(Some(0.1), None, 0.0));
    let second = motion.sweep(0.2, true).unwrap();
    assert_eq!(second.from, shown);
    assert!(second.from > 0.1);
    assert!(second.from < 0.8);
    let _ = motion.apply(style(None, None, 0.0));
    assert_eq!(motion.sweep(0.3, true), None);
    let _ = motion.apply(style(Some(0.5), None, 0.0));
    assert_eq!(motion.sweep(0.4, false).map(|s| s.from), Some(0.0));
}

#[test]
fn the_arc_is_where_core_animation_draws_it() {
    let endless = [
        (0.1, 237.2, 2.3),
        (0.3, 285.3, 21.0),
        (0.6, 357.5, 85.1),
        (0.708, 23.2, 120.0),
        (0.9, 69.0, 194.9),
        (1.2, 141.2, 334.8),
        (1.3, 190.4, 334.8),
        (1.5, 334.6, 238.6),
        (1.8, 167.9, 117.4),
        (2.2, 0.3, 20.9),
        (2.4, 66.7, 2.3),
        (2.6, 117.2, 2.4),
        (3.0, 213.2, 58.4),
        (4.1, 282.4, 194.9),
        (5.9, 189.2, 194.9),
    ];
    let part = [
        (0.05, 225.4, 2.6),
        (0.1, 237.3, 10.4),
        (0.2, 261.2, 41.6),
        (0.3, 285.3, 86.2),
        (0.4, 309.2, 124.7),
        (0.5, 333.2, 142.5),
        (0.65, 9.3, 143.8),
        (1.0, 93.2, 143.8),
        (2.0, 333.2, 143.8),
    ];
    for (progress, moments) in [(None, &endless[..]), (Some(0.4), &part[..])] {
        let motion = motion_at(progress, 7.0, true);
        for &(time, from, length) in moments {
            let (actual_from, actual_length) = degrees(&motion, 7.0 + time);
            let label = format!("{progress:?} at {time}");
            assert_near(actual_from, from, 0.6, &label);
            assert_near(actual_length, length, 0.6, &label);
        }
        assert_eq!(degrees(&motion, 7.0).1, 0.0);
        assert_eq!(degrees(&motion, 6.0).1, 0.0);
    }
    assert_near(degrees(&motion_at(None, 0.0, true), 1.25).1, 360.0, 0.001, "1.25");
    assert_eq!(degrees(&motion_at(None, 0.0, true), 2.5).1, 0.0);
    assert_eq!(motion_at(None, 0.0, false).arc(0.0), motion_at(None, 0.0, true).arc(0.708));
    assert_eq!(motion_at(Some(0.4), 0.0, false).arc(0.0), motion_at(Some(0.4), 0.0, true).arc(0.0));
}

#[test]
fn a_change_keeps_the_turn_and_starts_the_arc_anew() {
    let mut motion = motion_at(None, 0.0, true);
    show(style(None, Some(3.0), 0.0), &mut motion, 1.0, true);
    assert_eq!(motion.arc(2.0), motion_at(None, 0.0, true).arc(2.0));
    show(style(Some(0.5), Some(3.0), 0.0), &mut motion, 2.0, true);
    assert_eq!(motion.arc(2.0)[1], 0.0);
    assert_eq!(motion.arc(3.0)[0], 0.0);
    assert_near(motion.arc(3.0)[1], 0.5, 1e-9, "arc at 3");
    assert_eq!(motion.arc(3.0)[2], motion_at(None, 0.0, true).arc(3.0)[2]);
    show(style(None, Some(3.0), 0.0), &mut motion, 4.0, true);
    assert_eq!(motion.arc(4.0)[1], 0.0);
    assert_near(motion.arc(4.6)[1], motion_at(None, 0.0, true).arc(0.6)[1], 1e-9, "arc at 4.6");
    assert_eq!(motion.arc(4.6)[2], motion_at(None, 0.0, true).arc(4.6)[2]);
}

#[test]
fn only_a_full_or_an_empty_ring_rests() {
    assert!(!Motion::default().moves(0.0));
    assert!(motion_at(None, 0.0, true).moves(100.0));
    assert!(motion_at(Some(0.4), 0.0, true).moves(100.0));
    assert!(motion_at(Some(1.0), 0.0, true).moves(0.64));
    assert!(!motion_at(Some(1.0), 0.0, true).moves(0.65));
    assert!(!motion_at(Some(0.0), 0.0, true).moves(0.0));
    let mut leaving = motion_at(Some(0.4), 0.0, true);
    show(style(Some(0.0), None, 0.0), &mut leaving, 1.0, true);
    assert!(leaving.moves(1.19));
    assert!(!leaving.moves(1.2));
}
