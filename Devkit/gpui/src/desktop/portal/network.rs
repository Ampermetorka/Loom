use super::events::{Event, LoomPortalEventKind as Kind, LoomPortalNetwork, tell};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};
use zbus::{message::Message, zvariant::Value};

pub const INTERFACE: &str = "org.freedesktop.portal.NetworkMonitor";
const BODY_LIMIT: usize = 4 << 10;
const LOCAL_ONLY: u32 = 1;
const PAUSES: [Duration; 6] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
    Duration::from_millis(1600),
    Duration::from_millis(3200),
];

struct Watches {
    asked: u64,
    round: u64,
    latest: BTreeMap<u32, u64>,
}

impl Watches {
    const fn new() -> Self {
        Self { asked: 0, round: 0, latest: BTreeMap::new() }
    }

    fn watch(&mut self, id: u32) -> u64 {
        self.asked += 1;
        self.latest.insert(id, self.asked);
        self.asked
    }

    fn stop(&mut self, id: u32) {
        self.latest.remove(&id);
    }

    fn change(&mut self) -> Option<u64> {
        if self.latest.is_empty() {
            return None;
        }
        self.round += 1;
        Some(self.round)
    }

    fn ask_all(&mut self, round: u64) -> Option<u64> {
        if round != self.round || self.latest.is_empty() {
            return None;
        }
        self.asked += 1;
        self.latest.values_mut().for_each(|latest| *latest = self.asked);
        Some(self.asked)
    }

    fn answered(&self, asked: u64) -> Vec<u32> {
        self.latest.iter().filter(|(_, latest)| **latest == asked).map(|(id, _)| *id).collect()
    }
}

static WATCHES: Mutex<Watches> = Mutex::new(Watches::new());
static TELLING: Mutex<()> = Mutex::new(());

fn watches() -> MutexGuard<'static, Watches> {
    WATCHES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn watch(id: u32) {
    let asked = watches().watch(id);
    look(asked);
}

pub fn stop(id: u32) {
    watches().stop(id);
}

pub fn changed() {
    let Some(round) = watches().change() else { return };
    let _ = thread::Builder::new().name("loom-network".into()).spawn(move || follow(&WATCHES, round, look, thread::sleep));
}

fn follow(watches: &Mutex<Watches>, round: u64, mut read: impl FnMut(u64), mut wait: impl FnMut(Duration)) {
    let mut pauses = PAUSES.into_iter();
    loop {
        let Some(asked) = watches.lock().unwrap_or_else(PoisonError::into_inner).ask_all(round) else { return };
        read(asked);
        let Some(pause) = pauses.next() else { return };
        wait(pause);
    }
}

fn look(asked: u64) {
    let answer = move |status| {
        let _telling = TELLING.lock().unwrap_or_else(PoisonError::into_inner);
        let watching = watches().answered(asked);
        watching.into_iter().for_each(|id| tell(event(id, status)));
    };
    let Some(connection) = super::portal(|p| p.connection.inner().clone()) else { return answer(None) };
    let executor = connection.executor().clone();
    executor.spawn(async move { answer(status(connection).await) }, "loom network status").detach();
}

fn event(id: u32, status: Option<(bool, bool, u32)>) -> Event {
    let network = status.map(|(available, metered, connectivity)| LoomPortalNetwork { connected: available && connectivity != LOCAL_ONLY, metered });
    let code = if network.is_some() { 0 } else { u32::MAX };
    Event { id, code, network: network.unwrap_or_default(), ..Event::new(Kind::NetworkChanged) }
}

#[cfg(test)]
pub fn reset_for_test() {
    *watches() = Watches::new();
}

async fn status(connection: zbus::Connection) -> Option<(bool, bool, u32)> {
    let message = connection
        .call_method(
            Some(super::SERVICE),
            super::PATH,
            Some(INTERFACE),
            "GetStatus",
            &(),
        )
        .await
        .ok()?;
    super::genuine(&message).then(|| read(&message)).flatten()
}

fn read(message: &Message) -> Option<(bool, bool, u32)> {
    let body = message.body();
    if body.data().len() > BODY_LIMIT {
        return None;
    }
    let fields: HashMap<&str, Value> = body.deserialize().ok()?;
    let Value::Bool(available) = fields.get("available")? else {
        return None;
    };
    let Value::Bool(metered) = fields.get("metered")? else {
        return None;
    };
    let Value::U32(connectivity @ 1..=4) = fields.get("connectivity")? else {
        return None;
    };
    Some((*available, *metered, *connectivity))
}

