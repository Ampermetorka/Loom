use super::{Board, Clipboard, Contents, wayland, window, x11};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs::File,
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixStream,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

pub(super) const PATIENCE: Duration = Duration::from_secs(2);
pub(super) const TRANSFER_TIME: Duration = Duration::from_secs(30);
const SILENCE_LIMIT: usize = 2;
pub(super) const FORMAT_LIMIT: usize = 256;

static CLIPBOARD: OnceLock<Arc<Bounded>> = OnceLock::new();
static BOARD: OnceLock<Board> = OnceLock::new();

thread_local! {
    static SILENCES: Cell<Option<usize>> = const { Cell::new(None) };
    static KEYS: RefCell<HashMap<String, usize>> = RefCell::default();
    static BUTTONS: Cell<[usize; 5]> = const { Cell::new([0; 5]) };
}

#[cfg(test)]
thread_local! {
    pub(in crate::desktop) static BEGUN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

enum Input<'a> {
    Action,
    Key(&'a str),
    MouseDown(usize),
    MouseUp,
}

#[must_use]
pub(in crate::desktop) struct Action<'a> {
    input: Input<'a>,
    previous: Option<usize>,
}

impl<'a> Action<'a> {
    fn start(input: Input<'a>, silences: usize, _fresh: bool) -> Self {
        #[cfg(test)]
        if _fresh {
            BEGUN.set(BEGUN.get() + 1);
        }
        Self { input, previous: SILENCES.replace(Some(silences)) }
    }

    pub(in crate::desktop) fn begin() -> Self {
        Self::start(Input::Action, 0, true)
    }

    pub(in crate::desktop) fn key(key: &'a str, held: bool) -> Self {
        let silences = if held {
            KEYS.with_borrow(|keys| keys.get(key).copied().unwrap_or_default())
        } else {
            Self::release_key(key);
            0
        };
        Self::start(Input::Key(key), silences, !held)
    }

    pub(in crate::desktop) fn release_key(key: &str) {
        KEYS.with_borrow_mut(|keys| keys.remove(key));
    }

    pub(in crate::desktop) fn mouse(button: u32, released: bool) -> Self {
        let button = button as usize;
        let mut buttons = BUTTONS.get();
        let silences = std::mem::take(&mut buttons[button]);
        BUTTONS.set(buttons);
        if released {
            Self::start(Input::MouseUp, silences, false)
        } else {
            Self::start(Input::MouseDown(button), 0, true)
        }
    }
}

impl Drop for Action<'_> {
    fn drop(&mut self) {
        let silences = SILENCES.replace(self.previous).unwrap_or_default();
        if silences == 0 {
            return;
        }
        match self.input {
            Input::Key(key) => {
                KEYS.with_borrow_mut(|keys| keys.insert(key.into(), silences));
            }
            Input::MouseDown(button) => {
                let mut buttons = BUTTONS.get();
                buttons[button] = silences;
                BUTTONS.set(buttons);
            }
            Input::Action | Input::MouseUp => {}
        }
    }
}

struct Bounded {
    clipboard: Box<dyn Clipboard>,
}

impl Bounded {
    fn new(clipboard: Box<dyn Clipboard>) -> Self {
        Self { clipboard }
    }
}

impl Clipboard for Bounded {
    fn formats(&self) -> Vec<String> {
        self.clipboard.formats()
    }

    fn read(&self, format: &str, limit: usize) -> Option<Vec<u8>> {
        let Some(silences) = SILENCES.get() else {
            return self.clipboard.read(format, limit);
        };
        if silences >= SILENCE_LIMIT {
            return None;
        }
        let asked = Instant::now();
        let found = self.clipboard.read(format, limit);
        if found.is_none() && asked.elapsed() >= PATIENCE && let Some(count) = SILENCES.get() {
            SILENCES.set(Some(count + 1));
        }
        found
    }

    fn offer(&self, contents: Contents) -> bool {
        self.clipboard.offer(contents)
    }

    fn release(&self) {
        self.clipboard.release();
    }

    fn keep(&self) {
        self.clipboard.keep();
    }
}

#[derive(Clone, Copy)]
pub(super) struct Changes(pub(super) fn(&[String]));

impl Changes {
    pub(super) fn publish(self, formats: &[String]) {
        (self.0)(formats);
    }
}

pub(super) fn clipboard() -> Option<&'static dyn Clipboard> {
    CLIPBOARD.get().map(|clipboard| clipboard.as_ref() as _)
}

pub(super) fn board() -> Option<&'static Board> {
    BOARD.get()
}

fn fits_within(current: usize, added: usize, limit: usize) -> bool {
    current.checked_add(added).is_some_and(|total| total <= limit)
}

pub(super) fn receive(mut stream: UnixStream, limit: usize, time: Duration) -> Option<Vec<u8>> {
    let deadline = Instant::now() + time;
    let mut received = Vec::new();
    let mut chunk = vec![0; 1 << 16];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        stream.set_read_timeout(Some(PATIENCE.min(left)).filter(|wait| !wait.is_zero())).ok()?;
        if left.is_zero() {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Some(received),
            Ok(count) if fits_within(received.len(), count, limit) => received.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            _ => return None,
        }
    }
}

