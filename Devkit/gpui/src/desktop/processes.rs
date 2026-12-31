use safer_ffi::prelude::*;
use std::{cell::RefCell, path::Path};
use winsafe::{DwmAttr, EnumWindows, HPROCESS, HVERSIONINFO, HWND, RECT, co};

const STILL_ACTIVE: u32 = 259;
const FRAME: &str = "ApplicationFrameWindow";

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LoomProcessWindow {
    handle: u64,
    process: u32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    enabled: bool,
    visible: bool,
    cloaked: bool,
    tool: bool,
    topmost: bool,
    top_level: bool,
    minimized: bool,
    last_active: bool,
    owned: bool,
    app: bool,
}

struct Listed {
    described: LoomProcessWindow,
    class: Option<String>,
}

thread_local! {
    static WINDOWS: RefCell<Vec<Listed>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn handle(window: &HWND) -> u64 {
    window.ptr() as u64
}

fn describe(window: &HWND) -> LoomProcessWindow {
    let last = window.GetAncestor(co::GA::ROOTOWNER).and_then(|owner| owner.GetLastActivePopup());
    let frame = match window.DwmGetWindowAttribute(co::DWMWA::EXTENDED_FRAME_BOUNDS) {
        Ok(DwmAttr::ExtendedFrameBounds(frame)) => frame,
        _ => RECT::default(),
    };
    LoomProcessWindow {
        handle: handle(window),
        process: window.GetWindowThreadProcessId().1,
        left: frame.left,
        top: frame.top,
        right: frame.right,
        bottom: frame.bottom,
        enabled: window.IsWindowEnabled(),
        visible: window.IsWindowVisible(),
        cloaked: matches!(window.DwmGetWindowAttribute(co::DWMWA::CLOAKED), Ok(DwmAttr::Cloaked(state)) if state.raw() != 0),
        tool: window.style_ex().has(co::WS_EX::TOOLWINDOW),
        topmost: window.style_ex().has(co::WS_EX::TOPMOST),
        top_level: window.GetAncestor(co::GA::ROOT).is_some_and(|root| root == *window),
        minimized: window.IsIconic(),
        last_active: last.is_some_and(|last| last == *window),
        owned: window.GetWindow(co::GW::OWNER).is_ok(),
        app: window.style_ex().has(co::WS_EX::APPWINDOW),
    }
}

pub(super) fn find(handle: u64) -> Option<HWND> {
    let mut found = None;
    let _ = EnumWindows(|window| {
        if self::handle(&window) == handle {
            found = Some(window);
        }
        found.is_none()
    });
    found
}

fn start(process: &HPROCESS) -> Option<i64> {
    if process.GetExitCodeProcess().ok()? != STILL_ACTIVE {
        return None;
    }
    let created = process.GetProcessTimes().ok()?.0;
    Some(i64::from(created.dwHighDateTime) << 32 | i64::from(created.dwLowDateTime))
}

fn description(path: &str) -> Option<String> {
    let info = HVERSIONINFO::GetFileVersionInfo(path).ok()?;
    let language = *info.langs_and_cps().ok()?.first()?;
    let text = info.str_val(language, "FileDescription").ok()?;
    Some(text.trim_end_matches('\0').trim().to_owned()).filter(|text| !text.is_empty())
}

fn name(process: &HPROCESS) -> Option<String> {
    let path = process.QueryFullProcessImageName(co::PROCESS_NAME::WIN32).ok()?;
    description(&path).or_else(|| Some(Path::new(&path).file_stem()?.to_string_lossy().into_owned()))
}

fn open(process: u32) -> Option<impl std::ops::Deref<Target = HPROCESS>> {
    HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, process).ok()
}

fn tell(text: Option<String>, found: extern "C" fn(char_p::Raw)) {
    if let Some(text) = text.filter(|text| !text.is_empty()).and_then(|text| char_p::Box::try_from(text).ok()) {
        found(text.as_ref().into());
    }
}

fn running(process: u32) -> Option<(i64, Option<String>)> {
    let process = open(process)?;
    Some((start(&process)?, name(&process)))
}

#[ffi_export]
pub fn loom_process_start(process: u32, found: extern "C" fn(char_p::Raw)) -> i64 {
    let Some((started, name)) = running(process) else { return -1 };
    tell(name, found);
    started
}

#[ffi_export]
pub fn loom_process_app(process: u32, found: extern "C" fn(char_p::Raw)) {
    tell(open(process).and_then(|process| loom_win32_shell::process_app(process.ptr() as u64)), found);
}

