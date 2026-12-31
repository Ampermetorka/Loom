use super::super::audio::lock;
use super::update;
use loom_win32_shell::resources::{PowerWatch, battery};
use std::{
    sync::{
        Mutex,
        mpsc::{Sender, channel},
    },
    thread,
};

const UNKNOWN: u8 = 255;
const NO_BATTERY: u8 = 128;

static CHANGES: Mutex<Option<Sender<()>>> = Mutex::new(None);

pub(super) struct Watch;

impl Watch {
    pub(super) fn stop(self) {
        *lock(&CHANGES) = None;
    }
}

extern "C" fn changed() {
    if let Some(changes) = lock(&CHANGES).as_ref() {
        _ = changes.send(());
    }
}

fn reading((flag, percent): (u8, u8)) -> Option<(bool, f64)> {
    match flag {
        UNKNOWN => None,
        flag if flag & NO_BATTERY != 0 => Some((false, 0.)),
        _ => (percent <= 100).then_some((true, percent.into())),
    }
}

pub(super) fn watch(generation: u64) -> Watch {
    let (changes, changed_again) = channel();
    _ = changes.send(());
    *lock(&CHANGES) = Some(changes);
    _ = thread::Builder::new().name("loom-power".into()).spawn(move || {
        let _watch = PowerWatch::new(changed);
        while changed_again.recv().is_ok() {
            while changed_again.try_recv().is_ok() {}
            if let Some(reading) = battery().and_then(reading) {
                update(generation, Some(reading));
            }
        }
    });
    Watch
}

#[cfg(test)]
mod tests {
    use super::super::{loom_power_observe, loom_power_stop, power};
    use super::*;
    use std::{
        sync::atomic::{AtomicU32, Ordering::SeqCst},
        thread::sleep,
        time::{Duration, Instant},
    };

    #[test]
    fn a_battery_has_a_level_whatever_its_charge_flags_say() {
        for (flag, percent) in [(0, 50), (1, 100), (2, 20), (6, 4), (6, 0), (8, 40), (9, 90), (10, 15)] {
            assert_eq!(reading((flag, percent)), Some((true, percent.into())), "{flag} {percent}");
        }
    }

    #[test]
    fn a_computer_without_a_battery_reports_that() {
        for percent in [0, 15, 100, 255] {
            assert_eq!(reading((NO_BATTERY, percent)), Some((false, 0.)), "{percent}");
        }
    }

    #[test]
    fn an_unknown_status_is_no_reading() {
        for (flag, percent) in [(255, 255), (255, 0), (255, 50), (0, 255), (8, 255), (1, 101)] {
            assert_eq!(reading((flag, percent)), None, "{flag} {percent}");
        }
    }

    #[test]
    fn the_battery_of_windows_reaches_each_subscription_until_it_stops() {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        extern "C" fn told(_: u64, present: bool, percent: f64) {
            let status = battery().and_then(reading).unwrap();
            assert_eq!(present, status.0);
            assert!((0.0..=100.0).contains(&percent));
            CALLS.fetch_add(1, SeqCst);
        }
        let known = battery().and_then(reading).is_some();
        let wait = || {
            let start = Instant::now();
            while known && CALLS.load(SeqCst) == 0 {
                assert!(start.elapsed() < Duration::from_secs(5), "Windows reported nothing");
                sleep(Duration::from_millis(10));
            }
        };
        loom_power_observe(1, told);
        wait();
        for _ in 0..50 {
            loom_power_observe(2, told);
            loom_power_stop(2);
        }
        loom_power_stop(1);
        assert!(power().as_ref().unwrap().watch.is_none() && lock(&CHANGES).is_none());
        for _ in 0..50 {
            loom_power_observe(1, told);
            loom_power_stop(1);
        }
        sleep(Duration::from_millis(100));
        CALLS.store(0, SeqCst);
        sleep(Duration::from_millis(300));
        assert_eq!(CALLS.load(SeqCst), 0);
        loom_power_observe(1, told);
        wait();
        loom_power_stop(1);
    }
}
