use crate::number::unit;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    pub begin: f64,
    pub duration: f64,
    pub offset: f64,
    pub speed: f64,
    pub repeats: bool,
    pub discrete: bool,
    pub fills_before: bool,
    pub fills_after: bool,
}

impl Playback {
    pub fn new(begin: f64, duration: f64) -> Self {
        Self {
            begin,
            duration,
            offset: 0.0,
            speed: 1.0,
            repeats: false,
            discrete: false,
            fills_before: false,
            fills_after: false,
        }
    }

    pub fn is_playable(&self) -> bool {
        self.begin.is_finite()
            && self.duration.is_finite()
            && self.duration >= 0.0
            && self.offset.is_finite()
            && self.speed.is_finite()
            && self.speed >= 0.0
    }

    fn end(&self) -> f64 {
        self.begin + (self.duration - self.offset) / self.speed
    }

    pub fn transition_end(&self) -> Option<f64> {
        if self.repeats || self.speed <= 0.0 {
            return None;
        }
        Some(self.end())
    }

    pub fn has_ended(&self, now: f64) -> bool {
        !self.repeats && self.speed > 0.0 && now >= self.end().next_down().next_down()
    }

    pub fn is_running(&self, now: f64, count: usize) -> bool {
        self.speed > 0.0 && count > 1 && now >= self.begin && !self.has_ended(now)
    }

    pub fn next_event(&self, now: f64, count: usize, has_completion: bool) -> Option<f64> {
        if now < self.begin {
            return Some(self.begin);
        }
        if self.speed > 0.0 && !self.has_ended(now) && (has_completion || count < 2) {
            return self.transition_end();
        }
        None
    }

    pub fn sample(
        &self,
        now: f64,
        count: usize,
        sample: impl FnOnce(f64) -> Option<(usize, usize, f64)>,
    ) -> Option<(usize, usize, f64)> {
        let last = count.checked_sub(1)?;
        let first_sample = (0, 0, 0.0);
        let last_sample = (last, last, 0.0);
        if self.has_ended(now) {
            return self.fills_after.then_some(last_sample);
        }
        if now < self.begin {
            return self.fills_before.then_some(first_sample);
        }
        if self.duration <= 0.0 || self.duration.is_nan() {
            return None;
        }
        let turns = ((now - self.begin) * self.speed + self.offset) / self.duration;
        if !turns.is_finite() {
            return Some(if self.repeats { first_sample } else { last_sample });
        }
        let part = if self.repeats { turns - turns.floor() } else { unit(turns) };
        if self.discrete {
            let index = ((part * count as f64) as usize).min(last);
            return Some((index, index, 0.0));
        }
        if let Some((from, to, fraction)) = sample(part)
            && from < count
            && to < count
            && fraction.is_finite()
        {
            return Some((from, to, fraction));
        }
        Some(last_sample)
    }
}

#[cfg(test)]
mod tests {
    use super::Playback;

    fn linear(part: f64) -> Option<(usize, usize, f64)> {
        Some((0, 1, part))
    }

    #[test]
    fn begin_times_fill_and_speed() {
        let mut delayed = Playback::new(10.5, 1.0);
        delayed.fills_before = true;
        assert_eq!(delayed.sample(10.0, 2, |_| unreachable!()), Some((0, 0, 0.0)));
        for (now, expected) in [(10.5, 0.0), (11.0, 0.5), (11.4, 0.9)] {
            let (_, _, part) = delayed.sample(now, 2, linear).unwrap();
            assert!((part - expected).abs() < 1e-9);
        }
        assert_eq!(delayed.sample(11.5, 2, |_| unreachable!()), None);

        let mut fast = Playback::new(1.0, 1.0);
        fast.speed = 2.0;
        assert_eq!(fast.transition_end(), Some(1.5));
        assert_eq!(fast.sample(0.5, 2, linear), None);
        assert_eq!(fast.sample(1.25, 2, linear), Some((0, 1, 0.5)));
        assert_eq!(fast.sample(1.5, 2, linear), None);

        fast.speed = 0.0;
        fast.offset = 0.25;
        assert_eq!(fast.sample(1000.0, 2, linear), Some((0, 1, 0.25)));
        assert!(!fast.is_running(1000.0, 2));
        assert_eq!(fast.transition_end(), None);
        assert_eq!(fast.next_event(1000.0, 2, true), None);
    }

