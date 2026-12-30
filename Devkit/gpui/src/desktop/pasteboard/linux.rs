use super::{Clipboard, Contents, report, wayland, window, x11};
use safer_ffi::prelude::*;
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixStream,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) const PATIENCE: Duration = Duration::from_secs(2);
pub(super) const TRANSFER_TIME: Duration = Duration::from_secs(30);
const SILENCE_LIMIT: usize = 2;
const SEND_PATIENCE: Duration = Duration::from_secs(30);
pub(super) const FORMAT_LIMIT: usize = 256;

static CLIPBOARD: OnceLock<Bounded> = OnceLock::new();

#[cfg(test)]
thread_local! {
    pub(in crate::desktop) static BEGUN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Bounded {
    clipboard: Box<dyn Clipboard>,
    silences: AtomicUsize,
}

impl Bounded {
    fn new(clipboard: Box<dyn Clipboard>) -> Self {
        Self { clipboard, silences: AtomicUsize::new(0) }
    }

    fn begin_action(&self) {
        self.silences.store(0, Ordering::Relaxed);
    }
}

impl Clipboard for Bounded {
    fn formats(&self) -> Vec<String> {
        self.clipboard.formats()
    }

    fn read(&self, format: &str, limit: usize) -> Option<Vec<u8>> {
        if self.silences.load(Ordering::Relaxed) >= SILENCE_LIMIT {
            return None;
        }
        let asked = Instant::now();
        let found = self.clipboard.read(format, limit);
        if found.is_none() && asked.elapsed() >= PATIENCE {
            self.silences.fetch_add(1, Ordering::Relaxed);
        }
        found
    }

    fn offer(&self, contents: Contents) -> bool {
        self.clipboard.offer(contents)
    }

    fn keep(&self) {
        self.clipboard.keep();
    }
}

#[derive(Clone, Copy)]
pub(super) struct Changes(pub(super) extern "C" fn(char_p::Raw));

impl Changes {
    pub(super) fn publish(self, formats: &[String]) {
        report(formats, self.0);
    }
}

pub(super) fn clipboard() -> Option<&'static dyn Clipboard> {
    CLIPBOARD.get().map(|clipboard| clipboard as _)
}

pub fn begin_action() {
    if let Some(clipboard) = CLIPBOARD.get() {
        clipboard.begin_action();
    }
    #[cfg(test)]
    BEGUN.set(BEGUN.get() + 1);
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

pub(super) fn send(mut file: File, data: &[u8]) {
    let mut sent = 0;
    let mut deadline = Instant::now() + SEND_PATIENCE;
    while sent < data.len() {
        match file.write(&data[sent..]) {
            Ok(count) if count > 0 => {
                sent += count;
                deadline = Instant::now() + SEND_PATIENCE;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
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

pub(super) fn connect(changes: Changes) -> bool {
    let found = || wayland::connect(changes).or_else(|| x11::connect(changes)).or_else(|| window::connect(changes));
    CLIPBOARD.get().is_some() || found().is_some_and(|clipboard| CLIPBOARD.set(Bounded::new(clipboard)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::{AtomicUsize, Bounded, Clipboard, Contents, Ordering, PATIENCE, TRANSFER_TIME, fits_within, png, receive, send};
    use std::{
        fs::File,
        io::{Read, Write},
        os::{fd::OwnedFd, unix::net::UnixStream},
        sync::atomic::AtomicBool,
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

        assert_eq!(paste(13), (0, 2));
        HANGS.store(false, Ordering::Relaxed);
        assert_eq!(paste(1), (0, 2), "the rest of this action doesn't wait again");
        clipboard.begin_action();
        assert_eq!(paste(1), (1, 3), "a second press pastes as soon as the program is back");

        HANGS.store(true, Ordering::Relaxed);
        assert_eq!(paste(1), (0, 4));
        HANGS.store(false, Ordering::Relaxed);
        assert_eq!(paste(2), (2, 6), "a program that was busy for a moment is heard");
    }

    #[test]
    fn a_transfer_that_goes_on_is_finished_after_the_limit_of_a_silent_one() {
        let clipboard = Bounded::new(Box::new(Owner(|| {
            let (reader, mut writer) = UnixStream::pair().unwrap();
            thread::spawn(move || {
                for piece in [b"one ", b"two ", b"last"] {
                    thread::sleep(PATIENCE * 3 / 4);
                    writer.write_all(piece).unwrap();
                }
            });
            receive(reader, 64, TRANSFER_TIME)
        })));
        assert_eq!(clipboard.read("text/plain", 64).as_deref(), Some(&b"one two last"[..]));
        assert_eq!(clipboard.silences.into_inner(), 0);
    }

    #[test]
    fn a_program_that_refuses_a_format_at_once_is_asked_for_the_others() {
        let clipboard = Bounded::new(Box::new(Owner(|| None)));
        assert_eq!(clipboard.read("text/html", 1), None);
        assert_eq!(clipboard.silences.into_inner(), 0);
    }

    #[test]
    fn data_arrives_whole_or_not_at_all() {
        let data: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
        for (limit, expected) in [(data.len(), Some(data.clone())), (data.len() - 1, None)] {
            let (reader, writer) = UnixStream::pair().unwrap();
            let sent = data.clone();
            let sender = thread::spawn(move || send(File::from(OwnedFd::from(writer)), &sent));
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
        let sender = thread::spawn(move || send(File::from(OwnedFd::from(writer)), &vec![7; 1_000_000]));
        let mut received = Vec::new();
        reader.read_to_end(&mut received).unwrap();
        sender.join().unwrap();
        assert_eq!(received, vec![7; 1_000_000]);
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