#[cfg(test)]
mod tests {
    use super::{BODY_LIMIT, INTERFACE, read};
    use std::collections::HashMap;
    use zbus::{message::Message, zvariant::Value};

    fn status(values: &[(&str, Value<'_>)]) -> Option<(bool, bool, u32)> {
        let fields: HashMap<_, _> = values.iter().map(|(key, value)| (*key, value)).collect();
        let request = Message::method_call(super::super::PATH, "GetStatus")
            .ok()?
            .interface(INTERFACE)
            .ok()?
            .build(&())
            .ok()?;
        let reply = Message::method_return(&request.header())
            .ok()?
            .build(&fields)
            .ok()?;
        read(&reply)
    }

    #[test]
    fn status_preserves_availability_cost_and_connectivity() {
        for connectivity in 1..=4u32 {
            let fields = [
                ("available", Value::Bool(connectivity != 1)),
                ("metered", Value::Bool(true)),
                ("connectivity", Value::U32(connectivity)),
                ("extension", Value::U32(0)),
            ];
            assert_eq!(
                status(&fields),
                Some((connectivity != 1, true, connectivity))
            );
        }
    }

    use super::{Kind, Mutex, PAUSES, Watches, event, follow};
    use std::cell::RefCell;

    fn told(status: Option<(bool, bool, u32)>) -> Option<(bool, bool)> {
        let event = event(7, status);
        assert_eq!((event.id, event.kind), (7, Kind::NetworkChanged));
        (event.code == 0).then_some((event.network.connected, event.network.metered))
    }

    fn rounds(watches: &Mutex<Watches>, round: u64, mut between: impl FnMut(usize)) -> (Vec<u64>, Vec<u128>) {
        let (asked, waits) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        follow(watches, round, |read| asked.borrow_mut().push(read), |pause| {
            waits.borrow_mut().push(pause.as_millis());
            between(waits.borrow().len());
        });
        (asked.into_inner(), waits.into_inner())
    }

    #[test]
    fn statuses_map_to_paths() {
        for (status, path) in [
            ((true, false, 4), (true, false)),
            ((true, true, 4), (true, true)),
            ((true, false, 3), (true, false)),
            ((true, true, 2), (true, true)),
            ((true, false, 1), (false, false)),
            ((false, true, 4), (false, true)),
        ] {
            assert_eq!(told(Some(status)), Some(path), "{status:?}");
        }
    }

    #[test]
    fn a_change_asks_again_and_a_late_answer_is_ignored() {
        let mut watches = Watches::new();
        let first = watches.watch(1);
        let round = watches.change().unwrap();
        let second = watches.ask_all(round).unwrap();
        assert_eq!(watches.answered(second), [1]);
        assert!(watches.answered(first).is_empty());
    }

    #[test]
    fn a_missing_portal_leaves_the_connection_unknown() {
        assert_eq!(told(None), None);
        assert_eq!(event(7, None).code, u32::MAX);
    }

    #[test]
    fn another_address_is_another_network() {
        let mut watches = Watches::new();
        watches.watch(1);
        for _ in 0..3 {
            let round = watches.change().unwrap();
            let asked = watches.ask_all(round).unwrap();
            assert_eq!(watches.answered(asked), [1]);
        }
    }

    #[test]
    fn cancelling_stops_listening() {
        let mut watches = Watches::new();
        let (first, second) = (watches.watch(1), watches.watch(2));
        watches.stop(1);
        assert!(watches.answered(first).is_empty());
        assert_eq!(watches.answered(second), [2]);
    }

    #[test]
    fn a_stale_answer_after_the_last_signal_is_corrected() {
        let watches = Mutex::new(Watches::new());
        watches.lock().unwrap().watch(1);
        let round = watches.lock().unwrap().change().unwrap();
        let (asked, waits) = rounds(&watches, round, |_| {});
        assert_eq!(asked.len(), PAUSES.len() + 1);
        assert!(asked.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(waits, [100, 200, 400, 800, 1600, 3200]);
        assert_eq!(watches.lock().unwrap().answered(*asked.last().unwrap()), [1]);
    }

    #[test]
    fn a_newer_signal_replaces_the_questions_of_the_earlier_one() {
        let watches = Mutex::new(Watches::new());
        watches.lock().unwrap().watch(1);
        let earlier = watches.lock().unwrap().change().unwrap();
        let (asked, waits) = rounds(&watches, earlier, |wait| {
            if wait == 2 {
                watches.lock().unwrap().change();
            }
        });
        assert_eq!((asked.len(), waits), (2, vec![100, 200]));
        assert!(rounds(&watches, earlier, |_| {}).0.is_empty());
    }

    #[test]
    fn nothing_is_asked_after_cancelling() {
        let watches = Mutex::new(Watches::new());
        watches.lock().unwrap().watch(1);
        let round = watches.lock().unwrap().change().unwrap();
        let (asked, waits) = rounds(&watches, round, |_| watches.lock().unwrap().stop(1));
        assert_eq!((asked.len(), waits), (1, vec![100]));
        assert_eq!(watches.lock().unwrap().change(), None);
    }

    #[test]
    fn the_start_asks_once() {
        let mut watches = Watches::new();
        assert_eq!(watches.change(), None);
        let asked = watches.watch(1);
        assert_eq!((asked, watches.answered(asked)), (1, vec![1]));
    }

    #[test]
    fn partial_or_invalid_status_is_unknown() {
        let mut fields = [
            ("available", Value::Bool(true)),
            ("metered", Value::Bool(false)),
            ("connectivity", Value::U32(4)),
            ("extension", Value::from("a".repeat(BODY_LIMIT))),
        ];
        assert_eq!(status(&fields[..3]), Some((true, false, 4)));
        assert_eq!(status(&fields), None);
        assert_eq!(status(&fields[..2]), None);
        assert_eq!(status(&fields[1..3]), None);
        for invalid in [Value::U32(0), Value::U32(5), Value::I32(1)] {
            fields[2].1 = invalid;
            assert_eq!(status(&fields[..3]), None);
        }
        fields[2].1 = Value::U32(4);
        fields[1].1 = Value::U32(0);
        assert_eq!(status(&fields[..3]), None);
    }
}

#[cfg(test)]
mod session_tests {
    use super::super::{Event, Kind, PATH, SERVICE, bus, connect, listen, loom_portal_cancel, loom_portal_network, portal};
    use futures::channel::oneshot;
    use std::{
        collections::HashMap,
        env,
        process::Command,
        sync::{Arc, Mutex, OnceLock, mpsc},
        time::Duration,
    };
    use zbus::{
        blocking::{Connection, connection::Builder},
        fdo,
        zvariant::OwnedValue,
    };

    type Status = (bool, bool, u32);
    type Reading = (bool, bool);

    #[derive(Clone)]
    struct Monitor {
        state: Arc<Mutex<Option<Status>>>,
        delay: Arc<Mutex<Option<oneshot::Receiver<()>>>>,
    }

    #[zbus::interface(name = "org.freedesktop.portal.NetworkMonitor")]
    impl Monitor {
        async fn get_status(&self) -> fdo::Result<HashMap<String, OwnedValue>> {
            let delay = self.delay.lock().unwrap().take();
            if let Some(resume) = delay {
                record(Received::Started);
                resume.await.expect("resume the delayed response");
            }
            let Some((available, metered, connectivity)) = *self.state.lock().unwrap() else {
                return Err(fdo::Error::Failed("No status".into()));
            };
            Ok(HashMap::from([
                ("available".into(), available.into()),
                ("metered".into(), metered.into()),
                ("connectivity".into(), connectivity.into()),
            ]))
        }
    }

    #[derive(Debug, PartialEq)]
    enum Received {
        Started,
        Reply(u32, Option<Reading>),
    }

    static EVENTS: OnceLock<mpsc::Sender<Received>> = OnceLock::new();

    fn record(message: Received) {
        if let Some(tx) = EVENTS.get() {
            let _ = tx.send(message);
        }
    }

    fn told(event: Event) {
        let network = event.network;
        if event.kind == Kind::NetworkChanged {
            record(Received::Reply(event.id, (event.code == 0).then_some((network.connected, network.metered))));
        }
    }

    fn start() {
        listen(Arc::new(told));
        connect(bus::session().unwrap()).unwrap();
    }

    struct Session {
        service: Connection,
        monitor: Monitor,
        rx: mpsc::Receiver<Received>,
    }

    fn private_session(test: &str) -> Option<Session> {
        let address = env::var_os("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        let Some(parent) = env::var_os("LOOM_NETWORK_PARENT_BUS") else {
            let (_, module) = module_path!().split_once("::").unwrap();
            let status = Command::new("dbus-run-session")
                .arg("--")
                .arg(env::current_exe().unwrap())
                .args(["--ignored", "--exact"])
                .arg(format!("{module}::{test}"))
                .env("LOOM_NETWORK_PARENT_BUS", address)
                .env_remove("DBUS_SESSION_BUS_ADDRESS")
                .status()
                .unwrap();
            assert!(status.success());
            return None;
        };
        assert!(!address.is_empty() && address != parent);
        let monitor = Monitor {
            state: Arc::new(Mutex::new(Some((true, false, 4)))),
            delay: Arc::new(Mutex::new(None)),
        };
        let service = Builder::session()
            .unwrap()
            .name(SERVICE)
            .unwrap()
            .serve_at(PATH, monitor.clone())
            .unwrap()
            .build()
            .unwrap();
        let (tx, rx) = mpsc::channel();
        EVENTS.set(tx).unwrap();
        Some(Session {
            service,
            monitor,
            rx,
        })
    }

    fn hear(rx: &mpsc::Receiver<Received>, wanted: Received) {
        while rx.recv_timeout(Duration::from_secs(5)).expect("the awaited reading") != wanted {}
    }

    fn silent(rx: &mpsc::Receiver<Received>) {
        while rx.recv_timeout(Duration::from_secs(7)).is_ok() {}
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
    }

    #[test]
    #[ignore = "requires dbus-run-session"]
    fn network_monitor_round_trip() {
        let Some(Session {
            service,
            monitor: Monitor { state, .. },
            rx,
        }) = private_session("network_monitor_round_trip")
        else {
            return;
        };
        let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let changed = |body: bool| {
            let interface = super::INTERFACE;
            if body {
                service.emit_signal(None::<&str>, PATH, interface, "changed", &true).unwrap();
            } else {
                service.emit_signal(None::<&str>, PATH, interface, "changed", &()).unwrap();
            }
        };
        listen(Arc::new(told));
        loom_portal_network(16);
        assert_eq!(next(), Received::Reply(16, None));
        loom_portal_cancel(16);
        start();
        loom_portal_network(23);
        assert_eq!(next(), Received::Reply(23, Some((true, false))));

        changed(true);
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());

        *state.lock().unwrap() = Some((true, true, 3));
        changed(false);
        hear(&rx, Received::Reply(23, Some((true, true))));

        *state.lock().unwrap() = None;
        changed(false);
        hear(&rx, Received::Reply(23, None));

        *state.lock().unwrap() = Some((false, false, 1));
        assert!(service.release_name(SERVICE).unwrap());
        service.request_name(SERVICE).unwrap();
        hear(&rx, Received::Reply(23, Some((false, false))));

        loom_portal_cancel(23);
        silent(&rx);
        changed(false);
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
    }

    #[test]
    #[ignore = "requires dbus-run-session"]
    fn network_rejects_replies_from_an_earlier_owner() {
        let Some(Session {
            service,
            monitor,
            rx,
        }) = private_session("network_rejects_replies_from_an_earlier_owner")
        else {
            return;
        };
        let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        start();
        let (resume, wait) = oneshot::channel();
        *monitor.delay.lock().unwrap() = Some(wait);
        loom_portal_network(1);
        assert_eq!(next(), Received::Started);
        assert!(service.release_name(SERVICE).unwrap());
        hear(&rx, Received::Reply(1, None));
        service.request_name(SERVICE).unwrap();
        hear(&rx, Received::Reply(1, Some((true, false))));
        *monitor.state.lock().unwrap() = None;
        resume.send(()).unwrap();
        while let Ok(received) = rx.recv_timeout(Duration::from_secs(7)) {
            assert_ne!(received, Received::Reply(1, Some((false, false))));
        }
    }
}