pub(super) fn send(mut file: File, data: &[u8], patience: Duration) {
    if rustix::io::ioctl_fionbio(&file, true).is_err() {
        return;
    }
    let mut sent = 0;
    let mut deadline = Instant::now() + patience;
    while sent < data.len() {
        match file.write(&data[sent..]) {
            Ok(count) if count > 0 => {
                sent += count;
                deadline = Instant::now() + patience;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted && Instant::now() < deadline => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else { return };
                let Ok(timeout) = Timespec::try_from(left) else { return };
                match poll(&mut [PollFd::new(&file, PollFlags::OUT)], Some(&timeout)) {
                    Ok(0) => return,
                    Ok(_) | Err(rustix::io::Errno::INTR) => {}
                    Err(_) => return,
                }
            }
            _ => return,
        }
    }
}

pub(in crate::desktop) fn png(width: u32, height: u32, premultiplied: &[u8]) -> Option<Vec<u8>> {
    let straight: Vec<u8> = premultiplied
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| {
            let whole = |value: u8| (u32::from(value) * 255 + u32::from(a) / 2).checked_div(a.into()).unwrap_or(0).min(255) as u8;
            [whole(r), whole(g), whole(b), a]
        })
        .collect();
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&straight).ok()?;
    Some(encoded)
}

fn on_change(formats: &[String]) {
    if let Some(board) = BOARD.get() {
        board.taken(formats.to_vec());
    }
}

extern "C" fn flush_offer() {
    if let Some(board) = BOARD.get() {
        let _ = board.offer();
    }
}

pub(super) fn connect(schedule: extern "C" fn(extern "C" fn())) -> bool {
    if BOARD.get().is_some() {
        return true;
    }
    let changes = Changes(on_change);
    let found = || wayland::connect(changes).or_else(|| x11::connect(changes)).or_else(|| window::connect(changes));
    let Some(raw) = found() else {
        return false;
    };
    let bounded = Arc::new(Bounded::new(raw));
    let _ = CLIPBOARD.set(Arc::clone(&bounded));
    let board = Board::unseeded(bounded, move || schedule(flush_offer));
    if BOARD.set(board).is_ok()
        && let Some(installed) = BOARD.get()
    {
        installed.seed_initial_formats();
    }
    BOARD.get().is_some()
}

#[cfg(test)]
mod tests {
    use super::{Action, Bounded, Clipboard, Contents, PATIENCE, SILENCES, TRANSFER_TIME, fits_within, png, receive, send};
    use std::{
        fs::File,
        io::{Read, Write},
        os::{fd::OwnedFd, unix::net::UnixStream},
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        thread,
    };

    struct Owner(fn() -> Option<Vec<u8>>);

    impl Clipboard for Owner {
        fn formats(&self) -> Vec<String> {
            Vec::new()
        }

        fn read(&self, _: &str, _: usize) -> Option<Vec<u8>> {
            (self.0)()
        }

        fn offer(&self, _: Contents) -> bool {
            false
        }
    }

    #[test]
    fn one_action_waits_for_a_hung_program_twice_and_the_next_one_asks_again() {
        static HANGS: AtomicBool = AtomicBool::new(true);
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        let clipboard = Bounded::new(Box::new(Owner(|| {
            ASKED.fetch_add(1, Ordering::Relaxed);
            let hangs = HANGS.load(Ordering::Relaxed);
            if hangs {
                thread::sleep(PATIENCE);
            }
            (!hangs).then(Vec::new)
        })));
        let paste = |formats| ((0..formats).filter(|_| clipboard.read("text/plain", 1).is_some()).count(), ASKED.load(Ordering::Relaxed));

        {
            let _action = Action::key("v", false);
            assert_eq!(paste(13), (0, 2));
            HANGS.store(false, Ordering::Relaxed);
            assert_eq!(paste(1), (0, 2), "the rest of this action doesn't wait again");
        }
        {
            let _other_key = Action::key("enter", false);
            assert_eq!(paste(1), (1, 3), "another key has its own budget");
        }
        {
            let _repeat = Action::key("v", true);
            assert_eq!(paste(1), (0, 3), "a held key keeps its budget");
        }
        assert_eq!(paste(1), (1, 4), "a clipboard read outside an action can still succeed");
        {
            let _next = Action::key("v", false);
            assert_eq!(paste(1), (1, 5), "a second press pastes as soon as the program is back");
            HANGS.store(true, Ordering::Relaxed);
            assert_eq!(paste(1), (0, 6));
            HANGS.store(false, Ordering::Relaxed);
            assert_eq!(paste(2), (2, 8), "a program that was busy for a moment is heard");
        }
    }

