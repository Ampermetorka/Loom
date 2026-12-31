use std::ffi::c_void;
use windows::Win32::{
    Foundation::HWND,
    Globalization::{MB_ERR_INVALID_CHARS, MultiByteToWideChar},
    System::DataExchange::{GetUpdatedClipboardFormats, RegisterClipboardFormatW},
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE},
};
use windows::core::{HSTRING, PCWSTR, w};

pub struct Owner(HWND);

impl Owner {
    pub fn new() -> Option<Self> {
        let (style, extended) = (WINDOW_STYLE::default(), WINDOW_EX_STYLE::default());
        unsafe { CreateWindowExW(extended, w!("STATIC"), PCWSTR::null(), style, 0, 0, 0, 0, None, None, None, None) }.ok().map(Self)
    }

    pub fn window(&self) -> *mut c_void {
        self.0.0
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

pub fn updated_formats() -> Vec<u32> {
    let mut formats = vec![0; 64];
    loop {
        let mut count = 0;
        let read = unsafe { GetUpdatedClipboardFormats(&mut formats, &mut count) };
        let count = count as usize;
        if read.is_err() && count > formats.len() {
            formats.resize(count, 0);
            continue;
        }
        formats.truncate(if read.is_ok() { count } else { 0 });
        return formats;
    }
}

pub fn register(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

pub fn wide(page: u32, narrow: &[u8]) -> Option<String> {
    i32::try_from(narrow.len()).ok()?;
    let needed = unsafe { MultiByteToWideChar(page, MB_ERR_INVALID_CHARS, narrow, None) };
    let mut units = vec![0; usize::try_from(needed).ok().filter(|needed| *needed > 0)?];
    let written = unsafe { MultiByteToWideChar(page, MB_ERR_INVALID_CHARS, narrow, Some(&mut units)) };
    let written = usize::try_from(written).ok().filter(|written| (1..=units.len()).contains(written))?;
    Some(String::from_utf16_lossy(&units[..written]))
}
