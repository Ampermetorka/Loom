use super::{ACTIVE, DISPLAYS_ASLEEP, Event, LOCKED, NOTIFICATION_LOST, SLEEPING};
use gpui::App;
use loom_win32_shell::session::{Event as Change, SessionWatch};
use safer_ffi::prelude::*;
use std::{
    collections::BTreeMap,
    sync::{
        LazyLock,
        mpsc::{Sender, channel},
    },
    thread,
};

enum Order {
    Observe(u64, Event),
    Stop(u64),
    Heard(u64, Change),
    Sleep(bool),
}

struct Watchers<Watch> {
    watching: BTreeMap<u64, Event>,
    watch: Option<(u64, Watch)>,
    last: u64,
}

static ORDERS: LazyLock<Sender<Order>> = LazyLock::new(|| {
    let (send, orders) = channel();
    let follow = move || {
        let mut watchers = Watchers { watching: BTreeMap::new(), watch: None, last: 0 };
        for order in orders {
            watchers.follow(order, start);
        }
    };
    _ = thread::Builder::new().name("loom-session-events".into()).spawn(follow);
    send
});

fn order(order: Order) {
    _ = ORDERS.send(order);
}

fn start(number: u64) -> Option<SessionWatch> {
    let watch = SessionWatch::start(move |change| order(Order::Heard(number, change)));
    if watch.is_none() {
        order(Order::Heard(number, Change::Lost));
    }
    watch
}

fn signal(change: Change) -> Option<(u32, bool)> {
    match change {
        Change::Session(1 | 3) => Some((ACTIVE, true)),
        Change::Session(2 | 4) => Some((ACTIVE, false)),
        Change::Session(7) => Some((LOCKED, true)),
        Change::Session(8) => Some((LOCKED, false)),
        Change::Display(0) => Some((DISPLAYS_ASLEEP, true)),
        Change::Display(1 | 2) => Some((DISPLAYS_ASLEEP, false)),
        Change::Lost => Some((NOTIFICATION_LOST, false)),
        Change::Session(_) | Change::Display(_) => None,
    }
}

impl<Watch> Watchers<Watch> {
    fn follow(&mut self, order: Order, start: impl FnOnce(u64) -> Watch) {
        match order {
            Order::Observe(id, event) => {
                self.watching.insert(id, event);
                if self.watch.is_none() {
                    self.last += 1;
                    self.watch = Some((self.last, start(self.last)));
                }
            }
            Order::Stop(id) => {
                self.watching.remove(&id);
                if self.watching.is_empty() {
                    self.watch = None;
                }
            }
            Order::Heard(number, change) => {
                if let Some(signal) = signal(change).filter(|_| self.watch.as_ref().is_some_and(|(current, _)| *current == number)) {
                    self.tell(signal);
                }
            }
            Order::Sleep(asleep) => self.tell((SLEEPING, asleep)),
        }
    }

    fn tell(&self, (signal, on): (u32, bool)) {
        for (&id, event) in &self.watching {
            event(signal, id, on.into(), 0);
        }
    }
}

pub fn watch_sleep(cx: &mut App) {
    cx.on_system_sleep(|_| order(Order::Sleep(true))).detach();
    cx.on_system_wake(|_| order(Order::Sleep(false))).detach();
}

#[ffi_export]
pub fn loom_session_observe(id: u64, event: extern "C" fn(u32, u64, i32, u64)) {
    order(Order::Observe(id, event));
}

#[ffi_export]
pub fn loom_session_stop(id: u64) {
    order(Order::Stop(id));
}

#[ffi_export]
pub fn loom_session_allow_sleep(_delay: u64) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    thread_local! {
        static HEARD: RefCell<Vec<(u64, u32, bool)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn hear(signal: u32, id: u64, on: i32, _: u64) {
        HEARD.with_borrow_mut(|heard| heard.push((id, signal, on == 1)));
    }

    struct Watch(u64, Rc<RefCell<Vec<String>>>);

    impl Drop for Watch {
        fn drop(&mut self) {
            self.1.borrow_mut().push(format!("stop {}", self.0));
        }
    }

    fn follow(orders: Vec<Order>) -> (Vec<String>, Vec<(u64, u32, bool)>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut watchers = Watchers { watching: BTreeMap::new(), watch: None, last: 0 };
        for order in orders {
            watchers.follow(order, |number| {
                calls.borrow_mut().push(format!("start {number}"));
                Watch(number, calls.clone())
            });
        }
        let made = calls.borrow().clone();
        (made, HEARD.take())
    }

    #[test]
    fn windows_codes_become_the_signals_that_linux_has_too() {
        let session = |code| signal(Change::Session(code));
        assert_eq!([1, 2, 3, 4].map(session), [true, false, true, false].map(|on| Some((ACTIVE, on))));
        assert_eq!([7, 8].map(session), [true, false].map(|on| Some((LOCKED, on))));
        assert_eq!([0, 5, 6, 9].map(session), [None; 4]);
        assert_eq!([0, 1, 2, 3].map(|state| signal(Change::Display(state))), [Some((DISPLAYS_ASLEEP, true)), Some((DISPLAYS_ASLEEP, false)), Some((DISPLAYS_ASLEEP, false)), None]);
        assert_eq!(signal(Change::Lost), Some((NOTIFICATION_LOST, false)));
    }

    #[test]
    fn observers_share_one_watch_and_get_nothing_from_an_earlier_one() {
        let lock = |number, locked: bool| Order::Heard(number, Change::Session(if locked { 7 } else { 8 }));
        let (calls, heard) = follow(vec![
            Order::Observe(1, hear),
            Order::Observe(2, hear),
            lock(1, true),
            Order::Stop(1),
            lock(1, false),
            Order::Stop(2),
            lock(1, true),
            Order::Observe(3, hear),
            lock(1, true),
            lock(2, false),
            Order::Stop(3),
            lock(2, true),
        ]);
        assert_eq!(calls, ["start 1", "stop 1", "start 2", "stop 2"]);
        assert_eq!(heard, [(1, LOCKED, true), (2, LOCKED, true), (2, LOCKED, false), (3, LOCKED, false)]);
    }

    #[test]
    fn sleep_keeps_its_place_between_the_other_signals() {
        let (_, heard) = follow(vec![
            Order::Sleep(true),
            Order::Observe(1, hear),
            Order::Heard(1, Change::Lost),
            Order::Sleep(true),
            Order::Heard(1, Change::Display(1)),
            Order::Sleep(false),
            Order::Stop(1),
            Order::Sleep(true),
        ]);
        assert_eq!(heard, [(1, NOTIFICATION_LOST, false), (1, SLEEPING, true), (1, DISPLAYS_ASLEEP, false), (1, SLEEPING, false)]);
    }
}
