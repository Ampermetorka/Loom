use super::{CLOCK, Changed, Session, Signal};
use gpui::App;
use loom_win32_shell::session::{Event as Change, SessionWatch};
use safer_ffi::prelude::*;
use std::{
    sync::{
        LazyLock,
        mpsc::{Sender, channel},
    },
    thread,
};

enum Order {
    Observe(Changed),
    Heard(Change),
    Sleep(bool),
}

struct Watcher<Watch> {
    session: Session,
    changed: Option<Changed>,
    watch: Option<Watch>,
}

static ORDERS: LazyLock<Sender<Order>> = LazyLock::new(|| {
    let (send, orders) = channel();
    let follow = move || {
        let mut watcher = Watcher { session: Session::default(), changed: None, watch: None };
        for order in orders {
            watcher.follow(order, start);
        }
    };
    _ = thread::Builder::new().name("loom-session-events".into()).spawn(follow);
    send
});

fn order(order: Order) {
    _ = ORDERS.send(order);
}

fn start() -> Option<SessionWatch> {
    let watch = SessionWatch::start(|change| order(Order::Heard(change)));
    if watch.is_none() {
        order(Order::Heard(Change::Lost));
    }
    watch
}

fn signals(change: Change) -> &'static [Signal] {
    match change {
        Change::Session(1 | 3) => &[Signal::Active(true)],
        Change::Session(2 | 4) => &[Signal::Active(false)],
        Change::Session(7) => &[Signal::Locked(true)],
        Change::Session(8) => &[Signal::Locked(false)],
        Change::Display(0) => &[Signal::DisplaysAsleep(true)],
        Change::Display(1 | 2) => &[Signal::DisplaysAsleep(false)],
        Change::Lost => &[Signal::LoginLost, Signal::DisplaysAsleep(false)],
        Change::Session(_) | Change::Display(_) => &[],
    }
}

impl<Watch> Watcher<Watch> {
    fn follow(&mut self, order: Order, start: impl FnOnce() -> Watch) {
        match order {
            Order::Observe(changed) => {
                self.changed = Some(changed);
                self.watch.get_or_insert_with(start);
            }
            Order::Heard(change) => signals(change).iter().for_each(|signal| self.hear(*signal, 0)),
            Order::Sleep(asleep) => self.hear(Signal::Sleeping(asleep), if asleep { 0 } else { CLOCK }),
        }
    }

    fn hear(&mut self, signal: Signal, always: u32) {
        let Some(changed) = self.changed else { return };
        let events = self.session.follow(signal);
        if events.is_some() || always != 0 {
            changed(events.unwrap_or(0) | always, self.session.lock(), 0);
        }
    }
}

pub fn watch_sleep(cx: &mut App) {
    cx.on_system_sleep(|_| order(Order::Sleep(true))).detach();
    cx.on_system_wake(|_| order(Order::Sleep(false))).detach();
}

#[ffi_export]
pub fn loom_session_observe(changed: extern "C" fn(u32, i32, u64)) {
    order(Order::Observe(changed));
}

#[cfg(test)]
mod tests {
    use super::{
        super::{DID_WAKE, DISPLAYS_SLEEP, DISPLAYS_WAKE, LEAVE, LOCK, RETURN, UNKNOWN, UNLOCK, WILL_SLEEP},
        *,
    };
    use std::cell::RefCell;

    thread_local! {
        static HEARD: RefCell<Vec<(u32, i32)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn hear(events: u32, lock: i32, _: u64) {
        HEARD.with_borrow_mut(|heard| heard.push((events, lock)));
    }

    fn follow(orders: Vec<Order>) -> (u32, Vec<(u32, i32)>) {
        let mut started = 0;
        let mut watcher = Watcher { session: Session::default(), changed: None, watch: None };
        for order in orders {
            watcher.follow(order, || started += 1);
        }
        (started, HEARD.take())
    }

    #[test]
    fn windows_codes_become_the_signals_that_linux_has_too() {
        let session = |code| signals(Change::Session(code));
        assert_eq!([1, 2, 3, 4].map(session), [true, false, true, false].map(|on| [Signal::Active(on)]));
        assert_eq!([7, 8].map(session), [[Signal::Locked(true)], [Signal::Locked(false)]]);
        assert_eq!([0, 5, 6, 9].map(session), [[]; 4]);
        let display = |state| signals(Change::Display(state));
        assert_eq!([0, 1, 2].map(display), [true, false, false].map(|on| [Signal::DisplaysAsleep(on)]));
        assert_eq!(display(3), []);
    }

    #[test]
    fn lost_notices_end_the_sleep_but_not_the_lock() {
        let locked = |on| Order::Heard(Change::Session(if on { 7 } else { 8 }));
        let (_, heard) = follow(vec![
            Order::Observe(hear),
            Order::Sleep(true),
            Order::Heard(Change::Display(0)),
            locked(true),
            Order::Heard(Change::Session(4)),
            Order::Heard(Change::Lost),
            Order::Heard(Change::Session(3)),
            locked(false),
            locked(true),
            locked(false),
        ]);
        let before = [(WILL_SLEEP, UNKNOWN), (DISPLAYS_SLEEP, UNKNOWN), (LOCK | LEAVE, 1)];
        assert_eq!(heard, [&before[..], &[(DID_WAKE, 1), (DISPLAYS_WAKE, 1), (UNLOCK | RETURN, 0)]].concat());
    }

    #[test]
    fn a_wake_reads_the_clock_again_and_keeps_its_place() {
        let (started, heard) = follow(vec![
            Order::Sleep(true),
            Order::Observe(hear),
            Order::Sleep(false),
            Order::Sleep(true),
            Order::Heard(Change::Display(1)),
            Order::Heard(Change::Session(7)),
            Order::Sleep(false),
            Order::Observe(hear),
            Order::Sleep(true),
        ]);
        assert_eq!(heard, [(CLOCK, UNKNOWN), (WILL_SLEEP, UNKNOWN), (LOCK | LEAVE, 1), (DID_WAKE | CLOCK, 1), (WILL_SLEEP, 1)]);
        assert_eq!(started, 1);
    }
}
