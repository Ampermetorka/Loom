use super::{bus, files};
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    env, io, iter, process,
    sync::{Mutex, MutexGuard, PoisonError, mpsc},
    thread,
};
use zbus::{
    blocking::{Connection, MessageIterator, fdo::DBusProxy},
    message::Message,
    zvariant::Value,
};

const LAUNCHER: &str = "com.canonical.Unity";
const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
const PATH: &str = "/com/canonical/unity/launcherentry/telegram";
const DESKTOP: &str = ".desktop";

struct Launcher {
    connection: Connection,
    uri: String,
    count: Count,
}

#[derive(Default)]
struct Count {
    applied: Option<i64>,
    wanted: i64,
}

impl Count {
    fn want(&mut self, label: Option<&str>) {
        self.wanted = label.and_then(|label| label.parse().ok()).unwrap_or(0).max(0);
    }

    fn send(&mut self, send: impl FnOnce(i64) -> bool) {
        if self.applied != Some(self.wanted) {
            self.applied = send(self.wanted).then_some(self.wanted);
        }
    }
}

static IDENTITY: Mutex<Option<String>> = Mutex::new(None);
static LAUNCHERS: Mutex<Option<Launcher>> = Mutex::new(None);

fn lock<T>(slot: &Mutex<T>) -> MutexGuard<'_, T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn identity() -> Option<String> {
    lock(&IDENTITY).clone()
}

fn data_folders(variable: impl Fn(&str) -> Option<String>, home: &str) -> Vec<String> {
    let user = variable("XDG_DATA_HOME").filter(|folder| folder.starts_with('/')).unwrap_or_else(|| format!("{home}/.local/share"));
    let shared = variable("XDG_DATA_DIRS").unwrap_or_default();
    let mut folders: Vec<_> = iter::once(user).chain(shared.split(':').filter(|folder| folder.starts_with('/')).map(Into::into)).collect();
    if folders.len() == 1 {
        folders.extend(["/usr/local/share".into(), "/usr/share".into()]);
    }
    folders
}

fn desktop_file(variable: impl Fn(&str) -> Option<String>, process: u32, home: &str) -> String {
    let set = |name| variable(name).filter(|value| !value.is_empty());
    let parts = |path: &str| path.split('/').filter(|part| !part.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    if let Some(id) = set("FLATPAK_ID") {
        return id + DESKTOP;
    }
    let is_own = set("GIO_LAUNCHED_DESKTOP_FILE_PID").is_some_and(|id| id == process.to_string());
    let Some(path) = set("GIO_LAUNCHED_DESKTOP_FILE").filter(|_| is_own) else { return format!("telegram{DESKTOP}") };
    let mut names = parts(&path);
    let folders = if path.starts_with('/') { data_folders(&variable, home) } else { Vec::new() };
    let inside = folders.iter().find_map(|folder| names.strip_prefix(parts(&format!("{folder}/applications")).as_slice()).filter(|rest| !rest.is_empty()));
    inside.map(|rest| rest.join("-")).or_else(|| names.pop()).unwrap_or(path)
}

fn application(desktop_file: &str) -> &str {
    desktop_file.strip_suffix(DESKTOP).unwrap_or(desktop_file)
}

pub(super) fn identify(desktop_file: &str) -> &str {
    let id = application(desktop_file);
    *lock(&IDENTITY) = Some(id.to_owned());
    id
}

fn uri(desktop_file: &str) -> Option<String> {
    let is_plain = desktop_file.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte));
    let is_known = is_plain && desktop_file.ends_with(DESKTOP) && !desktop_file.starts_with('.') && desktop_file.len() <= 255;
    is_known.then(|| format!("application://{desktop_file}"))
}

fn started(message: &Message, owner: &mut String) -> bool {
    bus::replace_owner(message, LAUNCHER, owner).is_some() && !owner.is_empty()
}

fn properties(count: i64) -> HashMap<&'static str, Value<'static>> {
    HashMap::from([("count", Value::from(count)), ("count-visible", Value::from(count > 0))])
}

fn update(change: impl FnOnce(&mut Count)) {
    if let Some(Launcher { connection, uri, count }) = lock(&LAUNCHERS).as_mut() {
        change(count);
        count.send(|count| connection.emit_signal(None::<&str>, PATH, INTERFACE, "Update", &(uri.as_str(), properties(count))).is_ok());
    }
}

