use safer_ffi::prelude::*;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
use linux::{Watch, watch};
#[cfg(target_os = "windows")]
use windows::{Watch, watch};

type Changed = extern "C" fn(u64, bool, f64);

const GRACE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Battery {
    Absent,
    Level(f64),
}

fn level(percent: f64) -> Option<Battery> {
    (0.0..=100.0).contains(&percent).then_some(Battery::Level(percent))
}

#[derive(Default)]
struct Readings {
    device: Option<(bool, f64)>,
    unknown_since: BTreeMap<u64, Option<Instant>>,
}

impl Readings {
    fn update(&mut self, device: Option<(bool, f64)>) -> bool {
        let changed = !self.unknown_since.is_empty() && self.device != device;
        if changed {
            self.device = device;
        }
        changed
    }

    fn remove(&mut self, id: u64) -> bool {
        self.unknown_since.remove(&id);
        let idle = self.unknown_since.is_empty();
        if idle {
            self.device = None;
        }
        idle
    }

    fn reports(&mut self, only: Option<u64>, polling: bool, now: Instant, mut system: impl FnMut() -> Option<Battery>) -> Vec<(u64, Battery)> {
        let device = self.device;
        let mut reports = Vec::new();
        for (&id, since) in self.unknown_since.iter_mut().filter(|(id, _)| only.is_none_or(|only| only == **id)) {
            let battery = match device {
                Some((present, percentage)) => {
                    *since = None;
                    if present { level((percentage * 100.).round() / 100.).filter(|battery| cfg!(target_os = "windows") || *battery != Battery::Level(0.)) } else { Some(Battery::Absent) }
                }
                None => {
                    let since = *since.get_or_insert(now);
                    if polling && now.duration_since(since) >= GRACE { system() } else { None }
                }
            };
            reports.extend(battery.map(|battery| (id, battery)));
        }
        reports
    }
}

#[derive(Default)]
struct Power {
    readings: Readings,
    subscribers: BTreeMap<u64, Changed>,
    generation: u64,
    watch: Option<Watch>,
    reports: VecDeque<(u64, Battery)>,
    delivering: bool,
}

static POWER: Mutex<Option<Power>> = Mutex::new(None);

fn power() -> MutexGuard<'static, Option<Power>> {
    POWER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next_report() -> Option<(Changed, u64, Battery)> {
    let mut guard = power();
    let power = guard.as_mut()?;
    while let Some((id, battery)) = power.reports.pop_front() {
        if let Some(&changed) = power.subscribers.get(&id) {
            return Some((changed, id, battery));
        }
    }
    power.delivering = false;
    None
}

fn deliver(only: Option<u64>, poll: Option<fn() -> Option<Battery>>) {
    let is_unknown = || power().as_ref().is_some_and(|power| power.readings.device.is_none() && !power.readings.unknown_since.is_empty());
    let system = poll.filter(|_| is_unknown()).and_then(|poll| poll());
    {
        let mut guard = power();
        let Some(power) = guard.as_mut() else { return };
        let reports = power.readings.reports(only, poll.is_some(), Instant::now(), || system);
        power.reports.extend(reports);
        if std::mem::replace(&mut power.delivering, true) {
            return;
        }
    }
    while let Some((changed, id, battery)) = next_report() {
        match battery {
            Battery::Absent => changed(id, false, 0.),
            Battery::Level(percent) => changed(id, true, percent),
        }
    }
}

fn update(generation: u64, device: Option<(bool, f64)>) {
    if power().as_mut().is_some_and(|power| power.generation == generation && power.readings.update(device)) {
        deliver(None, None);
    }
}

#[ffi_export]
pub fn loom_power_observe(id: u64, changed: extern "C" fn(u64, bool, f64)) {
    {
        let mut guard = power();
        let power = guard.get_or_insert_default();
        power.readings.unknown_since.insert(id, None);
        power.subscribers.insert(id, changed);
        if power.watch.is_none() {
            power.generation += 1;
            power.watch = Some(watch(power.generation));
        }
    }
    deliver(Some(id), None);
}

