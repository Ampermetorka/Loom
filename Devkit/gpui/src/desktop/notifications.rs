use super::{activation::{self, Alerts}, bus::{self, BUS}, sound_theme::notification_file};
use LoomNotificationEventKind as Kind;
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    io, ptr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
};
use zbus::{
    blocking::{Connection, fdo::DBusProxy},
    message::{Flags, Message, Type},
    zvariant::Value,
};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const BODY_LIMIT: usize = 1 << 20;
const TEXT_LIMIT: usize = 64 << 10;
const COUNT_LIMIT: usize = 256;

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LoomNotificationEventKind {
    #[default]
    Capabilities,
    Inhibited,
    Shown,
    Closed,
    Invoked,
    Replied,
    ServerChanged,
    Lost,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomNotificationName {
    text: char_p::Raw,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomNotificationNames {
    data: *const LoomNotificationName,
    length: usize,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomNotificationEvent {
    pub(super) kind: LoomNotificationEventKind,
    connection: u32,
    id: u32,
    shown: u32,
    known: bool,
    inhibited: bool,
    text: Option<char_p::Raw>,
    names: LoomNotificationNames,
}

type Receive = Arc<dyn Fn(u32, Event) + Send + Sync>;

#[derive(Clone)]
struct Listener {
    connection: u32,
    receive: Receive,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Event {
    kind: Kind,
    id: u32,
    shown: u32,
    inhibited: Option<bool>,
    text: Option<String>,
    names: Option<Vec<String>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Call {
    Capabilities(u32),
    Inhibited(u32),
    Notify(u32),
}

enum Capabilities {
    Asked(u32),
    Recovered(Vec<String>),
}

struct Notifications {
    connection: Connection,
    listener: Listener,
    owner: String,
    alerts: Alerts,
    pending: bus::Calls<Call>,
    capabilities: Option<Capabilities>,
}

#[derive(Debug, PartialEq)]
enum Signal {
    Closed(u32),
    Token(u32, String),
    Invoked(u32, String),
    Replied(u32, String),
}

static NOTIFICATIONS: Mutex<Option<Notifications>> = Mutex::new(None);
static CONNECTIONS: AtomicU32 = AtomicU32::new(0);

fn lock() -> MutexGuard<'static, Option<Notifications>> {
    NOTIFICATIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn notifications<T>(connection: u32, f: impl FnOnce(&mut Notifications) -> T) -> Option<T> {
    lock().as_mut().filter(|n| n.listener.connection == connection).map(f)
}

impl Event {
    fn new(kind: Kind, id: u32) -> Self {
        Self { kind, id, ..Self::default() }
    }

    fn send(self, connection: u32, receive: extern "C" fn(LoomNotificationEvent)) {
        let string = |text: String| char_p::Box::try_from(text).ok();
        let text = self.text.and_then(string);
        let names: Option<Vec<_>> = self.names.map(|names| names.into_iter().filter_map(string).collect());
        let rows: Option<Vec<_>> = names.as_ref().map(|names| names.iter().map(|name| LoomNotificationName { text: name.as_ref().into() }).collect());
        receive(LoomNotificationEvent {
            kind: self.kind,
            connection,
            id: self.id,
            shown: self.shown,
            known: self.inhibited.is_some(),
            inhibited: self.inhibited == Some(true),
            text: text.as_ref().map(|text| text.as_ref().into()),
            names: LoomNotificationNames { data: rows.as_ref().map_or(ptr::null(), Vec::as_ptr), length: rows.as_ref().map_or(0, Vec::len) },
        });
    }
}

fn accepts(text: &str) -> bool {
    text.len() <= TEXT_LIMIT && !text.contains('\0')
}

fn capabilities(message: &Message) -> Option<Vec<String>> {
    let body = message.body();
    if body.data().len() > BODY_LIMIT {
        return None;
    }
    let names: Vec<String> = body.deserialize().ok()?;
    (names.len() <= COUNT_LIMIT && names.iter().all(|name| accepts(name))).then_some(names)
}

fn inhibited(message: &Message) -> Option<bool> {
    bool::try_from(message.body().deserialize::<Value<'_>>().ok()?).ok()
}

fn signal(member: &str, message: &Message) -> Option<Signal> {
    let body = message.body();
    if body.data().len() > BODY_LIMIT {
        return None;
    }
    let text = || body.deserialize::<(u32, String)>().ok().filter(|(_, text)| accepts(text));
    match member {
        "NotificationClosed" => body.deserialize::<(u32, u32)>().ok().map(|(id, _)| Signal::Closed(id)),
        "ActivationToken" => text().map(|(id, token)| Signal::Token(id, token)),
        "ActionInvoked" => text().map(|(id, action)| Signal::Invoked(id, action)),
        "NotificationReplied" => text().map(|(id, reply)| Signal::Replied(id, reply)),
        _ => None,
    }
}

impl Listener {
    fn tell(&self, event: Event) {
        (self.receive)(self.connection, event);
    }
}

impl Call {
    fn finish(self, to: &Listener, reply: Option<&Message>) {
        to.tell(match self {
            Self::Capabilities(id) => Event { names: reply.and_then(capabilities), ..Event::new(Kind::Capabilities, id) },
            Self::Inhibited(id) => Event { inhibited: reply.and_then(inhibited), ..Event::new(Kind::Inhibited, id) },
            Self::Notify(id) => {
                let shown = reply.and_then(|m| m.body().deserialize::<u32>().ok()).unwrap_or(0);
                if shown != 0 {
                    notifications(to.connection, |n| n.alerts.show(shown));
                }
                Event { shown, ..Event::new(Kind::Shown, id) }
            }
        });
    }
}

fn is_genuine(kind: Type, sender: &str, owner: &str) -> bool {
    !sender.is_empty() && (sender == owner || kind == Type::Error && sender == BUS)
}

fn owner_changed(owner: &mut String, alerts: &mut Alerts, capabilities: &mut Option<Capabilities>, old: &str, new: &str) -> Option<bool> {
    if !bus::apply_owner_change(owner, old, new) {
        return None;
    }
    let lost = !old.is_empty();
    *alerts = Alerts::default();
    if lost {
        *capabilities = None;
    }
    Some(lost)
}

fn receive(to: &Listener, message: &Message) {
    let header = message.header();
    let sender = header.sender().map(|name| name.as_str()).unwrap_or_default();
    let kind = message.message_type();
    match kind {
        Type::MethodReturn | Type::Error => {
            let reply = (kind == Type::MethodReturn).then_some(message);
            let answer = header.reply_serial().and_then(|serial| {
                notifications(to.connection, |n| is_genuine(kind, sender, &n.owner).then(|| n.pending.take(serial)).flatten()).flatten()
            });
            match answer {
                Some(bus::Answer::OnTime(call)) => call.finish(to, reply),
                Some(bus::Answer::Late(Call::Capabilities(id))) => {
                    let Some(names) = reply.and_then(capabilities) else { return };
                    let recovered = notifications(to.connection, |n| {
                        if n.owner != sender || !matches!(n.capabilities, Some(Capabilities::Asked(last)) if last == id) {
                            return false;
                        }
                        n.capabilities = Some(Capabilities::Recovered(names));
                        true
                    });
                    if recovered == Some(true) {
                        to.tell(Event::new(Kind::ServerChanged, 0));
                    }
                }
                _ => {}
            }
        }
        Type::Signal => match (header.interface().map(|name| name.as_str()), header.member().map(|name| name.as_str())) {
            (Some(SERVICE), Some(member)) if notifications(to.connection, |n| is_genuine(kind, sender, &n.owner)) == Some(true) => match signal(member, message) {
                Some(Signal::Closed(id)) => {
                    notifications(to.connection, |n| n.alerts.close(id));
                    to.tell(Event::new(Kind::Closed, id));
                }
                Some(Signal::Token(id, token)) => {
                    notifications(to.connection, |n| n.alerts.offer(id, token));
                }
                Some(Signal::Invoked(id, action)) => {
                    if let Some(token) = notifications(to.connection, |n| n.alerts.invoke(id)).flatten() {
                        activation::clicked(&token);
                    }
                    to.tell(Event { text: Some(action), ..Event::new(Kind::Invoked, id) });
                }
                Some(Signal::Replied(id, reply)) => to.tell(Event { text: Some(reply), ..Event::new(Kind::Replied, id) }),
                None => {}
            },
            (Some(BUS), Some("NameOwnerChanged")) => {
                if let Some((old, new)) = bus::owner_change(message, SERVICE)
                    && let Some(lost) = notifications(to.connection, |n| {
                        let lost = owner_changed(&mut n.owner, &mut n.alerts, &mut n.capabilities, &old, &new)?;
                        Some(if lost { n.pending.reset() } else { Vec::new() })
                    })
                    .flatten()
                {
                    to.tell(Event::new(Kind::ServerChanged, 0));
                    for call in lost {
                        call.finish(to, None);
                    }
                }
            }
            _ => {}
        },
        _ => {}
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
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(entry);
    let _ = ready.send(());
    Ok(())
}

fn connect(connection: Connection, receive: Receive) -> zbus::Result<u32> {
    let (pending, messages) = bus::messages(&connection);
    let bus = DBusProxy::new(&connection)?;
    let rules = [
        format!("type='signal',sender='{SERVICE}',path='{PATH}',interface='{SERVICE}'"),
        bus::owner_rule(SERVICE),
    ];
    for rule in &rules {
        bus.add_match_rule(rule.as_str().try_into()?)?;
    }
    let owner = bus.get_name_owner(SERVICE.try_into()?).map(|name| name.to_string()).unwrap_or_default();
    let to = Listener { connection: CONNECTIONS.fetch_add(1, Ordering::Relaxed) + 1, receive };
    let entry = Notifications { connection, listener: to.clone(), owner, alerts: Alerts::default(), pending, capabilities: None };
    let spawn = |task: Box<dyn FnOnce() + Send + 'static>| {
        thread::Builder::new().name("loom-notifications".into()).spawn(task).map(|_| ())
    };
    let number = to.connection;
    start(&NOTIFICATIONS, entry, spawn, move || {
        messages.listen(
            || notifications(to.connection, |n| n.pending.next()),
            |message| self::receive(&to, message),
            |call| call.finish(&to, None),
        );
        let mut slot = lock();
        let mut waiting = slot.take_if(|n| n.listener.connection == to.connection).map(|mut n| n.pending.reset()).unwrap_or_default();
        drop(slot);
        waiting.sort_unstable();
        for call in waiting {
            call.finish(&to, None);
        }
        to.tell(Event::new(Kind::Lost, 0));
    })?;
    Ok(number)
}

fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(n: &mut Notifications, interface: &str, member: &str, reply: Option<Call>, body: &B) -> bool {
    let message = Message::method_call(PATH, member)
        .and_then(|call| call.destination(SERVICE))
        .and_then(|call| call.interface(interface))
        .and_then(|call| if reply.is_some() { Ok(call) } else { call.with_flags(Flags::NoReplyExpected) })
        .and_then(|call| call.build(body));
    let Ok(message) = message else { return false };
    match reply {
        Some(call) => n.pending.send(&n.connection, &message, call, bus::STARTUP).is_ok(),
        None => n.connection.send(&message).is_ok(),
    }
}

#[ffi_export]
pub fn loom_notifications_connect(receive: extern "C" fn(LoomNotificationEvent)) -> u32 {
    let current = lock().as_ref().map(|n| n.listener.connection);
    let tell = move |connection, event: Event| event.send(connection, receive);
    current.unwrap_or_else(|| bus::session().and_then(|connection| connect(connection, Arc::new(tell))).unwrap_or(0))
}

#[ffi_export]
pub fn loom_notifications_capabilities(connection: u32, id: u32) -> bool {
    let recovered = notifications(connection, |n| match n.capabilities.take() {
        Some(Capabilities::Recovered(names)) => Ok((n.listener.clone(), names)),
        _ => {
            n.capabilities = Some(Capabilities::Asked(id));
            Err(call(n, SERVICE, "GetCapabilities", Some(Call::Capabilities(id)), &()))
        }
    });
    match recovered {
        Some(Ok((to, names))) => {
            to.tell(Event { names: Some(names), ..Event::new(Kind::Capabilities, id) });
            true
        }
        Some(Err(sent)) => sent,
        None => false,
    }
}

#[ffi_export]
pub fn loom_notifications_inhibited(connection: u32, id: u32) -> bool {
    let arguments = (SERVICE, "Inhibited");
    notifications(connection, |n| call(n, "org.freedesktop.DBus.Properties", "Get", Some(Call::Inhibited(id)), &arguments)) == Some(true)
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomNotificationAction<'a> {
    pub(super) key: char_p::Ref<'a>,
    pub(super) title: char_p::Ref<'a>,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomNotificationHint<'a> {
    name: char_p::Ref<'a>,
    text: Option<char_p::Ref<'a>>,
    flag: bool,
}

fn notification_hints<'a>(entry: &'a str, hints: &[LoomNotificationHint<'a>], sound_file: impl Fn(&str) -> Option<String>) -> Option<HashMap<&'a str, Value<'a>>> {
    let mut values = HashMap::with_capacity(hints.len() + 1);
    for hint in hints {
        let name = hint.name.to_str();
        let (key, value) = match (hint.text, hint.flag) {
            (None, flag) => (name, Value::from(flag)),
            (Some(_), true) => return None,
            (Some(text), false) if name == "sound-file" => {
                sound_file(text.to_str()).map_or(("sound-name", Value::from("message-new-instant")), |file| (name, Value::from(file)))
            }
            (Some(text), false) => (name, Value::from(text.to_str())),
        };
        values.insert(key, value);
    }
    values.insert("desktop-entry", Value::from(entry));
    Some(values)
}

#[ffi_export]
pub fn loom_notifications_send(
    connection: u32, id: u32, replaces: u32, summary: char_p::Ref<'_>, body: char_p::Ref<'_>, entry: char_p::Ref<'_>,
    actions: c_slice::Ref<'_, LoomNotificationAction<'_>>, hints: c_slice::Ref<'_, LoomNotificationHint<'_>>,
) -> bool {
    let fallback;
    let entry = if entry.to_str().is_empty() {
        fallback = super::window::identity().unwrap_or_default();
        fallback.as_str()
    } else {
        entry.to_str()
    };
    let Some(hints) = notification_hints(entry, &hints, |file| notification_file(file, entry)) else { return false };
    let actions: Vec<_> = actions.iter().flat_map(|action| [action.key.to_str(), action.title.to_str()]).collect();
    notifications(connection, |n| {
        let arguments = ("Telegram", replaces, "telegram", summary.to_str(), body.to_str(), actions, hints, -1i32);
        call(n, SERVICE, "Notify", Some(Call::Notify(id)), &arguments)
    }) == Some(true)
}

#[ffi_export]
pub fn loom_notifications_close(connection: u32, id: u32) {
    notifications(connection, |n| call(n, SERVICE, "CloseNotification", None, &(id,)));
}

#[cfg(test)]
mod tests {
    use super::*;

    static ONE_BUS: Mutex<()> = Mutex::new(());

    fn disconnect(daemon: bus::testing::Running) {
        drop(daemon);
        let deadline = std::time::Instant::now() + bus::PATIENCE;
        while lock().is_some() && std::time::Instant::now() < deadline {
            thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(lock().is_none());
    }

    fn ignored() -> Receive {
        Arc::new(|_, _| {})
    }

    fn told() -> (Receive, mpsc::Receiver<(u32, Event)>) {
        let (send, events) = mpsc::channel();
        (Arc::new(move |connection, event| _ = send.send((connection, event))), events)
    }

    fn server(address: &str) -> (Connection, mpsc::Receiver<Message>) {
        let service = bus::testing::client(address);
        service.request_name(SERVICE).unwrap();
        let messages = zbus::blocking::MessageIterator::from(&service);
        let (incoming, calls) = mpsc::channel();
        thread::spawn(move || {
            for message in messages.map_while(Result::ok) {
                if message.message_type() == Type::MethodCall && incoming.send(message).is_err() {
                    break;
                }
            }
        });
        (service, calls)
    }

    fn next(calls: &mpsc::Receiver<Message>, member: &str) -> Message {
        let message = calls.recv_timeout(bus::PATIENCE).unwrap();
        assert_eq!(message.header().member().unwrap(), member);
        message
    }

    fn show(connection: u32, id: u32) -> bool {
        loom_notifications_send(connection, id, 0, c"One".into(), c"".into(), c"app".into(), [].as_slice().into(), [].as_slice().into())
    }

    fn named(id: u32, names: &[&str]) -> Event {
        Event { names: Some(names.iter().map(|name| name.to_string()).collect()), ..Event::new(Kind::Capabilities, id) }
    }

    #[test]
    fn an_answer_brings_all_names_together_and_only_to_its_question() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let (service, calls) = server(&address);
        let (receive, events) = told();
        let connection = connect(bus::testing::client(&address), receive).unwrap();
        let event = || events.recv_timeout(bus::PATIENCE).unwrap();
        for id in [1, 2, 3] {
            assert!(loom_notifications_capabilities(connection, id));
        }
        let [first, second, third] = [(); 3].map(|()| next(&calls, "GetCapabilities"));
        service.reply(&second.header(), &vec!["actions", "body"]).unwrap();
        assert_eq!(event(), (connection, named(2, &["actions", "body"])));
        service.reply(&first.header(), &7u32).unwrap();
        assert_eq!(event(), (connection, Event::new(Kind::Capabilities, 1)));
        service.reply(&second.header(), &vec!["late"]).unwrap();
        service.reply(&third.header(), &Vec::<&str>::new()).unwrap();
        assert_eq!(event(), (connection, named(3, &[])));
        disconnect(daemon);
    }

    #[test]
    fn a_lost_connection_refuses_what_waits_and_then_a_handler_connects_again() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let (next_daemon, next_address) = bus::testing::daemon();
        let (_service, calls) = server(&address);
        let (next_service, next_calls) = server(&next_address);
        let (send, events) = mpsc::channel();
        let (again, reconnected) = mpsc::channel();
        let (receive, next_events) = told();
        let connection = connect(bus::testing::client(&address), Arc::new(move |connection, event: Event| {
            if event.kind == Kind::Lost {
                assert!(lock().is_none());
                assert!(!loom_notifications_capabilities(connection, 9));
                let newer = connect(bus::testing::client(&next_address), receive.clone()).unwrap();
                assert!(!loom_notifications_capabilities(connection, 9));
                assert!(loom_notifications_capabilities(newer, 1));
                again.send(newer).unwrap();
            }
            send.send((connection, event)).unwrap();
        }))
        .unwrap();
        assert!(show(connection, 5) && show(connection, 4));
        assert!(loom_notifications_inhibited(connection, 3));
        assert!(loom_notifications_capabilities(connection, 2));
        for member in ["Notify", "Notify", "Get", "GetCapabilities"] {
            next(&calls, member);
        }
        drop(daemon);
        let newer = reconnected.recv_timeout(bus::PATIENCE * 2).unwrap();
        let expected = [(Kind::Capabilities, 2), (Kind::Inhibited, 3), (Kind::Shown, 4), (Kind::Shown, 5), (Kind::Lost, 0)];
        for (kind, id) in expected {
            assert_eq!(events.recv_timeout(bus::PATIENCE), Ok((connection, Event::new(kind, id))));
        }
        assert_ne!(newer, connection);
        next_service.reply(&next(&next_calls, "GetCapabilities").header(), &vec!["actions"]).unwrap();
        assert_eq!(next_events.recv_timeout(bus::PATIENCE), Ok((newer, named(1, &["actions"]))));
        assert_eq!(loom_notifications_connect(unheard), newer);
        assert!(events.try_recv().is_err());
        disconnect(next_daemon);
    }

    extern "C" fn unheard(_: LoomNotificationEvent) {}

    #[test]
    fn only_the_current_connection_reaches_the_server() {
        let _one = ONE_BUS.lock().unwrap();
        let (first_daemon, address) = bus::testing::daemon();
        let old = connect(bus::testing::client(&address), ignored()).unwrap();
        disconnect(first_daemon);
        let refused = |connection| {
            loom_notifications_close(connection, 42);
            !loom_notifications_capabilities(connection, 1) && !loom_notifications_inhibited(connection, 2) && !show(connection, 3)
        };
        assert!(refused(old));
        let (daemon, address) = bus::testing::daemon();
        let (_service, calls) = server(&address);
        let connection = connect(bus::testing::client(&address), ignored()).unwrap();
        assert!(refused(old) && refused(0));
        loom_notifications_close(connection, 7);
        assert_eq!(next(&calls, "CloseNotification").body().deserialize::<u32>().unwrap(), 7);
        assert!(calls.try_recv().is_err());
        disconnect(daemon);
    }

    #[test]
    fn a_new_connection_waits_for_a_call_in_flight() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let client = bus::testing::client(&address);
        let (send, connected) = mpsc::channel();
        let in_flight = lock();
        thread::spawn(move || send.send(connect(client, ignored()).unwrap()));
        assert_eq!(connected.recv_timeout(std::time::Duration::from_millis(150)), Err(mpsc::RecvTimeoutError::Timeout));
        drop(in_flight);
        let connection = connected.recv_timeout(bus::PATIENCE).unwrap();
        assert!(loom_notifications_capabilities(connection, 1));
        disconnect(daemon);
    }

    #[test]
    fn a_handler_may_ask_again_inside_an_answer() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let (service, calls) = server(&address);
        let (send, events) = mpsc::channel();
        let connection = connect(bus::testing::client(&address), Arc::new(move |connection, event: Event| {
            if event.kind == Kind::Capabilities {
                assert_eq!(loom_notifications_connect(unheard), connection);
                assert!(loom_notifications_inhibited(connection, 20) && show(connection, 21));
                loom_notifications_close(connection, 7);
            }
            send.send(event).unwrap();
        }))
        .unwrap();
        let ask_again = || {
            service.reply(&next(&calls, "Get").header(), &Value::from(true)).unwrap();
            service.reply(&next(&calls, "Notify").header(), &11u32).unwrap();
            next(&calls, "CloseNotification");
            [(); 3].map(|()| events.recv_timeout(bus::PATIENCE).unwrap())
        };
        let answers = |id| {
            [named(id, &["body"]), Event { inhibited: Some(true), ..Event::new(Kind::Inhibited, 20) }, Event { shown: 11, ..Event::new(Kind::Shown, 21) }]
        };
        assert!(loom_notifications_capabilities(connection, 1));
        service.reply(&next(&calls, "GetCapabilities").header(), &vec!["body"]).unwrap();
        assert_eq!(ask_again(), answers(1));
        notifications(connection, |n| n.capabilities = Some(Capabilities::Recovered(vec!["body".into()])));
        assert!(loom_notifications_capabilities(connection, 2));
        assert_eq!(ask_again(), answers(2));
        disconnect(daemon);
    }

    #[test]
    fn an_unknown_answer_is_null_and_an_empty_one_is_not() {
        type Parts = (u32, bool, bool, bool, bool);
        static PARTS: Mutex<Vec<Parts>> = Mutex::new(Vec::new());
        extern "C" fn record(event: LoomNotificationEvent) {
            PARTS.lock().unwrap().push((event.id, event.known, event.inhibited, event.text.is_some(), !event.names.data.is_null()));
        }

        Event::new(Kind::Inhibited, 1).send(1, record);
        Event { inhibited: Some(false), ..Event::new(Kind::Inhibited, 2) }.send(1, record);
        Event { inhibited: Some(true), ..Event::new(Kind::Inhibited, 3) }.send(1, record);
        Event { names: Some(Vec::new()), ..Event::new(Kind::Capabilities, 4) }.send(1, record);
        Event { text: Some(String::new()), ..Event::new(Kind::Replied, 5) }.send(1, record);
        let expected = [(1, false, false, false, false), (2, true, false, false, false), (3, true, true, false, false), (4, false, false, false, true), (5, false, false, true, false)];
        assert_eq!(*PARTS.lock().unwrap(), expected);
    }

    #[test]
    fn a_frozen_bus_does_not_hold_the_notifications() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let client = bus::testing::client(&address);
        daemon.signal("-STOP");
        let (send, answer) = std::sync::mpsc::channel();
        let asking = client.clone();
        thread::spawn(move || send.send(connect(asking, ignored()).is_err()));
        assert_eq!(answer.recv_timeout(bus::PATIENCE * 2), Ok(true));
        daemon.signal("-CONT");
        connect(client, ignored()).unwrap();
        disconnect(daemon);
    }

    #[test]
    fn notifications_keep_their_actions_hints_and_replies() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let (service, calls) = server(&address);
        let (receive, events) = told();
        let connection = connect(bus::testing::client(&address), receive).unwrap();

        let actions = [
            LoomNotificationAction { key: c"default".into(), title: c"".into() },
            LoomNotificationAction { key: c"dismiss".into(), title: c"Да".into() },
        ];
        let hints = [
            LoomNotificationHint { name: c"category".into(), text: Some(c"im".into()), flag: false },
            LoomNotificationHint { name: c"suppress-sound".into(), text: None, flag: false },
            LoomNotificationHint { name: c"desktop-entry".into(), text: Some(c"old".into()), flag: false },
            LoomNotificationHint { name: c"placeholder".into(), text: Some(c"Текст".into()), flag: false },
            LoomNotificationHint { name: c"empty".into(), text: Some(c"".into()), flag: false },
        ];
        assert!(loom_notifications_send(
            connection, 11, 5, c"One".into(), c"Text".into(), c"telegram".into(), actions.as_slice().into(), hints.as_slice().into(),
        ));
        let ambiguous = [LoomNotificationHint { name: c"broken".into(), text: Some(c"Да".into()), flag: true }];
        assert!(!loom_notifications_send(
            connection, 12, 0, c"Broken".into(), c"".into(), c"bad".into(), actions.as_slice().into(), ambiguous.as_slice().into(),
        ));
        assert!(loom_notifications_send(
            connection, 13, 0, c"Two".into(), c"".into(), c"other".into(), [].as_slice().into(), [].as_slice().into(),
        ));

        let request = || {
            let message = calls.recv_timeout(bus::PATIENCE).unwrap();
            assert_eq!(message.header().member().unwrap(), "Notify");
            assert_eq!(message.header().path().unwrap().as_str(), PATH);
            assert_eq!(message.header().interface().unwrap(), SERVICE);
            message
        };
        type Body<'a> = (&'a str, u32, &'a str, &'a str, &'a str, Vec<&'a str>, HashMap<&'a str, Value<'a>>, i32);
        let first = request();
        let second = request();
        assert_eq!(first.body().deserialize::<Body>().unwrap(), (
            "Telegram", 5, "telegram", "One", "Text", vec!["default", "", "dismiss", "Да"],
            HashMap::from([
                ("category", "im".into()), ("suppress-sound", false.into()), ("desktop-entry", "telegram".into()),
                ("placeholder", "Текст".into()), ("empty", "".into()),
            ]), -1,
        ));
        assert_eq!(second.body().deserialize::<Body>().unwrap(), (
            "Telegram", 0, "telegram", "Two", "", vec![], HashMap::from([("desktop-entry", "other".into())]), -1,
        ));
        service.reply(&second.header(), &42u32).unwrap();
        service.reply(&first.header(), &5u32).unwrap();
        assert_eq!(events.recv_timeout(bus::PATIENCE), Ok((connection, Event { shown: 42, ..Event::new(Kind::Shown, 13) })));
        assert_eq!(events.recv_timeout(bus::PATIENCE), Ok((connection, Event { shown: 5, ..Event::new(Kind::Shown, 11) })));
        loom_notifications_close(connection, 42);
        let close = calls.recv_timeout(bus::PATIENCE).unwrap();
        assert_eq!(close.header().member().unwrap(), "CloseNotification");
        assert_eq!(close.body().deserialize::<u32>().unwrap(), 42);
        disconnect(daemon);
    }

    #[test]
    fn only_an_unplayable_file_uses_the_default_sound() {
        let file = |text| LoomNotificationHint { name: c"sound-file".into(), text: Some(text), flag: false };
        let playable = |path: &str| (path == "/path").then(|| "/copy".to_owned());
        let hints = notification_hints("app", &[file(c"/path".into())], playable).unwrap();
        assert_eq!(hints["sound-file"], Value::from("/copy"));
        assert!(!hints.contains_key("sound-name"));
        let hints = notification_hints("app", &[file(c"/other".into())], playable).unwrap();
        assert_eq!(hints["sound-name"], Value::from("message-new-instant"));
        assert!(!hints.contains_key("sound-file"));
    }

    #[test]
    fn empty_entry_falls_back_to_host_identity() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let (_service, calls) = server(&address);
        let connection = connect(bus::testing::client(&address), ignored()).unwrap();
        super::super::window::loom_host_identify(c"org.telegram.desktop".into());
        assert!(loom_notifications_send(
            connection, 1, 0, c"Title".into(), c"".into(), c"".into(), [].as_slice().into(), [].as_slice().into(),
        ));
        type Body<'a> = (&'a str, u32, &'a str, &'a str, &'a str, Vec<&'a str>, HashMap<&'a str, Value<'a>>, i32);
        let message = next(&calls, "Notify");
        let body = message.body();
        let (_, _, _, _, _, _, hints, _) = body.deserialize::<Body>().unwrap();
        assert_eq!(hints.get("desktop-entry"), Some(&Value::from("org.telegram.desktop")));
        disconnect(daemon);
    }

    fn message<B: serde::Serialize + zbus::zvariant::DynamicType>(member: &str, body: &B) -> Message {
        Message::signal(PATH, SERVICE, member).unwrap().build(body).unwrap()
    }

    fn parsed<B: serde::Serialize + zbus::zvariant::DynamicType>(member: &str, body: &B) -> Option<Signal> {
        signal(member, &message(member, body))
    }

    #[test]
    fn signals_carry_the_server_id() {
        assert_eq!(parsed("NotificationClosed", &(7u32, 2u32)), Some(Signal::Closed(7)));
        assert_eq!(parsed("ActivationToken", &(7u32, "host_TIME5")), Some(Signal::Token(7, "host_TIME5".into())));
        assert_eq!(parsed("ActionInvoked", &(7u32, "default")), Some(Signal::Invoked(7, "default".into())));
        assert_eq!(parsed("NotificationReplied", &(7u32, "да")), Some(Signal::Replied(7, "да".into())));
    }

    #[test]
    fn malformed_signals_are_dropped() {
        assert_eq!(parsed("ActionInvoked", &("7", "default")), None);
        assert_eq!(parsed("NotificationClosed", &(7u32,)), None);
        assert_eq!(parsed("Unknown", &(7u32, 2u32)), None);
        assert_eq!(parsed("NotificationReplied", &(7u32, "a".repeat(TEXT_LIMIT + 1))), None);
    }

    #[test]
    fn inhibited_is_a_flag_or_unknown() {
        for (value, expected) in [(Value::from(true), Some(true)), (Value::from(false), Some(false)), (Value::from("true"), None)] {
            assert_eq!(inhibited(&message("A", &value)), expected);
        }
        assert_eq!(inhibited(&message("A", &true)), None);
    }

    #[test]
    fn capabilities_are_bounded() {
        assert_eq!(capabilities(&message("A", &vec!["body", "actions"])), Some(vec!["body".into(), "actions".into()]));
        assert_eq!(capabilities(&message("A", &vec!["body"; COUNT_LIMIT + 1])), None);
        assert_eq!(capabilities(&message("A", &7u32)), None);
    }

    #[test]
    fn only_the_service_and_bus_errors_are_genuine() {
        for kind in [Type::MethodReturn, Type::Error, Type::Signal] {
            assert!(is_genuine(kind, ":1.7", ":1.7"));
            assert!(!is_genuine(kind, ":1.99", ":1.7"));
            assert!(!is_genuine(kind, "", ""));
            assert_eq!(is_genuine(kind, BUS, ":1.7"), kind == Type::Error);
            assert_eq!(is_genuine(kind, BUS, ""), kind == Type::Error);
        }
    }

    fn owner_message(sender: &str, path: &str, interface: &str, member: &str, name: &str, old: &str, new: &str) -> Message {
        Message::signal(path, interface, member).unwrap().sender(sender).unwrap().build(&(name, old, new)).unwrap()
    }

    fn active_alerts() -> Alerts {
        let mut alerts = Alerts::default();
        alerts.show(7);
        alerts.offer(7, "tok".into());
        alerts
    }

    #[test]
    fn owner_change_requires_bus_sender_and_path() {
        let valid = owner_message(BUS, "/org/freedesktop/DBus", BUS, "NameOwnerChanged", SERVICE, ":1.5", ":1.6");
        assert_eq!(bus::owner_change(&valid, SERVICE), Some((":1.5".into(), ":1.6".into())));
        let wrong_path = owner_message(BUS, PATH, BUS, "NameOwnerChanged", SERVICE, ":1.5", ":1.6");
        assert_eq!(bus::owner_change(&wrong_path, SERVICE), None);
        let wrong_sender = owner_message(":1.5", "/org/freedesktop/DBus", BUS, "NameOwnerChanged", SERVICE, ":1.5", ":1.6");
        assert_eq!(bus::owner_change(&wrong_sender, SERVICE), None);
        let wrong_interface = owner_message(BUS, "/org/freedesktop/DBus", SERVICE, "NameOwnerChanged", SERVICE, ":1.5", ":1.6");
        assert_eq!(bus::owner_change(&wrong_interface, SERVICE), None);
        let wrong_member = owner_message(BUS, "/org/freedesktop/DBus", BUS, "Other", SERVICE, ":1.5", ":1.6");
        assert_eq!(bus::owner_change(&wrong_member, SERVICE), None);
        let wrong_service = owner_message(BUS, "/org/freedesktop/DBus", BUS, "NameOwnerChanged", "org.example.Other", ":1.5", ":1.6");
        assert_eq!(bus::owner_change(&wrong_service, SERVICE), None);
    }

    #[test]
    fn stale_owner_changes_are_ignored() {
        for (old, new) in [(":1.4", ""), (":1.4", ":1.6"), (":1.4", ":1.5"), ("", ":1.4"), ("", ":1.5")] {
            let mut owner = ":1.5".to_owned();
            let mut alerts = active_alerts();
            let mut capabilities = Some(Capabilities::Asked(42));
            assert_eq!(owner_changed(&mut owner, &mut alerts, &mut capabilities, old, new), None);
            assert_eq!(owner, ":1.5");
            assert!(matches!(capabilities, Some(Capabilities::Asked(42))));
            assert_eq!(alerts.invoke(7).as_deref(), Some("tok"));
            alerts.offer(7, "tok2".into());
            assert_eq!(alerts.invoke(7).as_deref(), Some("tok2"));
        }
    }

    #[test]
    fn duplicate_owner_changes_are_ignored() {
        let mut owner = ":1.5".to_owned();
        let mut alerts = active_alerts();
        let mut capabilities = Some(Capabilities::Asked(42));
        assert_eq!(owner_changed(&mut owner, &mut alerts, &mut capabilities, ":1.5", ":1.5"), None);
        assert_eq!(owner, ":1.5");
        assert!(matches!(capabilities, Some(Capabilities::Asked(42))));
        assert_eq!(alerts.invoke(7).as_deref(), Some("tok"));

        let mut empty = String::new();
        let mut empty_alerts = active_alerts();
        let mut empty_capabilities = Some(Capabilities::Asked(7));
        assert_eq!(owner_changed(&mut empty, &mut empty_alerts, &mut empty_capabilities, "", ""), None);
        assert_eq!(empty, "");
        assert!(matches!(empty_capabilities, Some(Capabilities::Asked(7))));
        assert_eq!(empty_alerts.invoke(7).as_deref(), Some("tok"));
    }

    #[test]
    fn genuine_acquire_updates_owner_and_preserves_capabilities() {
        let mut owner = String::new();
        let mut alerts = active_alerts();
        let mut capabilities = Some(Capabilities::Asked(42));
        assert_eq!(owner_changed(&mut owner, &mut alerts, &mut capabilities, "", ":1.5"), Some(false));
        assert_eq!(owner, ":1.5");
        assert!(matches!(capabilities, Some(Capabilities::Asked(42))));
        assert_eq!(alerts.invoke(7), None);
        alerts.offer(7, "late".into());
        assert_eq!(alerts.invoke(7), None);
    }

    #[test]
    fn genuine_loss_clears_owner_alerts_and_capabilities() {
        let mut owner = ":1.5".to_owned();
        let mut alerts = active_alerts();
        let mut capabilities = Some(Capabilities::Asked(42));
        assert_eq!(owner_changed(&mut owner, &mut alerts, &mut capabilities, ":1.5", ""), Some(true));
        assert_eq!(owner, "");
        assert!(capabilities.is_none());
        assert_eq!(alerts.invoke(7), None);
        alerts.offer(7, "late".into());
        assert_eq!(alerts.invoke(7), None);
    }

    #[test]
    fn genuine_replacement_updates_owner_and_resets_alerts_and_capabilities() {
        let mut owner = ":1.5".to_owned();
        let mut alerts = active_alerts();
        let mut capabilities = Some(Capabilities::Asked(42));
        assert_eq!(owner_changed(&mut owner, &mut alerts, &mut capabilities, ":1.5", ":1.6"), Some(true));
        assert_eq!(owner, ":1.6");
        assert!(capabilities.is_none());
        assert_eq!(alerts.invoke(7), None);
        alerts.offer(7, "late".into());
        assert_eq!(alerts.invoke(7), None);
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
    fn start_installs_slot_before_listener_runs_and_clears_on_exit() {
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
                SLOT.lock().unwrap().take();
                done_tx.send(installed).unwrap();
            },
        );
        assert!(result.is_ok());
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(5)), Ok(true));
        assert!(SLOT.lock().unwrap().is_none());
    }

    #[test]
    fn pending_replies_fail_on_bus_disconnect_and_subsequent_calls_return_false() {
        let _one = ONE_BUS.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let (_service, calls) = server(&address);
        let (receive, events) = told();
        let connection = connect(bus::testing::client(&address), receive).unwrap();

        assert!(loom_notifications_capabilities(connection, 10));
        assert!(loom_notifications_inhibited(connection, 11));
        assert!(show(connection, 12));
        for member in ["GetCapabilities", "Get", "Notify"] {
            next(&calls, member);
        }

        drop(daemon);
        let expected = [(Kind::Capabilities, 10), (Kind::Inhibited, 11), (Kind::Shown, 12), (Kind::Lost, 0)];
        for (kind, id) in expected {
            assert_eq!(events.recv_timeout(bus::PATIENCE * 2), Ok((connection, Event::new(kind, id))));
        }
        assert!(lock().is_none());
        assert!(!loom_notifications_capabilities(connection, 13));
        assert!(!loom_notifications_inhibited(connection, 14));
        assert!(!show(connection, 15));
        assert!(events.try_recv().is_err());
    }
}
