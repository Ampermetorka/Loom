use super::windows::{Board, System, host::Host};
#[cfg(test)]
use super::{Clipboard, Contents, windows::Turn};
use clipboard_win::raw;
use loom_win32_shell::clipboard::{Owner, register, updated_formats, wide};
use std::ptr;
use windows_registry::LOCAL_MACHINE;

const REGISTERED: u32 = 0xc000;
const PAGES: &str = r"SYSTEM\CurrentControlSet\Control\Nls\CodePage";
const UTF8_PAGE: u32 = 65001;

thread_local! {
    static LOCAL: Board<Native> = const { Board::new(Native) };
}

#[cfg(test)]
pub(super) struct Windows;
#[cfg(test)]
pub(super) static BOARD: Windows = Windows;

#[cfg(test)]
impl Windows {
    pub(super) fn sequence(&self) -> u32 {
        LOCAL.with(Board::sequence)
    }

    pub(super) fn turn(&self, cancelled: bool) -> Turn {
        LOCAL.with(|board| board.turn(cancelled))
    }

    pub(super) fn publish(&self, contents: Contents, expected: Option<u32>) -> bool {
        LOCAL.with(|board| board.publish(contents, expected))
    }
}

#[cfg(test)]
impl Clipboard for Windows {
    fn formats(&self) -> Vec<String> {
        LOCAL.with(Board::formats)
    }

    fn read(&self, name: &str, limit: usize) -> Option<Vec<u8>> {
        LOCAL.with(|board| board.read(name, limit))
    }

    fn offer(&self, contents: Contents) -> bool {
        LOCAL.with(|board| board.offer(contents))
    }
}

#[cfg(test)]
pub(super) fn clipboard() -> Option<&'static dyn Clipboard> {
    Some(&BOARD)
}

pub(super) fn turn(cancelled: bool) -> u32 {
    LOCAL.with(|board| board.turn(cancelled)) as u32
}

pub(super) fn board() -> Option<Host<Native>> {
    Some(Host(&LOCAL))
}

pub(super) struct Native;

impl System for Native {
    type Owner = Option<Owner>;

    fn sequence(&self) -> u32 {
        raw::seq_num().map_or(0, u32::from)
    }

    fn formats(&self) -> Vec<u32> {
        updated_formats()
    }

    fn name(&self, format: u32) -> Option<String> {
        (format >= REGISTERED).then(|| raw::format_name_big(format)).flatten()
    }

    fn register(&self, name: &str) -> Option<u32> {
        Some(register(name)).filter(|format| *format != 0)
    }

    fn open(&self, writing: bool) -> Option<Self::Owner> {
        let owner = if writing { Some(Owner::new()?) } else { None };
        let window = owner.as_ref().map_or(ptr::null_mut(), Owner::window);
        raw::open_for(window).is_ok().then_some(owner)
    }

    fn close(&self, owner: Self::Owner) -> bool {
        let closed = raw::close().is_ok();
        closed && owner.is_none_or(|owner| raw::get_owner().is_some_and(|found| found.as_ptr() == owner.window()))
    }

    fn empty(&self) -> bool {
        raw::empty().is_ok()
    }

    fn size(&self, format: u32) -> usize {
        let offered = raw::is_format_avail(format);
        offered.then(|| raw::size(format)).flatten().map_or(0, usize::from)
    }

    fn read(&self, format: u32, size: usize, bytes: &mut [u8]) -> bool {
        !bytes.is_empty() && bytes.len() <= size && self.size(format) == size && raw::get(format, bytes).ok() == Some(bytes.len())
    }

    fn write(&self, format: u32, bytes: &[u8]) -> bool {
        raw::set_without_clear(format, bytes).is_ok()
    }