fn start<T>(
    slot: &Mutex<Option<T>>,
    entry: T,
    spawn: impl FnOnce(Box<dyn FnOnce() + Send + 'static>) -> io::Result<()>,
    listen: impl FnOnce() + Send + 'static,
) -> io::Result<()> {
    let (ready, gate) = mpsc::sync_channel(1);
    spawn(Box::new(move || {
        if gate.recv().is_ok() {
            listen();
        }
    }))?;
    *lock(slot) = Some(entry);
    let _ = ready.send(());
    Ok(())
}

fn connect(connection: Connection, uri: String) -> zbus::Result<()> {
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;
    let rule = bus::owner_rule(LAUNCHER);
    bus.add_match_rule(rule.as_str().try_into()?)?;
    let mut owner = bus.get_name_owner(LAUNCHER.try_into()?).map(|name| name.to_string()).unwrap_or_default();
    let spawn = |task: Box<dyn FnOnce() + Send + 'static>| {
        thread::Builder::new().name("loom-launcher".into()).spawn(task).map(|_| ())
    };
    start(&LAUNCHERS, Launcher { connection, uri, count: Count::default() }, spawn, move || {
        for message in messages {
            let Ok(message) = message else { break };
            if started(&message, &mut owner) {
                update(|count| count.applied = None);
            }
        }
        lock(&LAUNCHERS).take();
    })?;
    Ok(())
}

#[ffi_export]
pub fn loom_host_identify() -> usize {
    let variable = |name: &str| env::var_os(name).map(|value| value.to_string_lossy().into_owned());
    let home = env::home_dir().unwrap_or_default();
    let file = desktop_file(variable, process::id(), &home.to_string_lossy());
    if let Some(uri) = uri(&file).filter(|_| lock(&LAUNCHERS).is_none()) {
        _ = bus::session().and_then(|connection| connect(connection, uri));
    }
    files::opened(identify(&file).into())
}

