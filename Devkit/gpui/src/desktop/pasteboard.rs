use safer_ffi::prelude::*;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(target_os = "linux")]
mod board;
#[cfg(target_os = "linux")]
mod format;
#[cfg(target_os = "linux")]
mod links;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "windows")]
mod win32;
#[cfg(target_os = "linux")]
mod window;
#[cfg(any(target_os = "windows", test))]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
use board::{Board, pack_items, unpack_files, unpack_strings};
#[cfg(all(test, target_os = "linux"))]
pub(super) use linux::BEGUN;
#[cfg(target_os = "linux")]
pub(super) use linux::{Action as PasteAction, png};
#[cfg(target_os = "linux")]
use linux::{Changes, FORMAT_LIMIT, PATIENCE, TRANSFER_TIME, board as linux_board, clipboard, receive, send};
#[cfg(target_os = "linux")]
pub use window::follow;
#[cfg(target_os = "windows")]
use win32::clipboard;
#[cfg(target_os = "windows")]
use windows::Turn;

type Contents = Vec<(String, Arc<[u8]>)>;

trait Clipboard: Send + Sync {
    fn formats(&self) -> Vec<String>;
    fn read(&self, format: &str, limit: usize) -> Option<Vec<u8>>;
    fn offer(&self, contents: Contents) -> bool;
    #[cfg(target_os = "linux")]
    fn release(&self) {
        let _ = self.offer(Vec::new());
    }
    #[cfg(target_os = "linux")]
    fn keep(&self) {}
}

#[cfg(target_os = "windows")]
#[derive(Default)]
struct Exchange {
    given: Contents,
    result: Vec<u8>,
}

#[cfg(target_os = "windows")]
static EXCHANGE: Mutex<Exchange> = Mutex::new(Exchange { given: Vec::new(), result: Vec::new() });

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(target_os = "windows")]
fn report(formats: &[String], found: extern "C" fn(char_p::Raw)) {
    if let Ok(formats) = char_p::Box::try_from(formats.join("\n")) {
        found(formats.as_ref().into());
    }
}

#[cfg(target_os = "windows")]
fn given() -> Contents {
    locked(&EXCHANGE).given.clone()
}

#[cfg(target_os = "windows")]
fn answer(result: Option<Vec<u8>>) -> i64 {
    let Some(result) = result else { return -1 };
    let size = result.len().try_into().unwrap_or(-1);
    locked(&EXCHANGE).result = result;
    size
}

#[cfg(target_os = "linux")]
pub(super) fn keep() {
    if let Some(clipboard) = clipboard() {
        clipboard.keep();
    }
}

#[cfg(target_os = "linux")]
#[derive_ReprC]
#[repr(C)]
pub struct LoomPasteboardState {
    pub change_count: i64,
    pub available: i64,
    pub has_string: bool,
    pub can_read_image: bool,
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_connect(schedule: extern "C" fn(extern "C" fn())) -> bool {
    linux::connect(schedule)
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_query(
    wanted: c_slice::Ref<'_, u8>,
    items: Option<extern "C" fn(c_slice::Raw<u8>)>,
) -> LoomPasteboardState {
    let Some(board) = linux_board() else {
        return LoomPasteboardState {
            change_count: 0,
            available: -1,
            has_string: false,
            can_read_image: false,
        };
    };
    let available = if let Some(found) = items {
        let (types, files) = board.item_contents();
        let packed = pack_items(&types, &files);
        found(c_slice::Ref::from(packed.as_slice()).into());
        -1
    } else if !wanted.is_empty() {
        let requested = unpack_strings(wanted.as_slice());
        board.available_type(&requested).map_or(-1, |index| index as i64)
    } else {
        -1
    };
    let quick = board.quick_state();
    LoomPasteboardState {
        change_count: quick.change_count,
        available,
        has_string: quick.has_string,
        can_read_image: quick.can_read_image,
    }
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_read(
    kind: char_p::Ref<'_>,
    text: bool,
    found: extern "C" fn(c_slice::Raw<u8>),
) -> bool {
    let Some(board) = linux_board() else {
        return false;
    };
    let bytes = if text {
        board.read_string(kind.to_str()).map(String::into_bytes)
    } else {
        board.read_data(kind.to_str())
    };
    let Some(bytes) = bytes else {
        return false;
    };
    found(c_slice::Ref::from(bytes.as_slice()).into());
    true
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_declare(types: c_slice::Ref<'_, u8>, replace: bool) -> i64 {
    let Some(board) = linux_board() else {
        return 0;
    };
    let list = unpack_strings(types.as_slice());
    let count = if replace {
        board.declare_types(list)
    } else {
        board.add_types(list)
    };
    count as i64
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_set(kind: char_p::Ref<'_>, has_data: bool, bytes: c_slice::Ref<'_, u8>) -> bool {
    let Some(board) = linux_board() else {
        return false;
    };
    let data = has_data.then(|| bytes.as_slice().to_vec());
    board.set_data(data, kind.to_str())
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_write(files: c_slice::Ref<'_, u8>, png: c_slice::Ref<'_, u8>) -> bool {
    let Some(board) = linux_board() else {
        return false;
    };
    let entries = unpack_files(files.as_slice());
    let image = (!png.is_empty()).then(|| png.as_slice().to_vec());
    board.write_files_and_png(entries, image)
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_png(
    width: u32,
    height: u32,
    bytes: c_slice::Ref<'_, u8>,
    found: extern "C" fn(c_slice::Raw<u8>),
) -> bool {
    let Some(encoded) = linux::png(width, height, bytes.as_slice()) else {
        return false;
    };
    found(c_slice::Ref::from(encoded.as_slice()).into());
    true
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_formats(found: extern "C" fn(char_p::Raw)) {
    report(&clipboard().map(|clipboard| clipboard.formats()).unwrap_or_default(), found);
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_add(format: char_p::Ref<'_>, bytes: c_slice::Ref<'_, u8>) {
    locked(&EXCHANGE).given.push((format.to_str().into(), bytes.as_slice().into()));
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_offer() -> bool {
    let contents = given();
    clipboard().is_some_and(|clipboard| clipboard.offer(contents))
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_read(format: char_p::Ref<'_>, limit: usize) -> i64 {
    answer(clipboard().and_then(|clipboard| clipboard.read(format.to_str(), limit)))
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_result(mut bytes: c_slice::Mut<'_, u8>) -> bool {
    let result = std::mem::take(&mut locked(&EXCHANGE).result);
    let fits = result.len() == bytes.len();
    if fits {
        bytes.copy_from_slice(&result);
    }
    fits
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_sequence() -> u32 {
    win32::BOARD.sequence()
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_replace(sequence: u32) -> bool {
    win32::BOARD.publish(given(), Some(sequence))
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_turn(cancelled: bool) -> u32 {
    let turn = win32::BOARD.turn(cancelled);
    let mut exchange = locked(&EXCHANGE);
    if turn != Turn::Try {
        exchange.given = Vec::new();
    }
    if turn == Turn::Over {
        exchange.result = Vec::new();
    }
    turn as u32
}