    #[test]
    fn delayed_and_repeating_events() {
        let delayed = Playback::new(10.5, 1.0);
        assert_eq!(
            [10.0, 10.4, 10.5, 11.4, 11.5].map(|now| delayed.is_running(now, 2)),
            [false, false, true, true, false],
        );
        assert_eq!(
            [10.0, 10.4, 10.5, 11.4, 11.5].map(|now| delayed.next_event(now, 2, true)),
            [Some(10.5), Some(10.5), Some(11.5), Some(11.5), None],
        );
        assert_eq!(delayed.next_event(10.6, 2, false), None);
        assert_eq!(delayed.next_event(10.6, 1, false), Some(11.5));
        assert!(!delayed.is_running(10.6, 1));

        let looped = Playback { repeats: true, offset: -0.5, ..Playback::new(20.0, 1.0) };
        assert_eq!(looped.next_event(10.0, 2, false), Some(20.0));
        assert_eq!(looped.next_event(25.0, 2, true), None);
        assert_eq!(looped.transition_end(), None);
        assert_eq!(looped.sample(20.25, 2, linear), Some((0, 1, 0.75)));
        assert_eq!(looped.sample(20.5, 2, linear), Some((0, 1, 0.0)));
    }

    #[test]
    fn instant_and_invalid_playback() {
        let mut instant = Playback::new(1.0, 0.0);
        instant.fills_after = true;
        assert!(instant.is_playable());
        assert_eq!(instant.transition_end(), Some(1.0));
        assert!(instant.has_ended(1.0_f64.next_down().next_down()));
        assert!(!instant.has_ended(1.0_f64.next_down().next_down().next_down()));
        assert_eq!(instant.sample(2.0, 2, |_| unreachable!()), Some((1, 1, 0.0)));
        assert_eq!(instant.sample(2.0, 0, |_| unreachable!()), None);
        assert_eq!(instant.next_event(1.0, 2, true), None);

        for invalid in [
            Playback::new(f64::NAN, 1.0),
            Playback::new(0.0, f64::INFINITY),
            Playback::new(0.0, f64::NAN),
            Playback::new(0.0, -1.0),
            Playback { offset: f64::NEG_INFINITY, ..instant },
            Playback { speed: f64::NAN, ..instant },
            Playback { speed: -1.0, ..instant },
        ] {
            assert!(!invalid.is_playable(), "{invalid:?}");
        }
    }

    #[test]
    fn extreme_times_stay_within_values() {
        let extremes = [1e-310, f64::from_bits(1), 1.0, 1e300, f64::MAX];
        for duration in extremes {
            for speed in extremes.into_iter().chain([0.0]) {
                for offset in [0.0, -f64::MAX, f64::MAX] {
                    for (repeats, discrete) in [(true, true), (true, false), (false, true), (false, false)] {
                        let run = Playback {
                            speed,
                            offset,
                            repeats,
                            discrete,
                            fills_after: true,
                            ..Playback::new(0.0, duration)
                        };
                        assert!(run.is_playable());
                        for now in [0.0, 0.5, 1e9, f64::MAX] {
                            let (from, to, part) = run.sample(now, 3, |part| Some((0, 2, part))).unwrap();
                            assert!(from < 3 && to < 3 && (0.0..=1.0).contains(&part), "{run:?} at {now}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn discrete_and_invalid_samples_hold_a_value() {
        let mut run = Playback { repeats: true, discrete: true, ..Playback::new(0.0, 1e-310) };
        assert_eq!(run.sample(1.0, 2, |_| unreachable!()), Some((0, 0, 0.0)));
        run.repeats = false;
        run.speed = 0.0;
        run.offset = -f64::MAX;
        assert_eq!(run.sample(1.0, 2, |_| unreachable!()), Some((1, 1, 0.0)));

        run.duration = 2.0;
        run.offset = 1.0;
        assert_eq!(run.sample(1.0, 3, |_| unreachable!()), Some((1, 1, 0.0)));
        run.offset = 2.0;
        assert_eq!(run.sample(1.0, 3, |_| unreachable!()), Some((2, 2, 0.0)));

        let run = Playback::new(0.0, 2.0);
        for invalid in
            [None, Some((0, 1, f64::NAN)), Some((0, 1, f64::INFINITY)), Some((0, 7, 0.5)), Some((usize::MAX, 1, 0.5))]
        {
            assert_eq!(run.sample(1.0, 2, |_| invalid), Some((1, 1, 0.0)));
        }
        assert_eq!(run.sample(1.0, 2, |_| Some((0, 1, 1.2))), Some((0, 1, 1.2)));
    }
}