fn list(is_wanted: impl Fn(&HWND) -> bool) -> u32 {
    let mut windows = Vec::new();
    let _ = EnumWindows(|window| {
        if is_wanted(&window) {
            windows.push(Listed { described: describe(&window), class: window.GetClassName().ok() });
        }
        true
    });
    let count = windows.len() as u32;
    WINDOWS.set(windows);
    count
}

#[ffi_export]
pub fn loom_process_windows(process: u32) -> u32 {
    list(|window| window.GetWindowThreadProcessId().1 == process)
}

#[ffi_export]
pub fn loom_process_visible_windows() -> u32 {
    list(HWND::IsWindowVisible)
}

#[ffi_export]
pub fn loom_process_window(index: u32) -> LoomProcessWindow {
    WINDOWS.with_borrow(|windows| windows.get(index as usize).map(|listed| listed.described).unwrap_or_default())
}

#[ffi_export]
pub fn loom_process_window_class(index: u32, found: extern "C" fn(char_p::Raw)) {
    tell(WINDOWS.with_borrow(|windows| windows.get(index as usize).and_then(|listed| listed.class.clone())), found);
}

#[ffi_export]
pub fn loom_process_find_window(window: u64) -> LoomProcessWindow {
    find(window).map(|window| describe(&window)).unwrap_or_default()
}

#[ffi_export]
pub fn loom_process_foreground() -> LoomProcessWindow {
    HWND::GetForegroundWindow().map(|window| describe(&window)).unwrap_or_default()
}

fn display_name(frame: Option<String>, fallback: u32) -> Option<String> {
    frame.filter(|title| !title.is_empty()).or_else(|| {
        if fallback == 0 { None } else { running(fallback)?.1 }
    })
}

#[ffi_export]
pub fn loom_process_frame_title(window: u64, fallback: u32, found: extern "C" fn(char_p::Raw)) {
    let framed = find(window).filter(|window| window.GetClassName().is_ok_and(|class| class == FRAME));
    let frame = framed.map(|window| loom_win32_shell::window_title(handle(&window)));
    tell(display_name(frame, fallback), found);
}

#[ffi_export]
pub fn loom_process_window_title(window: u64, found: extern "C" fn(char_p::Raw)) {
    tell(Some(loom_win32_shell::window_title(window)), found);
}

#[ffi_export]
pub fn loom_process_window_app(window: u64, found: extern "C" fn(char_p::Raw)) {
    tell(loom_win32_shell::window_app(window).ok(), found);
}

#[ffi_export]
pub fn loom_process_restore(window: u64) -> bool {
    find(window).is_some_and(|window| window.ShowWindowAsync(co::SW::RESTORE).is_ok())
}