#[ffi_export]
pub fn loom_power_stop(id: u64) {
    let mut guard = power();
    let Some(power) = guard.as_mut() else { return };
    power.subscribers.remove(&id);
    if power.readings.remove(id)
        && let Some(watch) = power.watch.take()
    {
        power.generation += 1;
        watch.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listening() -> Readings {
        let mut readings = Readings::default();
        readings.unknown_since.insert(1, None);
        readings
    }

    fn after(readings: &mut Readings, start: Instant, seconds: u64, polling: bool, system: Option<Battery>) -> Vec<(u64, Battery)> {
        readings.reports(None, polling, start + Duration::from_secs(seconds), || system)
    }

    fn of(present: bool, percentage: f64) -> Vec<(u64, Battery)> {
        let mut readings = listening();
        readings.update(Some((present, percentage)));
        after(&mut readings, Instant::now(), 0, false, None)
    }

    #[test]
    fn a_present_battery_has_a_level_and_rounding_errors_of_two_full_ones_are_gone() {
        for (percentage, percent) in [(0.4, 0.4), (15., 15.), (37.4285, 37.43), (39.49999999999999, 39.5), (100., 100.), (100. * (41.72 + 58.29) / (41.72 + 58.29), 100.), (20.000000000000004, 20.)] {
            assert_eq!(of(true, percentage), [(1, Battery::Level(percent))], "{percentage}");
        }
    }

    #[test]
    fn no_battery_is_said_and_an_unreadable_one_is_not() {
        assert_eq!(of(false, 0.), [(1, Battery::Absent)]);
        assert_eq!(of(false, 15.), [(1, Battery::Absent)]);
        assert_eq!(of(true, 0.).is_empty(), cfg!(target_os = "linux"));
        for percentage in [-1., 100.5, 204.351, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(of(true, percentage), [], "{percentage}");
        }
    }

    #[test]
    fn a_changed_reading_is_followed_and_an_unknown_one_reports_nothing() {
        let (mut readings, start) = (listening(), Instant::now());
        assert_eq!(after(&mut readings, start, 0, false, None), []);
        assert!(readings.update(Some((true, 15.))));
        assert!(!readings.update(Some((true, 15.))));
        assert_eq!(after(&mut readings, start, 0, false, None), [(1, Battery::Level(15.))]);
        assert!(readings.update(None));
        assert_eq!(after(&mut readings, start, 0, false, None), []);
        assert!(readings.update(Some((false, 0.))));
        assert_eq!(after(&mut readings, start, 0, false, None), [(1, Battery::Absent)]);
    }

    #[test]
    fn the_system_battery_is_polled_only_after_the_grace_and_upower_takes_precedence() {
        let (mut readings, start) = (listening(), Instant::now());
        let system = Some(Battery::Level(65.));
        assert_eq!(after(&mut readings, start, 0, false, system), []);
        assert_eq!(after(&mut readings, start, 2, true, system), []);
        assert_eq!(after(&mut readings, start, 30, false, system), []);
        assert_eq!(after(&mut readings, start, 30, true, system), [(1, Battery::Level(65.))]);
        readings.update(Some((true, 80.)));
        assert_eq!(after(&mut readings, start, 60, true, system), [(1, Battery::Level(80.))]);
        readings.update(None);
        assert_eq!(after(&mut readings, start, 90, true, system), []);
        assert_eq!(after(&mut readings, start, 120, true, system), [(1, Battery::Level(65.))]);
    }

    #[test]
    fn a_system_battery_that_cannot_be_read_gives_no_report() {
        let (mut readings, start) = (listening(), Instant::now());
        assert_eq!(after(&mut readings, start, 0, false, None), []);
        assert_eq!(after(&mut readings, start, 30, true, None), []);
    }

    #[test]
    fn a_removed_subscription_hears_nothing_and_the_last_one_forgets_the_device() {
        let (mut readings, start) = (listening(), Instant::now());
        readings.unknown_since.insert(2, None);
        readings.update(Some((true, 15.)));
        assert!(!readings.remove(1));
        assert_eq!(after(&mut readings, start, 0, false, None), [(2, Battery::Level(15.))]);
        assert!(readings.remove(2));
        assert_eq!(readings.device, None);
        assert!(!readings.update(Some((true, 30.))));
        assert_eq!(after(&mut readings, start, 0, false, None), []);
    }
}