    #[test]
    fn releasing_a_button_keeps_its_budget_and_nested_actions_restore_it() {
        let clipboard = Bounded::new(Box::new(Owner(|| Some(Vec::new()))));
        {
            let _press = Action::mouse(0, false);
            SILENCES.set(Some(2));
            {
                let _accessibility = Action::begin();
                assert!(clipboard.read("text/plain", 1).is_some());
            }
            assert!(clipboard.read("text/plain", 1).is_none());
        }
        assert!(clipboard.read("text/plain", 1).is_some());
        {
            let _release = Action::mouse(0, true);
            assert!(clipboard.read("text/plain", 1).is_none());
        }
        let _next = Action::mouse(0, false);
        assert!(clipboard.read("text/plain", 1).is_some());
    }

    #[test]
    fn a_transfer_that_goes_on_is_finished_after_the_limit_of_a_silent_one() {
        let clipboard = Bounded::new(Box::new(Owner(|| {
            let (reader, mut writer) = UnixStream::pair().unwrap();
            let peer = writer.try_clone().unwrap();
            thread::spawn(move || {
                for piece in [b"one ", b"two ", b"last"] {
                    thread::sleep(PATIENCE * 3 / 4);
                    writer.write_all(piece).unwrap();
                }
                writer.shutdown(std::net::Shutdown::Write).unwrap();
            });
            let result = receive(reader, 64, TRANSFER_TIME);
            drop(peer);
            result
        })));
        let _action = Action::begin();
        assert_eq!(clipboard.read("text/plain", 64).as_deref(), Some(&b"one two last"[..]));
        assert_eq!(SILENCES.get(), Some(0));
    }

    #[test]
    fn a_program_that_refuses_a_format_at_once_is_asked_for_the_others() {
        let clipboard = Bounded::new(Box::new(Owner(|| None)));
        let _action = Action::begin();
        assert_eq!(clipboard.read("text/html", 1), None);
        assert_eq!(SILENCES.get(), Some(0));
    }

    #[test]
    fn data_arrives_whole_or_not_at_all() {
        let data: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
        for (limit, expected) in [(data.len(), Some(data.clone())), (data.len() - 1, None)] {
            let (reader, writer) = UnixStream::pair().unwrap();
            let sent = data.clone();
            let sender = thread::spawn(move || send(File::from(OwnedFd::from(writer)), &sent, TRANSFER_TIME));
            assert_eq!(receive(reader, limit, super::TRANSFER_TIME), expected);
            sender.join().unwrap();
        }
    }

    #[test]
    fn a_silent_owner_is_given_up() {
        let (reader, _writer) = UnixStream::pair().unwrap();
        assert_eq!(receive(reader, 1, super::TRANSFER_TIME), None);
    }

    #[test]
    fn an_owner_that_never_ends_is_given_up() {
        let (reader, mut writer) = UnixStream::pair().unwrap();
        let sender = thread::spawn(move || {
            (0..500).any(|_| {
                thread::sleep(std::time::Duration::from_millis(10));
                writer.write_all(b"x").is_err()
            })
        });
        assert_eq!(receive(reader, 1 << 20, std::time::Duration::from_millis(200)), None);
        assert!(sender.join().unwrap());
    }

    #[test]
    fn a_full_pipe_that_does_not_block_gets_everything() {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        writer.set_nonblocking(true).unwrap();
        let sender = thread::spawn(move || send(File::from(OwnedFd::from(writer)), &vec![7; 1_000_000], TRANSFER_TIME));
        let mut received = Vec::new();
        reader.read_to_end(&mut received).unwrap();
        sender.join().unwrap();
        assert_eq!(received, vec![7; 1_000_000]);
    }

    #[test]
    fn a_reader_that_leaves_a_blocking_pipe_full_is_given_up() {
        let (mut reader, writer) = std::io::pipe().unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        let wait = std::time::Duration::from_millis(50);
        let sender = thread::spawn(move || {
            let start = std::time::Instant::now();
            send(File::from(OwnedFd::from(writer)), &vec![7; 2_000_000], wait);
            done.send(start.elapsed()).unwrap();
        });
        let stopped = finished.recv_timeout(PATIENCE);
        let mut received = Vec::new();
        reader.read_to_end(&mut received).unwrap();
        sender.join().unwrap();
        assert!(stopped.unwrap() >= wait);
        assert!(!received.is_empty() && received.len() < 2_000_000);
    }

    #[test]
    fn chunks_respect_limit_without_overflow() {
        assert!(fits_within(4, 4, 8));
        assert!(!fits_within(4, 5, 8));
        assert!(!fits_within(12, 0, 10));
        assert!(!fits_within(usize::MAX - 2, 8, usize::MAX));
        assert!(!fits_within(4, usize::MAX - 2, usize::MAX));
        assert!(fits_within(4, 8, usize::MAX - 2));
    }

    #[test]
    fn a_picture_loses_its_premultiplied_alpha() {
        let encoded = png(2, 1, &[64, 0, 128, 128, 0, 0, 0, 0]).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(encoded)).read_info().unwrap();
        let mut pixels = vec![0; 8];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, [128, 0, 255, 128, 0, 0, 0, 0]);
        assert!(png(2, 2, &[0; 4]).is_none());
    }
}
