use super::audio::lock;
use jiff::{Timestamp, tz::TimeZone};
use loom_win32_shell::{
    registry::RegistryWatch,
    time_zone::{Zone, zone},
};
use safer_ffi::prelude::*;
use std::{
    sync::{
        Mutex,
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

const FORMATS: &str = r"Control Panel\International";
const ZONE: &str = r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation";
const SETTLE: Duration = Duration::from_millis(250);

static WATCHES: Mutex<Vec<RegistryWatch>> = Mutex::new(Vec::new());

fn identifier(zone: Zone, now: Timestamp) -> String {
    let keeps_time = |name: &String| TimeZone::get(name).is_ok_and(|named| named.to_offset(now).seconds() == zone.minutes * 60);
    let fixed = || match zone.minutes {
        0 => "GMT".to_owned(),
        minutes => format!("GMT{}{:02}{:02}", if minutes < 0 { '-' } else { '+' }, minutes.abs() / 60, minutes.abs() % 60),
    };
    zone.name.filter(|name| !zone.ignores_daylight && keeps_time(name)).unwrap_or_else(fixed)
}

fn settled(changed: impl Fn() + Send + 'static) -> Sender<()> {
    let (send, notices) = channel();
    let follow = move || {
        while notices.recv().is_ok() {
            while notices.recv_timeout(SETTLE).is_ok() {}
            changed();
        }
    };
    _ = thread::Builder::new().name("loom-region".into()).spawn(follow);
    send
}

#[ffi_export]
pub fn loom_time_zone(found: extern "C" fn(char_p::Raw)) {
    if let Some(name) = zone().and_then(|zone| char_p::Box::try_from(identifier(zone, Timestamp::now())).ok()) {
        found(name.as_ref().into());
    }
}

#[ffi_export]
pub fn loom_region_observe(changed: extern "C" fn()) {
    let formats = settled(move || changed());
    let zone = formats.clone();
    let watches = [RegistryWatch::new(FORMATS, move || _ = formats.send(())), RegistryWatch::of_machine(ZONE, move || _ = zone.send(()))];
    let previous = std::mem::replace(&mut *lock(&WATCHES), watches.into_iter().flatten().collect());
    drop(previous);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const WINTER: i64 = 1_768_478_400;
    const SUMMER: i64 = 1_784_116_800;

    fn found(name: Option<&str>, minutes: i32, ignores_daylight: bool, now: i64) -> String {
        identifier(Zone { name: name.map(str::to_owned), minutes, ignores_daylight }, Timestamp::from_second(now).unwrap())
    }

    #[test]
    fn a_name_is_kept_while_it_shows_the_clock_of_windows() {
        assert_eq!(found(Some("Europe/Berlin"), 60, false, WINTER), "Europe/Berlin");
        assert_eq!(found(Some("Europe/Berlin"), 120, false, SUMMER), "Europe/Berlin");
        assert_eq!(found(Some("Etc/UTC"), 0, false, WINTER), "Etc/UTC");
    }

    #[test]
    fn other_zones_use_the_offset_of_windows() {
        assert_eq!(found(Some("A/New_Zone"), 345, false, WINTER), "GMT+0545");
        assert_eq!(found(None, 180, false, WINTER), "GMT+0300");
        assert_eq!(found(None, -210, false, WINTER), "GMT-0330");
        assert_eq!(found(None, 0, false, WINTER), "GMT");
        assert_eq!(found(Some("Europe/Berlin"), 60, true, WINTER), "GMT+0100");
        assert_eq!(found(Some("Europe/Moscow"), 240, false, WINTER), "GMT+0400");
    }

    #[test]
    fn several_values_in_a_row_are_one_change() {
        static CHANGES: AtomicU32 = AtomicU32::new(0);
        let report = settled(|| _ = CHANGES.fetch_add(1, Ordering::SeqCst));
        for expected in 1..=2 {
            for _ in 0..10 {
                report.send(()).unwrap();
            }
            thread::sleep(SETTLE * 4);
            assert_eq!(CHANGES.load(Ordering::SeqCst), expected);
        }
    }

    #[test]
    fn the_region_and_the_zone_of_the_computer_are_followed() {
        static CHANGES: AtomicU32 = AtomicU32::new(0);
        extern "C" fn changed() {
            CHANGES.fetch_add(1, Ordering::SeqCst);
        }
        loom_region_observe(changed);
        assert_eq!(lock(&WATCHES).len(), 2);
        thread::sleep(SETTLE * 4);
        assert_eq!(CHANGES.load(Ordering::SeqCst), 1);
    }
}