    fn wide(&self, narrow: &[u8]) -> Option<String> {
        let named = LOCAL_MACHINE.open(PAGES).and_then(|pages| pages.get_string("ACP")).ok();
        let page = named.and_then(|page| page.parse().ok()).unwrap_or(0);
        (page != UTF8_PAGE).then(|| wide(page, narrow)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::super::windows::{Turn, UTF8};
    use super::super::windows::System;
    use super::{BOARD, Clipboard, Native, clipboard, raw, wide};
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        thread,
    };

    #[test]
    fn narrow_bytes_are_read_in_a_code_page() {
        assert_eq!(wide(1252, b"caf\xe9").as_deref(), Some("caf\u{e9}"));
        assert_eq!(wide(1251, b"\xcf\xf3\xf2\xfc").as_deref(), Some("\u{41f}\u{443}\u{442}\u{44c}"));
        assert_eq!(wide(932, b"\x93\x8c\x8b\x9e").as_deref(), Some("\u{6771}\u{4eac}"));
        assert_eq!(wide(65001, b"caf\xe9"), None);
        assert_eq!(wide(932, b"\x93"), None);
        assert_eq!(wide(1252, b""), None);
        assert!(Native.wide(b"plain").is_none_or(|text| text == "plain"));
    }

    fn encoded(text: &str) -> Vec<u8> {
        text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    fn finish<T>(mut cancelled: impl FnMut() -> bool, mut attempt: impl FnMut() -> Option<T>) -> Option<T> {
        let mut result = None;
        loop {
            match BOARD.turn(cancelled()) {
                Turn::Try => result = attempt(),
                Turn::Done => return result,
                Turn::Over => return None,
            }
        }
    }

    fn read(name: &str) -> Option<Vec<u8>> {
        finish(|| false, || BOARD.read(name, usize::MAX))
    }

    fn holds(name: &str, bytes: &[u8]) -> bool {
        read(name).is_some_and(|read| read.starts_with(bytes))
    }

    fn offer(parts: &[(&str, &[u8])]) -> bool {
        let contents = || parts.iter().map(|(name, bytes)| ((*name).into(), (*bytes).into())).collect();
        finish(|| false, || clipboard()?.offer(contents()).then_some(())).is_some()
    }

    #[test]
    #[ignore = "replaces the clipboard, needs LOOM_CLIPBOARD_SMOKE=1"]
    fn windows_keeps_what_is_offered_and_what_it_made_itself_is_told_apart() {
        assert_eq!(std::env::var("LOOM_CLIPBOARD_SMOKE").as_deref(), Ok("1"));
        let (mark, message, before) = ("ExcludeClipboardContentFromMonitorProcessing", "TelegramRichTextMessagePboardType", BOARD.sequence());
        let (html, rtf, text) = ("<b>東京</b> 🦋".as_bytes(), br"{\rtf1 {\b a}}", encoded("東京 🦋\r\nHello"));
        assert!(offer(&[("HTML Format", html), ("Rich Text Format", rtf), (message, &[0, 0xff, 0, 1]), ("CF_UNICODETEXT", &text), (mark, &[])]));
        assert_ne!(BOARD.sequence(), before);
        assert_eq!(BOARD.formats(), [mark, "HTML Format", "Rich Text Format", message, "CF_UNICODETEXT"]);
        assert!(holds("HTML Format", html) && holds("Rich Text Format", rtf) && holds(message, &[0, 0xff, 0, 1]) && holds("CF_UNICODETEXT", &text));
        let late = || BOARD.publish(vec![("CF_UNICODETEXT".into(), encoded("late")[..].into())], Some(before));
        assert!(finish(|| false, || late().then_some(())).is_none());
        assert!(holds("CF_UNICODETEXT", &text));
        assert!(offer(&[(UTF8, "東京 🦋\nHello".as_bytes())]));
        assert_eq!(BOARD.formats(), ["CF_UNICODETEXT"]);
        assert!(holds("CF_UNICODETEXT", &text));

        let link = encoded("https://example.org/");
        assert!(offer(&[("UniformResourceLocatorW", &link)]));
        assert_eq!(BOARD.formats(), ["UniformResourceLocatorW", "CF_UNICODETEXT"]);
        assert!(holds("CF_UNICODETEXT", &link));

        let words: [u32; 11] = [40, 1, 1, 0x0020_0001, 0, 4, 0, 0, 0, 0, 0xff00_00ff];
        let picture = words.map(u32::to_le_bytes).concat();
        assert!(offer(&[("CF_DIB", &picture)]));
        assert_eq!(BOARD.formats(), ["CF_DIB"]);
        assert!(read("CF_DIBV5").is_none() && holds("CF_DIB", &picture));

        assert!(raw::open().is_ok());
        assert!(!std::thread::spawn(|| offer(&[(UTF8, b"stuck")])).join().unwrap());
        let (tries, copy) = (AtomicUsize::new(0), || clipboard()?.offer(vec![(UTF8.into(), b"cancelled"[..].into())]).then_some(()));
        let copied = thread::scope(|scope| {
            let copied = scope.spawn(|| finish(|| tries.fetch_add(1, Ordering::Relaxed) == 3, copy).is_some());
            while tries.load(Ordering::Relaxed) < 4 {
                thread::yield_now();
            }
            assert!(raw::close().is_ok());
            copied.join().unwrap()
        });
        assert!(!copied);
        assert_eq!(BOARD.formats(), ["CF_DIB"]);
        assert!(offer(&[]) && BOARD.formats().is_empty());
    }
}
