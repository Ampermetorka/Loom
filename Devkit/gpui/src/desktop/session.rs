#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::screen_locked;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::watch_sleep;

type Changed = extern "C" fn(u32, i32, u64);

const WILL_SLEEP: u32 = 1;
const DID_WAKE: u32 = 1 << 1;
const DISPLAYS_SLEEP: u32 = 1 << 2;
const DISPLAYS_WAKE: u32 = 1 << 3;
const LOCK: u32 = 1 << 4;
const UNLOCK: u32 = 1 << 5;
const RETURN: u32 = 1 << 6;
const LEAVE: u32 = 1 << 7;
#[cfg(target_os = "windows")]
const CLOCK: u32 = 1 << 8;
const UNKNOWN: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Signal {
    Sleeping(bool),
    Active(bool),
    Locked(bool),
    DisplaysAsleep(bool),
    #[cfg(any(target_os = "linux", test))]
    ScreenSaver(bool),
    #[cfg(any(target_os = "linux", test))]
    ScreenSaverLost,
    LoginLost,
}

#[derive(Clone, Copy, Default)]
struct Session {
    sleeping: bool,
    away: bool,
    locked: bool,
    awaits_unlock: bool,
    screen_saver: bool,
    displays_asleep: bool,
    lock_known: bool,
}

impl Session {
    fn is_locked(self) -> bool {
        self.locked || self.screen_saver
    }

    fn lock(self) -> i32 {
        if self.lock_known { self.is_locked().into() } else { UNKNOWN }
    }

    fn note(&mut self, signal: Signal) {
        match signal {
            Signal::Sleeping(on) => self.sleeping = on,
            Signal::Active(on) => self.away = !on,
            Signal::DisplaysAsleep(on) => self.displays_asleep = on,
            Signal::Locked(on) => {
                self.lock_known = true;
                self.awaits_unlock &= !on;
                if !self.awaits_unlock {
                    self.locked = on;
                }
            }
            #[cfg(any(target_os = "linux", test))]
            Signal::ScreenSaver(on) => {
                self.lock_known = true;
                self.screen_saver = on;
                if !on && self.awaits_unlock {
                    (self.locked, self.awaits_unlock) = (false, false);
                }
            }
            #[cfg(any(target_os = "linux", test))]
            Signal::ScreenSaverLost => self.screen_saver = false,
            Signal::LoginLost => (self.sleeping, self.awaits_unlock) = (false, self.locked),
        }
    }

    fn follow(&mut self, signal: Signal) -> Option<u32> {
        let before = *self;
        self.note(signal);
        let now = *self;
        let turn = |state: fn(Self) -> bool, on, off| match (state(before), state(now)) {
            (false, true) => on,
            (true, false) => off,
            _ => 0,
        };
        let events = turn(|session| session.sleeping, WILL_SLEEP, DID_WAKE)
            | turn(|session| session.displays_asleep, DISPLAYS_SLEEP, DISPLAYS_WAKE)
            | turn(Self::is_locked, LOCK, UNLOCK)
            | turn(|session| session.away || session.is_locked(), LEAVE, RETURN);
        (events != 0 || now.lock() != before.lock()).then_some(events)
    }
}

#[cfg(test)]
mod tests {
    use super::{Signal::*, *};

    fn events(session: &mut Session, signals: &[Signal]) -> Vec<u32> {
        signals.iter().filter_map(|signal| session.follow(*signal)).filter(|events| *events != 0).collect()
    }

    fn locks(signals: &[Signal]) -> Vec<i32> {
        let mut session = Session::default();
        let mut told = UNKNOWN;
        signals
            .iter()
            .map(|signal| {
                let events = session.follow(*signal).unwrap_or(0);
                if events & (LOCK | UNLOCK) != 0 || told == UNKNOWN {
                    told = if session.lock() == UNKNOWN { UNKNOWN } else { (events & LOCK != 0).into() };
                }
                assert_eq!(session.lock(), told, "{signal:?}");
                session.lock()
            })
            .collect()
    }

