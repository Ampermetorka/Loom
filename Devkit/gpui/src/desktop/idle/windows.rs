use super::super::audio::lock;
use safer_ffi::prelude::*;
use std::sync::{LazyLock, Mutex};
use winsafe::{GetLastInputInfo, GetTickCount64};

const READING_SKEW: u32 = 60_000;

struct Idle {
    own_input: u64,
    known: Option<(u32, u64)>,
}

static IDLE: LazyLock<Mutex<Idle>> = LazyLock::new(|| Mutex::new(Idle::new(GetTickCount64())));

impl Idle {
    fn new(now: u64) -> Self {
        Self { own_input: now, known: None }
    }

    fn since_input_in_the_session(&mut self, reading: u32, now: u64) -> Option<u64> {
        if let Some((known, tick)) = self.known
            && known == reading
            && tick <= now
        {
            return Some(now - tick);
        }
        let low = now as u32;
        let elapsed = if reading.wrapping_sub(low) < READING_SKEW { 0 } else { low.wrapping_sub(reading).into() };
        self.known = Some((reading, now.checked_sub(elapsed)?));
        Some(elapsed)
    }

    fn milliseconds(&mut self, reading: Option<u32>, now: u64) -> u64 {
        reading.and_then(|reading| self.since_input_in_the_session(reading, now)).unwrap_or(now.saturating_sub(self.own_input))
    }
}

pub(super) fn received() {
    lock(&IDLE).own_input = GetTickCount64();
}

#[ffi_export]
pub fn loom_idle_time() -> f64 {
    let mut idle = lock(&IDLE);
    let reading = GetLastInputInfo().ok().map(|info| info.dwTime);
    idle.milliseconds(reading, GetTickCount64()) as f64 / 1000.
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRAP: u64 = 1 << 32;

    #[test]
    fn idle_time_is_the_tick_difference_also_when_the_tick_count_wraps() {
        for (reading, now, expected) in [(10_000, 71_500, 61_500), (u32::MAX - 999, WRAP + 4_000, 5_000), (1_000, WRAP + 31_000, 30_000), (10_016, 10_000, 0), (6, WRAP - 10, 0)] {
            assert_eq!(Idle::new(0).milliseconds(Some(reading), now), expected, "{reading} {now}");
        }
    }

    #[test]
    fn idle_time_keeps_growing_past_one_wrap() {
        let mut idle = Idle::new(0);
        assert_eq!(idle.milliseconds(Some(1_000), 61_000), 60_000);
        assert_eq!(idle.milliseconds(Some(1_000), 61_000 + WRAP), 60_000 + WRAP);
        assert_eq!(idle.milliseconds(Some(62_000), 63_000 + WRAP), 1_000);
    }

    #[test]
    fn own_input_answers_when_windows_does_not() {
        let mut idle = Idle::new(100_000);
        assert_eq!(idle.milliseconds(None, 130_000), 30_000);
        idle.own_input = 130_000;
        assert_eq!(idle.milliseconds(None, 142_000), 12_000);
        assert_eq!(idle.milliseconds(Some(140_000), 142_000), 2_000);
        assert_eq!(Idle::new(596_000).milliseconds(Some(3_000_000_000), 600_000), 4_000);
    }

    #[test]
    fn windows_knows_the_last_input() {
        assert!(GetLastInputInfo().is_ok());
        received();
        assert!((0.0..GetTickCount64() as f64).contains(&loom_idle_time()));
    }
}
