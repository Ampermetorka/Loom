use super::super::bus;
use super::{Battery, deliver, level, update};
use futures::{
    StreamExt,
    future::{AbortHandle, Abortable},
};
use std::{
    collections::HashMap,
    fs,
    num::NonZeroU32,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use zbus::{Connection, Message, MessageStream, connection::Builder, fdo::DBusProxy, message::Type, zvariant::Value};

const SERVICE: &str = "org.freedesktop.UPower";
const PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const BODY_LIMIT: usize = 64 << 10;

const FIRST_RETRY: Duration = Duration::from_millis(250);
const MAX_RETRY: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_secs(30);
const SUPPLIES: &str = "/sys/class/power_supply";

pub(super) struct Watch {
    abort: AbortHandle,
    _stop: [mpsc::Sender<()>; 2],
}

impl Watch {
    pub(super) fn stop(self) {
        self.abort.abort();
    }
}

fn number(pack: &HashMap<String, String>, key: &str) -> Option<f64> {
    pack.get(key)?.parse().ok()
}

fn charge(pack: &HashMap<String, String>) -> Option<(&'static str, f64, f64, f64)> {
    let minimum = |unit: &str| number(pack, &format!("{unit}_EMPTY")).or_else(|| number(pack, &format!("{unit}_EMPTY_DESIGN"))).unwrap_or(0.);
    let mut estimate = None;
    for threshold in ["FULL", "FULL_DESIGN"] {
        for unit in ["ENERGY", "CHARGE"] {
            let Some(full) = number(pack, &format!("{unit}_{threshold}")) else { continue };
            let current = format!("{unit}_NOW");
            if let Some(now) = number(pack, &current) {
                return Some((unit, now, full, minimum(unit)));
            }
            if estimate.is_some() || pack.contains_key(&current) {
                continue;
            }
            let Some(percent) = number(pack, "CAPACITY").filter(|percent| (0.0..=100.0).contains(percent)) else { continue };
            let empty = minimum(unit);
            estimate = Some((unit, empty + (full - empty) * percent / 100., full, empty));
        }
    }
    estimate
}

fn system_battery(directory: &Path) -> Option<Battery> {
    let mut packs = Vec::new();
    let mut unreadable = false;
    for supply in fs::read_dir(directory).ok()? {
        let Ok(data) = supply.and_then(|supply| fs::read(supply.path().join("uevent"))) else {
            unreadable = true;
            continue;
        };
        let fields: HashMap<String, String> = String::from_utf8_lossy(&data)
            .lines()
            .filter_map(|line| line.strip_prefix("POWER_SUPPLY_")?.split_once('='))
            .filter(|(key, value)| !key.is_empty() && !value.is_empty())
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        let Some(kind) = fields.get("TYPE") else {
            unreadable = true;
            continue;
        };
        if kind == "Battery" && fields.get("SCOPE").is_none_or(|scope| scope != "Device") && fields.get("PRESENT").is_none_or(|present| present != "0") {
            packs.push(fields);
        }
    }
    if packs.is_empty() {
        return (!unreadable).then_some(Battery::Absent);
    }
    if let [pack] = packs.as_slice()
        && let Some(capacity) = number(pack, "CAPACITY")
    {
        return level(capacity);
    }
    let (mut remaining, mut total) = (0., 0.);
    for pack in &packs {
        let (unit, now, full, empty) = charge(pack)?;
        if !(now >= 0. && empty >= 0. && full > empty) {
            return None;
        }
        let scale = if unit == "ENERGY" || packs.len() == 1 {
            1.
        } else {
            number(pack, "VOLTAGE_MIN_DESIGN").filter(|voltage| *voltage > 0.)? / 1_000_000.
        };
        remaining += (now.max(empty).min(full) - empty) * scale;
        total += (full - empty) * scale;
    }
    level((10_000. * remaining / total).round() / 100.)
}

fn system_supplies() -> Option<Battery> {
    system_battery(Path::new(SUPPLIES))
}

fn reading(message: &Message) -> Option<(bool, f64)> {
    let body = message.body();
    if body.data().len() > BODY_LIMIT {
        return None;
    }
    let properties: HashMap<&str, Value> = body.deserialize().ok()?;
    match (properties.get("IsPresent"), properties.get("Percentage")) {
        (Some(Value::Bool(false)), _) => Some((false, 0.)),
        (Some(Value::Bool(true)), Some(Value::F64(level))) if level.is_finite() => Some((true, *level)),
        _ => None,
    }
}

fn device_changed(message: &Message) -> bool {
    let header = message.header();
    let body = message.body();
    header.path().is_some_and(|path| path.as_str() == PATH)
        && header.interface().is_some_and(|name| name.as_str() == PROPERTIES)
        && header.member().is_some_and(|name| name.as_str() == "PropertiesChanged")
        && body.data().len() <= BODY_LIMIT
        && body.deserialize::<(&str, HashMap<&str, Value>, Vec<&str>)>().is_ok_and(|(interface, changed, invalidated)| {
            interface == DEVICE && ["IsPresent", "Percentage"].iter().any(|key| changed.contains_key(key) || invalidated.contains(key))
        })
}

fn owner_change(message: &Message) -> Option<(String, String)> {
    let body = bus::owner_signal(message)?;
    if body.data().len() > BODY_LIMIT {
        return None;
    }
    let (name, old, new): (&str, &str, &str) = body.deserialize().ok()?;
    (name == SERVICE).then(|| (old.to_owned(), new.to_owned()))
}

async fn request(connection: &Connection) -> zbus::Result<NonZeroU32> {
    let call = Message::method_call(PATH, "GetAll")?.destination(SERVICE)?.interface(PROPERTIES)?.build(&DEVICE)?;
    connection.send(&call).await?;
    Ok(call.primary_header().serial_num())
}

async fn observe(id: u64) -> zbus::Result<()> {
    let connection = Builder::system()?.method_timeout(Duration::from_secs(3)).build().await?;
    let bus = DBusProxy::new(&connection).await?;
    let mut messages = MessageStream::from(&connection);
    let rule = format!("type='signal',sender='{SERVICE}',path='{PATH}',interface='{PROPERTIES}',member='PropertiesChanged',arg0='{DEVICE}'");
    bus.add_match_rule(rule.as_str().try_into()?).await?;
    let rule = bus::owner_rule(SERVICE);
    bus.add_match_rule(rule.as_str().try_into()?).await?;
    let mut owner = match bus.get_name_owner(SERVICE.try_into()?).await {
        Ok(name) => name.to_string(),
        Err(zbus::fdo::Error::NameHasNoOwner(_)) => String::new(),
        Err(error) => return Err(error.into()),
    };
    let mut pending = if owner.is_empty() { None } else { Some(request(&connection).await?) };
    while let Some(message) = messages.next().await {
        let message = message?;
        let header = message.header();
        if message.message_type() == Type::Signal
            && let Some((old, new)) = owner_change(&message)
        {
            if bus::apply_owner_change(&mut owner, &old, &new) {
                update(id, None);
                pending = if owner.is_empty() { None } else { Some(request(&connection).await?) };
            }
            continue;
        }
        if owner.is_empty() || !header.sender().is_some_and(|name| name.as_str() == owner) {
            continue;
        }
        match message.message_type() {
            Type::Signal if device_changed(&message) => {
                update(id, None);
                pending = Some(request(&connection).await?);
            }
            Type::MethodReturn if pending.is_some() && pending == header.reply_serial() => {
                pending = None;
                if let Some((present, level)) = reading(&message) {
                    update(id, Some((present, level)));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn watch(generation: u64) -> Watch {
    let (abort, registration) = AbortHandle::new_pair();
    let (stop, stopped) = mpsc::channel();
    let (stop_polling, polling) = mpsc::channel();
    _ = thread::Builder::new().name("loom-power-poll".into()).spawn(move || {
        while polling.recv_timeout(POLL) == Err(mpsc::RecvTimeoutError::Timeout) {
            deliver(None, Some(system_supplies));
        }
    });
    _ = thread::Builder::new().name("loom-power".into()).spawn(move || {
        let attempts = futures::stream::repeat(()).then(|()| observe(generation));
        let mut attempts = std::pin::pin!(Abortable::new(attempts, registration));
        let mut delay = FIRST_RETRY;
        loop {
            let start = Instant::now();
            if zbus::block_on(attempts.next()).is_none() {
                break;
            }
            update(generation, None);
            if start.elapsed() >= MAX_RETRY {
                delay = FIRST_RETRY;
            }
            if stopped.recv_timeout(delay) != Err(mpsc::RecvTimeoutError::Timeout) {
                break;
            }
            delay = (delay * 2).min(MAX_RETRY);
        }
    });
    Watch { abort, _stop: [stop, stop_polling] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{POWER, Power, loom_power_observe, loom_power_stop, power};
    use super::bus::BUS;
    use std::sync::Mutex;

    fn display<const N: usize>(properties: [(&str, Value<'_>); N]) -> Option<(bool, f64)> {
        let call = Message::method_call(PATH, "GetAll").unwrap().build(&DEVICE).unwrap();
        let reply = Message::method_return(&call.header()).unwrap().build(&HashMap::from(properties)).unwrap();
        reading(&reply)
    }

    #[test]
    fn a_missing_battery_differs_from_a_bad_reading() {
        let level = |value| display([("IsPresent", Value::Bool(true)), ("Percentage", value)]);
        assert_eq!(level(Value::F64(41.25)), Some((true, 41.25)));
        assert_eq!(display([("IsPresent", Value::Bool(false))]), Some((false, 0.)));
        assert_eq!(display([("Percentage", Value::F64(33.))]), None);
        assert_eq!(display([("IsPresent", Value::Bool(true))]), None);
        assert_eq!(level(Value::from("14")), None);
        assert_eq!(level(Value::F64(f64::NAN)), None);
        assert_eq!(level(Value::F64(f64::INFINITY)), None);
        assert_eq!(display([("IsPresent", Value::Bool(false)), ("other", Value::from("a".repeat(BODY_LIMIT)))]), None);
    }

    #[test]
    fn only_changes_to_the_display_battery_trigger_a_read() {
        let changed = |path: &str, interface: &str, key: &str| {
            let signal = Message::signal(path, PROPERTIES, "PropertiesChanged").unwrap();
            let body = (interface, HashMap::<&str, Value>::new(), vec![key]);
            device_changed(&signal.build(&body).unwrap())
        };
        assert!(changed(PATH, DEVICE, "Percentage"));
        assert!(changed(PATH, DEVICE, "IsPresent"));
        assert!(!changed(PATH, DEVICE, "UpdateTime"));
        assert!(!changed(PATH, SERVICE, "Percentage"));
        assert!(!changed("/other", DEVICE, "Percentage"));
    }

    fn owner_signal(sender: &str, path: &str, interface: &str, name: &str, old: &str, new: &str) -> Message {
        Message::signal(path, interface, "NameOwnerChanged")
            .unwrap()
            .sender(sender)
            .unwrap()
            .build(&(name, old, new))
            .unwrap()
    }

    fn apply_owner_change(current: &mut String, message: &Message) -> bool {
        let Some((old, new)) = owner_change(message) else {
            return false;
        };
        bus::apply_owner_change(current, &old, &new)
    }

    #[test]
    fn only_the_bus_can_announce_a_new_owner() {
        let check = |sender: &str, path: &str, interface: &str, name: &str| {
            let mut owner = ":1.1".to_owned();
            let applied = apply_owner_change(&mut owner, &owner_signal(sender, path, interface, name, ":1.1", ":1.2"));
            (applied, owner)
        };
        assert_eq!(check(BUS, "/org/freedesktop/DBus", BUS, SERVICE), (true, ":1.2".to_owned()));
        assert_eq!(check(":1.3", "/org/freedesktop/DBus", BUS, SERVICE), (false, ":1.1".to_owned()));
        assert_eq!(check(BUS, "/other", BUS, SERVICE), (false, ":1.1".to_owned()));
        assert_eq!(check(BUS, "/org/freedesktop/DBus", "other.interface", SERVICE), (false, ":1.1".to_owned()));
        assert_eq!(check(BUS, "/org/freedesktop/DBus", BUS, "other.service"), (false, ":1.1".to_owned()));
    }

    #[test]
    fn stale_loss_owner_change_is_ignored() {
        let mut owner = ":1.9".to_owned();
        let message = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, ":1.5", "");
        assert!(!apply_owner_change(&mut owner, &message));
        assert_eq!(owner, ":1.9");
    }

    #[test]
    fn stale_replace_owner_change_is_ignored() {
        let mut owner = ":1.9".to_owned();
        let other = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, ":1.5", ":1.7");
        assert!(!apply_owner_change(&mut owner, &other));
        assert_eq!(owner, ":1.9");
        let same_new = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, ":1.5", ":1.9");
        assert!(!apply_owner_change(&mut owner, &same_new));
        assert_eq!(owner, ":1.9");
    }

    #[test]
    fn stale_activation_owner_change_is_ignored() {
        let mut owner = ":1.9".to_owned();
        let other = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, "", ":1.5");
        assert!(!apply_owner_change(&mut owner, &other));
        assert_eq!(owner, ":1.9");
        let same_new = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, "", ":1.9");
        assert!(!apply_owner_change(&mut owner, &same_new));
        assert_eq!(owner, ":1.9");
    }

    #[test]
    fn duplicate_owner_change_is_ignored() {
        let mut owner = ":1.2".to_owned();
        let message = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, ":1.2", ":1.2");
        assert!(!apply_owner_change(&mut owner, &message));
        assert_eq!(owner, ":1.2");
        let mut empty = String::new();
        let empty_message = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, "", "");
        assert!(!apply_owner_change(&mut empty, &empty_message));
        assert_eq!(empty, "");
    }

    #[test]
    fn genuine_activation_replace_and_loss_update_owner() {
        let mut owner = String::new();
        let activation = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, "", ":1.2");
        assert!(apply_owner_change(&mut owner, &activation));
        assert_eq!(owner, ":1.2");
        let replace = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, ":1.2", ":1.3");
        assert!(apply_owner_change(&mut owner, &replace));
        assert_eq!(owner, ":1.3");
        let loss = owner_signal(BUS, "/org/freedesktop/DBus", BUS, SERVICE, ":1.3", "");
        assert!(apply_owner_change(&mut owner, &loss));
        assert_eq!(owner, "");
    }

    #[test]
    fn a_callback_finds_no_lock_and_may_observe_and_stop() {
        static HEARD: Mutex<Vec<(u64, bool, f64)>> = Mutex::new(Vec::new());
        extern "C" fn quiet(_: u64, _: bool, _: f64) {
            panic!("a stopped subscription was told");
        }
        extern "C" fn probe(id: u64, present: bool, percent: f64) {
            assert!(POWER.try_lock().is_ok());
            loom_power_observe(8, quiet);
            loom_power_stop(8);
            HEARD.lock().unwrap().push((id, present, percent));
        }
        let (stops, _stopped): (Vec<_>, Vec<_>) = (0..2).map(|_| mpsc::channel()).unzip();
        let mut state = Power { generation: 2, watch: Some(Watch { abort: AbortHandle::new_pair().0, _stop: stops.try_into().unwrap() }), ..Power::default() };
        state.readings.unknown_since.insert(7, None);
        state.subscribers.insert(7, probe);
        *power() = Some(state);
        update(1, Some((true, 90.)));
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            update(2, Some((true, 41.)));
            done.send(()).unwrap();
        });
        finished.recv_timeout(Duration::from_secs(10)).expect("the callback's own calls returned");
        loom_power_stop(7);
        update(2, Some((true, 40.)));
        assert_eq!(*HEARD.lock().unwrap(), [(7, true, 41.)]);
    }

    fn supply(root: &Path, name: &str, fields: &[&str]) {
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join("uevent"), fields.iter().map(|field| format!("POWER_SUPPLY_{field}\n")).collect::<String>()).unwrap();
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("loom-power-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn system_batteries_without_upower() {
        let root = folder("system");
        assert_eq!(system_battery(&root.join("missing")), None);
        let read = |root: &Path| system_battery(root);
        supply(&root, "AC", &["TYPE=Mains"]);
        supply(&root, "mouse", &["TYPE=Battery", "SCOPE=Device", "CAPACITY=10"]);
        supply(&root, "BAT1", &["TYPE=Battery", "PRESENT=0"]);
        assert_eq!(read(&root), Some(Battery::Absent));
        supply(&root, "BAT0", &["TYPE=Battery", "CAPACITY=80", "ENERGY_NOW=32000000", "ENERGY_FULL=40000000"]);
        assert_eq!(read(&root), Some(Battery::Level(80.)));
        supply(&root, "BAT1", &["TYPE=Battery", "ENERGY_FULL=10000000", "CAPACITY=95", "CHARGE_NOW=200000", "CHARGE_FULL=1000000", "VOLTAGE_MIN_DESIGN=10000000"]);
        assert_eq!(read(&root), Some(Battery::Level(68.)));
        supply(&root, "BAT0", &["TYPE=Battery", "CAPACITY=80", "ENERGY_FULL=40000000"]);
        assert_eq!(read(&root), Some(Battery::Level(68.)));
        supply(&root, "BAT0", &["TYPE=Battery", "CAPACITY=101", "ENERGY_FULL=40000000"]);
        assert_eq!(read(&root), None);
        supply(&root, "BAT0", &["TYPE=Battery", "CAPACITY=80"]);
        assert_eq!(read(&root), None);
        supply(&root, "BAT0", &["TYPE=Battery", "ENERGY_NOW=30000000", "ENERGY_FULL=40000000", "ENERGY_EMPTY=10000000", "ENERGY_FULL_DESIGN=50000000", "ENERGY_EMPTY_DESIGN=5000000"]);
        assert_eq!(read(&root), Some(Battery::Level(55.)));
        supply(&root, "BAT1", &["TYPE=Battery", "CHARGE_NOW=100000", "CHARGE_FULL_DESIGN=1200000", "CHARGE_EMPTY_DESIGN=200000", "VOLTAGE_MIN_DESIGN=10000000"]);
        assert_eq!(read(&root), Some(Battery::Level(50.)));
        supply(&root, "BAT1", &["TYPE=Battery", "CAPACITY=40", "CHARGE_FULL_DESIGN=1200000", "CHARGE_EMPTY_DESIGN=200000", "VOLTAGE_MIN_DESIGN=10000000"]);
        assert_eq!(read(&root), Some(Battery::Level(60.)));
        supply(&root, "BAT1", &["TYPE=Battery", "PRESENT=0"]);
        supply(&root, "BAT0", &["TYPE=Battery", "ENERGY_NOW=30000000", "ENERGY_FULL_DESIGN=50000000"]);
        assert_eq!(read(&root), Some(Battery::Level(60.)));
        supply(&root, "BAT1", &["TYPE=Battery", "PRESENT=1"]);
        assert_eq!(read(&root), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_unreadable_or_untyped_sibling_does_not_hide_a_battery() {
        let root = folder("sibling");
        fs::create_dir_all(root.join("unreadable")).unwrap();
        assert_eq!(system_battery(&root), None);
        supply(&root, "untyped", &["NAME=ucsi"]);
        assert_eq!(system_battery(&root), None);
        supply(&root, "BAT0", &["TYPE=Battery", "CAPACITY=73"]);
        assert_eq!(system_battery(&root), Some(Battery::Level(73.)));
        fs::remove_dir_all(&root).unwrap();
    }
}