    #[test]
    fn each_change_is_told_once_and_a_lock_outlives_the_wake() {
        let mut session = Session::default();
        assert_eq!(events(&mut session, &[Sleeping(false), Active(true), Locked(false), ScreenSaver(false)]), [0; 0]);
        assert_eq!(events(&mut session, &[Sleeping(true), Sleeping(true), Sleeping(false), Sleeping(false)]), [WILL_SLEEP, DID_WAKE]);
        let displays = [DisplaysAsleep(true), DisplaysAsleep(true), DisplaysAsleep(false), DisplaysAsleep(false)];
        assert_eq!(events(&mut session, &displays), [DISPLAYS_SLEEP, DISPLAYS_WAKE]);
        let locks = [Locked(true), ScreenSaver(true), Active(false), Locked(false), ScreenSaver(false), Active(true)];
        assert_eq!(events(&mut session, &locks), [LOCK | LEAVE, UNLOCK, RETURN]);
        let asleep = [Sleeping(true), Locked(true), DisplaysAsleep(true), Sleeping(false)];
        assert_eq!(events(&mut session, &asleep), [WILL_SLEEP, LOCK | LEAVE, DISPLAYS_SLEEP, DID_WAKE]);
        assert_eq!(events(&mut session, &[DisplaysAsleep(false), Locked(false)]), [DISPLAYS_WAKE, UNLOCK | RETURN]);
    }

    #[test]
    fn a_lock_is_unknown_until_it_is_reported_and_then_follows_what_is_told() {
        let unknown = [Sleeping(true), Active(false), DisplaysAsleep(true), LoginLost, DisplaysAsleep(false), Active(true)];
        assert_eq!(locks(&unknown), [UNKNOWN; 6]);
        assert_eq!(Session::default().follow(Locked(false)), Some(0));
        assert_eq!(Session::default().follow(ScreenSaver(false)), Some(0));
        let signals = [
            Locked(false), Locked(true), ScreenSaver(true), Locked(false), Active(false), ScreenSaver(false), ScreenSaver(true), LoginLost,
            ScreenSaver(false), Active(true), Locked(true), LoginLost, Locked(false), Locked(true), LoginLost, ScreenSaver(true), ScreenSaver(false),
        ];
        assert_eq!(locks(&signals), [0, 1, 1, 1, 1, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 0]);
    }

    #[test]
    fn a_lost_service_keeps_the_lock_until_it_is_lifted_or_the_screen_saver_ends() {
        let mut session = Session::default();
        assert_eq!(events(&mut session, &[Sleeping(true), Locked(true), LoginLost]), [WILL_SLEEP, LOCK | LEAVE, DID_WAKE]);
        assert_eq!(events(&mut session, &[Sleeping(false), Active(true), Locked(false)]), [0; 0]);
        assert_eq!(events(&mut session, &[Locked(true), Locked(false)]), [UNLOCK | RETURN]);
        assert_eq!(events(&mut session, &[ScreenSaver(true), Locked(true), LoginLost, Locked(false)]), [LOCK | LEAVE]);
        assert_eq!(events(&mut session, &[ScreenSaver(false)]), [UNLOCK | RETURN]);
        assert_eq!(events(&mut session, &[Active(false), LoginLost, Locked(false)]), [LEAVE]);
        assert_eq!(events(&mut session, &[Active(true)]), [RETURN]);
    }

    #[test]
    fn a_lost_screen_saver_ends_the_lock_only_when_nothing_else_holds_it() {
        let mut session = Session::default();
        assert_eq!(events(&mut session, &[Active(false), ScreenSaver(true), Active(true), ScreenSaverLost]), [LEAVE, LOCK, UNLOCK | RETURN]);
        assert_eq!(events(&mut session, &[Locked(true), ScreenSaver(true), ScreenSaverLost]), [LOCK | LEAVE]);
        assert_eq!(events(&mut session, &[Locked(false)]), [UNLOCK | RETURN]);
    }

    #[test]
    fn every_order_of_the_lock_signals_follows_the_table_of_the_application() {
        const SIGNALS: [Signal; 6] = [Locked(true), Locked(false), ScreenSaver(true), ScreenSaver(false), LoginLost, ScreenSaverLost];
        const TABLE: [[usize; 6]; 8] = [
            [1, 0, 4, 0, 0, 0],
            [1, 0, 5, 1, 3, 1],
            [1, 2, 6, 0, 0, 2],
            [1, 3, 7, 0, 3, 3],
            [5, 4, 4, 0, 4, 0],
            [5, 4, 5, 1, 7, 1],
            [5, 6, 6, 0, 4, 2],
            [5, 7, 7, 0, 7, 3],
        ];
        for length in 1..=5u32 {
            for mut sequence in 0..6usize.pow(length) {
                let (mut session, mut state) = (Session::default(), 0);
                for _ in 0..length {
                    session.note(SIGNALS[sequence % 6]);
                    state = TABLE[state][sequence % 6];
                    assert_eq!(session.is_locked(), !matches!(state, 0 | 2));
                    sequence /= 6;
                }
            }
        }
    }
}