#[ffi_export]
pub fn loom_launcher_update(label: Option<char_p::Ref<'_>>) {
    update(|count| count.want(label.as_ref().map(|label| label.to_str())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::bus::BUS;

    fn owner_changed(path: &str, sender: &str, interface: &str, name: &str, old: &str, new: &str) -> Message {
        Message::signal(path, interface, "NameOwnerChanged").unwrap().sender(sender).unwrap().build(&(name, old, new)).unwrap()
    }

    #[test]
    fn only_a_launcher_that_appears_counts_as_a_start() {
        let mut owner = String::new();
        assert!(started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, "", ":1.7"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, ":1.7", ":1.8"), &mut owner));
        assert_eq!(owner, ":1.8");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, ":1.8", ""), &mut owner));
        assert_eq!(owner, "");
        assert!(started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, "", ":1.9"), &mut owner));
        assert_eq!(owner, ":1.9");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, "org.example.Other", ":1.9", ":1.10"), &mut owner));
        assert_eq!(owner, ":1.9");
    }

    #[test]
    fn invalid_owner_changed_headers_and_types_are_ignored() {
        let mut owner = ":1.7".to_owned();
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, "org.example.Other", LAUNCHER, ":1.7", ":1.8"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/example/Other", BUS, BUS, LAUNCHER, ":1.7", ":1.8"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", ":1.5", BUS, LAUNCHER, ":1.7", ":1.8"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, "org.example.Other", ":1.7", ":1.8"), &mut owner));
        assert_eq!(owner, ":1.7");
        let method = Message::method_call("/org/freedesktop/DBus", "NameOwnerChanged")
            .unwrap()
            .sender(BUS)
            .unwrap()
            .interface(BUS)
            .unwrap()
            .build(&(LAUNCHER, ":1.7", ":1.8"))
            .unwrap();
        assert!(!started(&method, &mut owner));
        assert_eq!(owner, ":1.7");
    }

    #[test]
    fn duplicate_and_stale_owner_changes_are_ignored() {
        let mut owner = ":1.7".to_owned();
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, ":1.7", ":1.7"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, ":1.5", ""), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, ":1.5", ":1.8"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, ":1.5", ":1.7"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, "", ":1.5"), &mut owner));
        assert_eq!(owner, ":1.7");
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, "", ":1.7"), &mut owner));
        assert_eq!(owner, ":1.7");
        let mut empty = String::new();
        assert!(!started(&owner_changed("/org/freedesktop/DBus", BUS, BUS, LAUNCHER, "", ""), &mut empty));
        assert_eq!(empty, "");
    }

    #[test]
    fn the_count_is_hidden_at_zero() {
        assert_eq!(properties(0)["count-visible"], Value::from(false));
        assert_eq!(properties(12)["count-visible"], Value::from(true));
        assert_eq!(properties(12)["count"], Value::from(12i64));
    }

    #[test]
    fn the_update_has_the_signature_launchers_read() {
        let message = Message::signal(PATH, INTERFACE, "Update").unwrap().build(&("application://telegram.desktop", properties(3))).unwrap();
        assert_eq!(message.header().signature().to_string_no_parens(), "sa{sv}");
    }

    #[test]
    fn start_leaves_slot_empty_and_emits_nothing_when_spawn_fails() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let slot = Mutex::new(None);
        let emitted = Arc::new(AtomicBool::new(false));
        let emitted_in = emitted.clone();
        let result = start(
            &slot,
            (),
            |_| Err(io::Error::new(io::ErrorKind::WouldBlock, "spawn failed")),
            move || {
                emitted_in.store(true, Ordering::SeqCst);
            },
        );
        assert!(result.is_err());
        assert!(slot.lock().unwrap().is_none());
        assert!(!emitted.load(Ordering::SeqCst));
    }

    #[test]
    fn start_installs_slot_before_reader_emits_any_event() {
        use std::time::Duration;

        static SLOT: Mutex<Option<()>> = Mutex::new(None);
        *SLOT.lock().unwrap() = None;
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let result = start(
            &SLOT,
            (),
            |task| {
                thread::spawn(move || {
                    started_tx.send(()).unwrap();
                    task();
                });
                started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                thread::sleep(Duration::from_millis(20));
                Ok(())
            },
            move || {
                let installed = SLOT.lock().unwrap().is_some();
                done_tx.send((installed, true)).unwrap();
            },
        );
        assert!(result.is_ok());
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(5)), Ok((true, true)));
        assert!(SLOT.lock().unwrap().is_some());
    }

    fn variables<'a>(set: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<String> + 'a {
        |name| set.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).into())
    }

    #[test]
    fn the_desktop_file_of_the_process_is_used() {
        let file = |set: &[(&str, &str)]| desktop_file(variables(set), 41, "/home/me");
        let launched = |path, process| file(&[("GIO_LAUNCHED_DESKTOP_FILE", path), ("GIO_LAUNCHED_DESKTOP_FILE_PID", process)]);
        assert_eq!(file(&[]), "telegram.desktop");
        assert_eq!(file(&[("FLATPAK_ID", "org.example.App")]), "org.example.App.desktop");
        assert_eq!(file(&[("FLATPAK_ID", ""), ("GIO_LAUNCHED_DESKTOP_FILE", "/usr/share/applications/chat.desktop")]), "telegram.desktop");
        assert_eq!(launched("/usr/share/applications/chat.desktop", "41"), "chat.desktop");
        assert_eq!(launched("/usr/share/applications/terminal.desktop", "40"), "telegram.desktop");
        assert_eq!(launched("/usr/share/applications/terminal.desktop", "041"), "telegram.desktop");
        assert_eq!(launched("/usr/share/applications/", "41"), "applications");
        assert_eq!(launched("vendor/chat.desktop", "41"), "chat.desktop");
        assert_eq!(launched("//", "41"), "//");
        assert_eq!(launched("", "41"), "telegram.desktop");
    }

    #[test]
    fn the_window_has_the_name_of_its_desktop_file() {
        for (file, id) in [("org.example.App.desktop", "org.example.App"), ("org.example.App", "org.example.App"), ("telegram", "telegram"), ("app", "app"), ("", "")] {
            assert_eq!(application(file), id);
        }
    }

    #[test]
    fn a_desktop_id_is_relative_to_the_applications_folder() {
        let file = |path| {
            let set = [
                ("XDG_DATA_HOME", "/home/me/.local/share"),
                ("XDG_DATA_DIRS", "/usr/local/share:/opt/share/"),
                ("GIO_LAUNCHED_DESKTOP_FILE", path),
                ("GIO_LAUNCHED_DESKTOP_FILE_PID", "41"),
            ];
            desktop_file(variables(&set), 41, "/home/me")
        };
        assert_eq!(file("/home/me/.local/share/applications/vendor/chat/Telegram.desktop"), "vendor-chat-Telegram.desktop");
        assert_eq!(file("/opt/share/applications/work/Telegram.desktop"), "work-Telegram.desktop");
        assert_eq!(file("/tmp/applications/work/Telegram.desktop"), "Telegram.desktop");
    }

    #[test]
    fn folders_follow_the_base_directory_rules() {
        let folders = |set: &[(&str, &str)]| data_folders(variables(set), "/home/me");
        assert_eq!(folders(&[]), ["/home/me/.local/share", "/usr/local/share", "/usr/share"]);
        assert_eq!(folders(&[("XDG_DATA_HOME", "data"), ("XDG_DATA_DIRS", "/a:b:/c")]), ["/home/me/.local/share", "/a", "/c"]);
        assert_eq!(folders(&[("XDG_DATA_HOME", "/data/chat:work"), ("XDG_DATA_DIRS", ":b")]), ["/data/chat:work", "/usr/local/share", "/usr/share"]);
    }

    #[test]
    fn only_a_plain_desktop_file_has_an_address() {
        assert_eq!(uri("org.telegram.desktop").as_deref(), Some("application://org.telegram.desktop"));
        assert!(uri(&("a".repeat(247) + ".desktop")).is_some());
        for file in [".desktop", "../a.desktop", "foo", "a#b.desktop", "\u{e9}.desktop", &("a".repeat(248) + ".desktop")] {
            assert_eq!(uri(file), None, "{file}");
        }
    }

    #[test]
    fn a_label_is_sent_once_and_again_after_a_refusal() {
        let (mut count, mut sent) = (Count::default(), Vec::new());
        let labels = ["5", "5", "5", "007", "-1", "", "abc", "9223372036854775808", " 3", "+4", "99", "100", "100", "0", "12", "012", "1\"/>", "2147483647"];
        for label in labels {
            count.want(Some(label));
            count.send(|count| {
                sent.push(count);
                sent.len() != 1
            });
        }
        assert_eq!(sent, [5, 5, 7, 0, 4, 99, 100, 0, 12, 0, 2_147_483_647]);
    }

    #[test]
    fn a_count_beyond_32_bits_keeps_its_value() {
        let message = Message::signal(PATH, INTERFACE, "Update").unwrap().build(&("application://a.desktop", properties(4_294_967_297))).unwrap();
        let body = message.body();
        let (_, values) = body.deserialize::<(&str, HashMap<&str, Value<'_>>)>().unwrap();
        assert_eq!(values, HashMap::from([("count", Value::from(4_294_967_297i64)), ("count-visible", Value::from(true))]));
    }

    #[test]
    fn a_launcher_hears_every_new_count_and_the_last_one_after_its_restart() {
        let (_daemon, address) = bus::testing::daemon();
        let launcher = bus::testing::client(&address);
        let mut heard = MessageIterator::for_match_rule(format!("type='signal',interface='{INTERFACE}'").as_str(), &launcher, None).unwrap();
        let mut next = |expected: i64| {
            let message = heard.next().unwrap().unwrap();
            let body = message.body();
            let (uri, values) = body.deserialize::<(&str, HashMap<&str, Value<'_>>)>().unwrap();
            assert_eq!((message.header().path().unwrap().as_str(), uri), (PATH, "application://org.telegram.desktop"));
            assert_eq!(values, properties(expected));
        };
        connect(bus::testing::client(&address), uri("org.telegram.desktop").unwrap()).unwrap();
        for (label, count) in [(Some(c"42"), Some(42)), (Some(c"42"), None), (None, Some(0)), (Some(c"2147483647"), Some(2_147_483_647))] {
            loom_launcher_update(label.map(Into::into));
            if let Some(count) = count {
                next(count);
            }
        }
        launcher.request_name(LAUNCHER).unwrap();
        next(2_147_483_647);
        loom_launcher_update(None);
        next(0);
    }
}