#[ffi_export]
pub fn loom_process_focus(window: u64) -> bool {
    find(window).is_some_and(|window| window.SetForegroundWindow())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{process, sync::mpsc, thread};
    use winsafe::{
        HPROCESSLIST, HwndPlace, POINT, PostQuitMessage, SIZE,
        gui::{WindowMain, WindowMainOpts},
        prelude::*,
    };

    #[test]
    fn only_a_running_process_has_a_start() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NAMES: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn named(_: char_p::Raw) {
            NAMES.fetch_add(1, Ordering::Relaxed);
        }
        let own = loom_process_start(process::id(), named);
        assert!(own > 0);
        assert_eq!(own, loom_process_start(process::id(), named));
        assert_eq!((loom_process_start(0, named), loom_process_start(u32::MAX, named)), (-1, -1));
        assert_eq!(NAMES.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn only_window_details_fall_back_to_the_running_program() {
        let own = process::id();
        let name = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(display_name(Some("frame".into()), own).as_deref(), Some("frame"));
        assert_eq!(display_name(Some(String::new()), own), Some(name.clone()));
        assert_eq!(display_name(None, own), Some(name));
        assert_eq!(display_name(None, 0), None);
        assert_eq!(display_name(None, u32::MAX), None);
    }

    #[test]
    fn a_program_is_named_by_its_description_or_its_file() {
        let own = open(process::id()).and_then(|process| name(&process)).unwrap();
        assert_eq!(own, std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy());
        let shell = std::env::var("ComSpec").unwrap();
        assert!(description(&shell).is_some_and(|name| !name.contains('\0') && !name.eq_ignore_ascii_case("cmd")));
        assert_eq!(description("C:\\loom-missing.exe"), None);
    }

    #[test]
    fn a_missing_window_is_neither_restored_nor_focused() {
        assert!(!loom_process_restore(0) && !loom_process_focus(0));
        assert!(!loom_process_restore(u64::MAX) && !loom_process_focus(u64::MAX));
        assert_eq!(loom_process_window(u32::MAX).handle, 0);
        assert_eq!(loom_process_find_window(u64::MAX).handle, 0);
    }

    #[test]
    fn a_window_that_hangs_is_described_at_once() {
        let (opened, windows) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let owner = thread::spawn(move || {
            let window = WindowMain::new(WindowMainOpts { title: "Loom 👋", style: co::WS::POPUP, size: (300, 200), ..Default::default() });
            let created = window.clone();
            window.on().wm_create(move |_| {
                opened.send(handle(created.hwnd())).unwrap();
                _ = released.recv();
                PostQuitMessage(0);
                Ok(0)
            });
            window.run_main(Some(co::SW::HIDE)).unwrap();
        });
        let window = windows.recv().unwrap();
        let found = loom_process_find_window(window);
        let texts = (loom_win32_shell::window_title(window), loom_win32_shell::window_app(window).unwrap());
        drop(release);
        owner.join().unwrap();
        assert_eq!((found.handle, found.process), (window, process::id()));
        assert!(found.top_level && !found.visible && !found.topmost);
        assert_eq!(texts, ("Loom 👋".into(), String::new()));
        assert_eq!(loom_process_find_window(window).handle, 0);
        assert_eq!(loom_win32_shell::window_title(window), "");
    }

    #[test]
    fn only_packaged_programs_have_an_app_id() {
        let app = |id| open(id).and_then(|process| loom_win32_shell::process_app(process.ptr() as u64));
        let mut running = HPROCESSLIST::CreateToolhelp32Snapshot(co::TH32CS::SNAPPROCESS, None).unwrap();
        let packaged: Vec<_> = running.iter_processes().filter_map(|entry| app(entry.unwrap().th32ProcessID)).collect();
        assert!(packaged.iter().all(|id| id.contains('!')));
        assert_eq!(app(process::id()), None);
    }

    #[test]
    fn listed_windows_belong_to_the_process_and_can_be_found() {
        let mut owner = 0;
        EnumWindows(|window| {
            owner = window.GetWindowThreadProcessId().1;
            owner == 0
        })
        .ok();
        for index in 0..loom_process_windows(owner) {
            let window = loom_process_window(index);
            assert!(window.process == owner && window.top_level && window.handle != 0);
        }
        for index in 0..loom_process_visible_windows() {
            assert_ne!(loom_process_window(index).handle, 0);
        }
    }

    #[test]
    fn a_visible_window_is_listed_with_its_class_owner_and_style() {
        let (opened, windows) = mpsc::channel();
        let owner = thread::spawn(move || {
            let window = WindowMain::new(WindowMainOpts {
                class_name: "LoomListedWindow",
                title: "Loom listed",
                style: co::WS::POPUP,
                ex_style: co::WS_EX::NOACTIVATE | co::WS_EX::APPWINDOW,
                size: (300, 200),
                ..Default::default()
            });
            let (created, disabled) = (window.clone(), window.clone());
            window.on().wm_create(move |_| {
                let place = co::SWP::NOSIZE | co::SWP::NOACTIVATE;
                created.hwnd().SetWindowPos(HwndPlace::None, POINT::with(-4000, -4000), SIZE::with(0, 0), place)?;
                opened.send(handle(created.hwnd())).unwrap();
                Ok(0)
            });
            window.on().wm_enable(move |_| Ok(disabled.hwnd().DestroyWindow()?));
            window.run_main(Some(co::SW::SHOWNOACTIVATE)).unwrap();
        });
        let window = windows.recv().unwrap();
        let found = find(window).unwrap();
        found.ShowWindow(co::SW::SHOWNOACTIVATE);
        let shown = found.IsWindowVisible();
        let class = |index: u32| WINDOWS.with_borrow(|windows| windows[index as usize].class.clone());
        let listed = (0..loom_process_visible_windows()).find(|index| loom_process_window(*index).handle == window);
        let described = listed.map(|index| (loom_process_window(index), class(index)));
        found.EnableWindow(false);
        owner.join().unwrap();
        if !shown {
            println!("skipped: a window is never visible without a visible desktop");
            return;
        }
        let (described, class) = described.unwrap();
        assert!(described.visible && !described.owned && described.app);
        assert_eq!(class.as_deref(), Some("LoomListedWindow"));
    }
}
