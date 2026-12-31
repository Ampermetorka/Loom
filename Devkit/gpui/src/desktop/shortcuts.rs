use safer_ffi::prelude::*;
use std::{
    collections::BTreeMap,
    sync::{
        LazyLock,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

mod held;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use held::{Change, Held};
#[cfg(target_os = "windows")]
use self::windows::{Event, Listener, is_down, scan_code};
#[cfg(target_os = "linux")]
pub use self::x11::{Listener, is_pulled};
#[cfg(target_os = "linux")]
use self::x11::{Event, is_down, scan_code};

const PAUSE: Duration = Duration::from_millis(250);

type Heard = extern "C" fn(u32, u32, u32, u32);

enum Order {
    Observe(u32, Heard, Sender<bool>),
    Stop(u32),
    Input(u64, Event),
    #[cfg(any(target_os = "linux", test))]
    Lost(u64),
}

trait Input {
    type Listener;
    fn listen(&self, number: u64) -> Option<Self::Listener>;
    fn scan_code(&self, key: u32) -> u32;
    fn is_down(&self, key: u32) -> Option<bool>;
}

struct System;

struct Monitors<Source: Input> {
    source: Source,
    listener: Option<Source::Listener>,
    number: u64,
    watching: BTreeMap<u32, Heard>,
    held: Held,
    check: Option<Instant>,
}

static ORDERS: LazyLock<Sender<Order>> = LazyLock::new(|| {
    let (send, orders) = channel();
    let follow = move || {
        let mut monitors = Monitors::new(System);
        loop {
            let order = match monitors.check {
                Some(check) => orders.recv_timeout(check.saturating_duration_since(Instant::now())),
                None => orders.recv().map_err(RecvTimeoutError::from),
            };
            match order {
                Ok(order) => monitors.follow(order, Instant::now()),
                Err(RecvTimeoutError::Timeout) => monitors.check(Instant::now()),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    };
    _ = thread::Builder::new().name("loom-shortcuts".into()).spawn(follow);
    send
});

impl Input for System {
    type Listener = Listener;

    fn listen(&self, number: u64) -> Option<Listener> {
        let heard = move |event| _ = ORDERS.send(Order::Input(number, event));
        #[cfg(target_os = "windows")]
        let listener = Listener::listen(heard);
        #[cfg(target_os = "linux")]
        let listener = Listener::listen(heard, move || _ = ORDERS.send(Order::Lost(number)));
        listener
    }

    fn scan_code(&self, key: u32) -> u32 {
        scan_code(key)
    }

    fn is_down(&self, key: u32) -> Option<bool> {
        is_down(key)
    }
}

impl<Source: Input> Monitors<Source> {
    fn new(source: Source) -> Self {
        Self { source, listener: None, number: 0, watching: BTreeMap::new(), held: Held::default(), check: None }
    }

    fn follow(&mut self, order: Order, now: Instant) {
        match order {
            Order::Observe(id, heard, answer) => {
                if self.listener.is_none() {
                    self.listen();
                }
                let listens = self.listener.is_some();
                if listens {
                    self.watching.insert(id, heard);
                }
                _ = answer.send(listens);
            }
            Order::Stop(id) => {
                self.watching.remove(&id);
                if self.watching.is_empty() {
                    (self.listener, self.held, self.check) = (None, Held::default(), None);
                    self.number += 1;
                }
            }
            Order::Input(number, event) if number == self.number => {
                let change = self.held.hear(&event, |key| self.source.scan_code(key));
                if self.check.is_none() && !self.held.is_empty() {
                    self.check = Some(now + PAUSE);
                }
                if let Some(change) = change {
                    self.tell(change);
                }
            }
            Order::Input(..) => {}
            #[cfg(any(target_os = "linux", test))]
            Order::Lost(number) if number == self.number => {
                if !self.held.is_empty() {
                    (self.held, self.check) = (Held::default(), None);
                    self.tell(Change::INTERRUPTED);
                }
                self.listen();
            }
            #[cfg(any(target_os = "linux", test))]
            Order::Lost(..) => {}
        }
    }

    fn check(&mut self, now: Instant) {
        let listens = self.listener.is_some();
        if self.held.loses(|key| self.source.is_down(key).unwrap_or(listens)) {
            self.tell(Change::INTERRUPTED);
            self.listen();
        }
        self.check = (!self.held.is_empty()).then(|| now + PAUSE);
    }

    fn listen(&mut self) {
        self.listener = None;
        self.number += 1;
        self.listener = self.source.listen(self.number);
    }

    fn tell(&self, change: Change) {
        for (&id, heard) in &self.watching {
            heard(id, change.kind as u32, change.code, change.flags);
        }
    }
}

#[ffi_export]
pub fn loom_shortcuts_observe(id: u32, heard: extern "C" fn(u32, u32, u32, u32)) -> bool {
    let (send, answer) = channel();
    ORDERS.send(Order::Observe(id, heard, send)).is_ok() && answer.recv().unwrap_or(false)
}

#[ffi_export]
pub fn loom_shortcuts_stop(id: u32) {
    _ = ORDERS.send(Order::Stop(id));
}

#[cfg(test)]
mod tests {
    use super::{held::Kind, *};
    use std::{
        cell::{Cell, RefCell},
        collections::{HashMap, HashSet},
        rc::Rc,
    };

    const SHIFT: u32 = 1 << 17;
    const CONTROL: u32 = 1 << 18;
    const OPTION: u32 = 1 << 19;
    const SPACE: (u32, u32) = (0x20, 0x39);
    const LETTER: (u32, u32) = (0x41, 0x1E);

    thread_local! {
        static HEARD: RefCell<Vec<(u32, u32, u32, u32)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn heard(id: u32, kind: u32, code: u32, flags: u32) {
        HEARD.with_borrow_mut(|heard| heard.push((id, kind, code, flags)));
    }

    #[derive(Default)]
    struct Keyboard {
        refuses: Cell<bool>,
        listened: Cell<u64>,
        listening: Rc<()>,
        down: RefCell<HashSet<u32>>,
        silent: Cell<bool>,
        scan_codes: HashMap<u32, u32>,
    }

    impl Input for Keyboard {
        type Listener = Rc<()>;

        fn listen(&self, _: u64) -> Option<Rc<()>> {
            self.listened.set(self.listened.get() + 1);
            (!self.refuses.get()).then(|| self.listening.clone())
        }

        fn scan_code(&self, key: u32) -> u32 {
            self.scan_codes.get(&key).copied().unwrap_or(0)
        }

        fn is_down(&self, key: u32) -> Option<bool> {
            (!self.silent.get()).then(|| self.down.borrow().contains(&key))
        }
    }

    impl Monitors<Keyboard> {
        fn observe(&mut self, id: u32) -> bool {
            let (send, answer) = channel();
            self.follow(Order::Observe(id, heard, send), Instant::now());
            answer.recv().unwrap()
        }

        fn key(&mut self, (key, scan_code): (u32, u32), flags: u32) {
            if flags & 0x80 == 0 { self.source.down.borrow_mut().insert(key) } else { self.source.down.borrow_mut().remove(&key) };
            self.input(self.number, Event::Key { key, scan_code, flags });
        }

        fn input(&mut self, number: u64, event: Event) {
            self.follow(Order::Input(number, event), Instant::now());
        }

        fn is_listening(&self) -> bool {
            Rc::strong_count(&self.source.listening) == 2
        }
    }

    fn started() -> Monitors<Keyboard> {
        HEARD.take();
        let mut monitors = Monitors::new(Keyboard::default());
        assert!(monitors.observe(1));
        monitors
    }

    fn told() -> Vec<(Kind, u32)> {
        const KINDS: [Kind; 8] =
            [Kind::Interrupted, Kind::KeyDown, Kind::KeyRepeat, Kind::KeyUp, Kind::ButtonDown, Kind::ButtonUp, Kind::ModifierDown, Kind::ModifierUp];
        HEARD.take().into_iter().map(|(_, kind, code, _)| (KINDS[kind as usize], code)).collect()
    }

    #[test]
    fn a_key_is_reported_once_until_it_is_released() {
        let mut monitors = started();
        for flags in [0, 0, 0x80, 0x80, 0] {
            monitors.key(SPACE, flags);
        }
        assert_eq!(told(), [(Kind::KeyDown, 49), (Kind::KeyRepeat, 49), (Kind::KeyUp, 49), (Kind::KeyDown, 49)]);
    }

    #[test]
    fn keys_keep_their_position_on_the_keyboard() {
        let mut monitors = started();
        let cases = [
            ((0x41, 0x1E), 0, 0),
            ((0x51, 0x1E), 0, 0),
            ((0x5A, 0x2C), 0, 6),
            ((0x70, 0x3B), 0, 122),
            ((0x7B, 0x58), 0, 111),
            ((0x26, 0x48), 1, 126),
            ((0x68, 0x48), 0, 91),
            ((0x26, 0x48), 0, 91),
            ((0x0D, 0x1C), 0, 36),
            ((0x0D, 0x1C), 1, 76),
            ((0x13, 0x45), 0, 113),
            ((0x90, 0x45), 1, 71),
            ((0x2C, 0x37), 1, 105),
            ((0x6A, 0x37), 0, 67),
            ((0x2E, 0x53), 1, 117),
        ];
        for (key, extended, code) in cases {
            monitors.key(key, extended);
            monitors.key(key, extended | 0x80);
            assert_eq!(told(), [(Kind::KeyDown, code), (Kind::KeyUp, code)], "{key:?} {extended}");
        }
    }

    #[test]
    fn a_key_released_as_another_virtual_key_is_the_same_key() {
        let mut monitors = started();
        monitors.key((0x67, 0x47), 0);
        monitors.key((0x24, 0x47), 0x80);
        assert_eq!(told(), [(Kind::KeyDown, 89), (Kind::KeyUp, 89)]);
    }

    #[test]
    fn modifiers_report_their_side_and_everything_held() {
        let mut monitors = started();
        for (key, flags) in [((0xA2, 0x1D), 0), ((0xA2, 0x1D), 0), ((0xA1, 0x36), 1), ((0xA2, 0x1D), 0x80), ((0xA1, 0x36), 0x81)] {
            monitors.key(key, flags);
        }
        let (down, up) = (Kind::ModifierDown as u32, Kind::ModifierUp as u32);
        assert_eq!(HEARD.take(), [(1, down, 59, CONTROL), (1, down, 60, CONTROL | SHIFT), (1, up, 59, SHIFT), (1, up, 60, 0)]);
        for (key, code) in [(0x10, 56), (0xA0, 56), (0x11, 59), (0xA3, 62), (0x12, 58), (0xA4, 58), (0xA5, 61), (0x5B, 55), (0x5C, 54), (0x14, 57)] {
            monitors.key((key, 0), 0);
            assert!(HEARD.with_borrow(|heard| heard[0].3 != 0));
            monitors.key((key, 0), 0x80);
            assert_eq!(told(), [(Kind::ModifierDown, code), (Kind::ModifierUp, code)], "{key}");
        }
    }

    #[test]
    fn alt_gr_is_not_also_control_and_typed_text_is_not_a_key() {
        let mut monitors = started();
        for (key, flags) in [((0xA2, 0x21D), 0), ((0xA5, 0x38), 1), ((0xE7, 0x1E), 0), ((0xE7, 0x1E), 0x80), ((0xA2, 0x21D), 0x80), ((0xA5, 0x38), 0x81)] {
            monitors.key(key, flags);
        }
        assert_eq!(HEARD.take(), [(1, Kind::ModifierDown as u32, 61, OPTION), (1, Kind::ModifierUp as u32, 61, 0)]);
    }

    #[test]
    fn keys_sent_without_a_scan_code_are_looked_up() {
        let mut monitors = started();
        monitors.source.scan_codes = HashMap::from([(0x7C, 0x64), (0x25, 0xE04B)]);
        for key in [0x7C, 0x25, 0xFF] {
            monitors.key((key, 0), 0);
        }
        assert_eq!(told(), [(Kind::KeyDown, 105), (Kind::KeyDown, 123)]);
    }

    #[test]
    fn only_the_middle_and_side_buttons_are_heard() {
        let mut monitors = started();
        for (message, button) in [(0x201, 0), (0x207, 0), (0x208, 0), (0x20B, 1), (0x20C, 1), (0x20B, 2), (0x20B, 3), (0x20C, 2), (0x20A, 120)] {
            monitors.input(monitors.number, Event::Button { message, data: button << 16 });
        }
        let pressed = |number| [(Kind::ButtonDown, number), (Kind::ButtonUp, number)];
        assert_eq!(told(), [pressed(2), pressed(3), pressed(4)].concat());
    }

    #[test]
    fn a_missed_release_ends_the_hold_and_listens_again() {
        let mut monitors = started();
        monitors.key(SPACE, 0);
        let first = monitors.number;
        for _ in 0..2 {
            assert!(monitors.check.is_some());
            monitors.check(Instant::now());
        }
        assert_eq!(told(), [(Kind::KeyDown, 49)]);
        monitors.source.down.take();
        monitors.check(Instant::now());
        assert_eq!(told(), [(Kind::Interrupted, 0)]);
        assert_eq!(monitors.source.listened.get(), 2);
        assert!(monitors.is_listening() && monitors.check.is_none());
        monitors.input(first, Event::Key { key: SPACE.0, scan_code: SPACE.1, flags: 0 });
        assert!(told().is_empty());
        monitors.key(SPACE, 0);
        assert_eq!(told(), [(Kind::KeyDown, 49)]);
        assert!(monitors.check.is_some());
    }

    #[test]
    fn a_press_that_the_system_has_not_counted_yet_is_not_interrupted() {
        let mut monitors = started();
        monitors.key(SPACE, 0);
        monitors.source.down.take();
        monitors.check(Instant::now());
        monitors.source.down.borrow_mut().insert(SPACE.0);
        monitors.check(Instant::now());
        assert_eq!(told(), [(Kind::KeyDown, 49)]);
    }

    #[test]
    fn keys_still_held_after_an_interruption_stay_repeats() {
        let mut monitors = started();
        monitors.key(SPACE, 0);
        monitors.key(LETTER, 0);
        monitors.check(Instant::now());
        monitors.source.down.borrow_mut().remove(&LETTER.0);
        monitors.check(Instant::now());
        monitors.key(SPACE, 0);
        assert_eq!(told(), [(Kind::KeyDown, 49), (Kind::KeyDown, 0), (Kind::Interrupted, 0), (Kind::KeyRepeat, 49)]);
        assert!(monitors.check.is_some());
    }

    #[test]
    fn checks_stop_when_nothing_is_held() {
        let mut monitors = started();
        monitors.key(SPACE, 0);
        monitors.key(SPACE, 0x80);
        monitors.check(Instant::now());
        assert!(monitors.check.is_none());
        assert_eq!(monitors.source.listened.get(), 1);
    }

    #[test]
    fn monitors_share_the_listener_and_the_last_one_ends_it() {
        let mut monitors = started();
        assert!(monitors.observe(2));
        assert_eq!(monitors.source.listened.get(), 1);
        monitors.key(SPACE, 0);
        assert_eq!(HEARD.take().iter().map(|heard| heard.0).collect::<Vec<_>>(), [1, 2]);
        monitors.follow(Order::Stop(2), Instant::now());
        assert!(monitors.is_listening());
        monitors.key(SPACE, 0);
        assert_eq!(told(), [(Kind::KeyRepeat, 49)]);
        let number = monitors.number;
        for _ in 0..2 {
            monitors.follow(Order::Stop(1), Instant::now());
        }
        assert!(!monitors.is_listening() && monitors.check.is_none());
        monitors.input(number, Event::Key { key: LETTER.0, scan_code: LETTER.1, flags: 0 });
        assert!(monitors.observe(3));
        monitors.key(SPACE, 0);
        assert_eq!(told(), [(Kind::KeyDown, 49)]);
    }

    #[test]
    fn a_refused_listener_gives_no_monitor_and_the_next_one_asks_again() {
        HEARD.take();
        let mut monitors = Monitors::new(Keyboard::default());
        monitors.source.refuses.set(true);
        assert!(!monitors.observe(1));
        monitors.source.refuses.set(false);
        assert!(monitors.observe(2));
        monitors.key(SPACE, 0);
        assert_eq!(HEARD.take().iter().map(|heard| heard.0).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn a_hold_stays_while_the_server_cannot_be_asked() {
        let mut monitors = started();
        monitors.key(SPACE, 0);
        monitors.source.silent.set(true);
        for _ in 0..3 {
            monitors.check(Instant::now());
        }
        assert_eq!(told(), [(Kind::KeyDown, 49)]);
        assert!(monitors.is_listening() && monitors.check.is_some());
        assert_eq!(monitors.source.listened.get(), 1);
        monitors.key(SPACE, 0x80);
        monitors.check(Instant::now());
        assert_eq!(told(), [(Kind::KeyUp, 49)]);
        assert!(monitors.check.is_none());
    }

    #[test]
    fn a_lost_listener_ends_the_hold_once_and_starts_again() {
        let mut monitors = started();
        let first = monitors.number;
        monitors.key(SPACE, 0);
        monitors.follow(Order::Lost(first), Instant::now());
        monitors.follow(Order::Lost(first), Instant::now());
        assert_eq!(told(), [(Kind::KeyDown, 49), (Kind::Interrupted, 0)]);
        assert!(monitors.is_listening() && monitors.check.is_none());
        assert_eq!(monitors.source.listened.get(), 2);
    }
}
