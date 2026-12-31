use super::{
    panes,
    place::{self, LoomWindowPlace, SCREENS, Screen},
};
use display_info::DisplayInfo;
use gpui::{App, DisplayId, point, px};
use safer_ffi::prelude::*;
use std::{cell::Cell, time::Duration};
use winsafe::{DEVMODE, EnumDisplayDevices, EnumDisplaySettings, GmidxEnum, HDC, HMONITOR, HWND, MONITORINFOEX, POINT, RECT, co, prelude::*};

const SETTLE: Duration = Duration::from_millis(100);

thread_local! {
    static CHANGED: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
    static BURST: Cell<u64> = const { Cell::new(0) };
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomDisplay {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
    dpi: u32,
    refresh: u32,
    device: i32,
    primary: bool,
    active: bool,
}

fn path(device: &str) -> String {
    EnumDisplayDevices(Some(device), Some(co::EDD::GET_DEVICE_INTERFACE_NAME))
        .map_while(Result::ok)
        .map(|monitor| monitor.DeviceID())
        .find(|path| !path.is_empty())
        .unwrap_or_else(|| device.to_owned())
}

fn number(device: &str) -> Option<usize> {
    EnumDisplayDevices(None, None).map_while(Result::ok).position(|listed| listed.DeviceName() == device)
}

fn refresh(device: &str) -> u32 {
    let mut mode = DEVMODE::default();
    match EnumDisplaySettings(Some(device), GmidxEnum::Enum(co::ENUM_SETTINGS::CURRENT), &mut mode) {
        Ok(true) => mode.dmDisplayFrequency,
        _ => 0,
    }
}

fn dpi(bounds: RECT) -> u32 {
    let center = (bounds.left.midpoint(bounds.right), bounds.top.midpoint(bounds.bottom));
    DisplayInfo::from_point(center.0, center.1).map_or(0, |info| (info.scale_factor * 96.).round() as u32)
}

fn describe(info: &MONITORINFOEX, active: bool) -> (String, LoomDisplay) {
    let device = info.szDevice();
    let (bounds, work) = (info.rcMonitor, info.rcWork);
    let display = LoomDisplay {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
        work_left: work.left,
        work_top: work.top,
        work_right: work.right,
        work_bottom: work.bottom,
        dpi: dpi(bounds),
        refresh: refresh(&device),
        device: number(&device).map_or(-1, |place| place as i32),
        primary: info.dwFlags == co::MONITORINFOF::PRIMARY,
        active,
    };
    (path(&device), display)
}

fn monitors() -> Vec<HMONITOR> {
    let mut monitors = Vec::new();
    let listed = HDC::NULL.EnumDisplayMonitors(None, |monitor, _, _| {
        monitors.push(monitor);
        true
    });
    if listed.is_ok() { monitors } else { Vec::new() }
}

pub(super) fn name(device: u32) -> Option<String> {
    EnumDisplayDevices(None, None).map_while(Result::ok).nth(device as usize).map(|listed| listed.DeviceName())
}

pub(super) fn bounds(name: &str) -> Option<RECT> {
    let mut infos = monitors().into_iter().filter_map(|monitor| monitor.GetMonitorInfo().ok());
    infos.find(|info| info.szDevice() == name).map(|info| info.rcMonitor)
}

fn displays() -> Vec<(String, LoomDisplay)> {
    let active = HWND::GetForegroundWindow().map(|window| window.MonitorFromWindow(co::MONITOR::DEFAULTTONEAREST));
    monitors()
        .iter()
        .filter_map(|monitor| monitor.GetMonitorInfo().ok().map(|info| describe(&info, active.as_ref() == Some(monitor))))
        .collect()
}

fn tell_windows(cx: &mut App) {
    for handle in panes::windows() {
        let _ = handle.update(cx, |_, window, cx| {
            panes::enter(window);
            place::tell_work_area(panes::current(), window, cx);
            place::moved(window, cx);
        });
    }
}

pub fn watch(cx: &mut App) {
    cx.observe_displays(|_, cx| {
        let burst = BURST.get() + 1;
        BURST.set(burst);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SETTLE).await;
            if BURST.get() == burst
                && let Some(changed) = CHANGED.get()
            {
                changed();
                cx.update(tell_windows);
            }
        })
        .detach();
    })
    .detach();
}

#[ffi_export]
pub fn loom_displays_observe(changed: extern "C" fn()) {
    CHANGED.set(Some(changed));
}

#[ffi_export]
pub fn loom_displays_reset() {
    SCREENS.take();
}

#[ffi_export]
pub fn loom_displays_place(left: i32, top: i32, scale: f32, frame: LoomWindowPlace, work: LoomWindowPlace) {
    let monitor = HMONITOR::MonitorFromPoint(POINT { x: left, y: top }, co::MONITOR::DEFAULTTONULL);
    if let (Some(frame), Some(work)) = (frame.bounds(), work.bounds())
        && monitor != HMONITOR::NULL
        && scale > 0.
    {
        let offset = point(px(left as f32 / scale), px(top as f32 / scale)) - frame.origin;
        SCREENS.with_borrow_mut(|screens| screens.push(Screen { id: DisplayId::new(monitor.ptr() as u64), frame, work, offset }));
    }
}

fn listed(monitors: Vec<(String, LoomDisplay)>, device_order: bool) -> Vec<Option<(String, LoomDisplay)>> {
    if !device_order {
        return monitors.into_iter().map(Some).collect();
    }
    let mut devices = Vec::new();
    for (path, display) in monitors {
        if let Ok(index) = usize::try_from(display.device) {
            devices.resize_with(devices.len().max(index + 1), || None);
            devices[index] = Some((path, display));
        }
    }
    devices
}

#[ffi_export]
pub fn loom_displays_list(device_order: bool, display: extern "C" fn(Option<char_p::Raw>, LoomDisplay)) {
    for entry in listed(displays(), device_order) {
        let Some((path, value)) = entry else {
            display(None, LoomDisplay::default());
            continue;
        };
        if let Ok(path) = char_p::Box::try_from(path) {
            display(Some(path.as_ref().into()), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::window::screen_view;
    use gpui::{Bounds, Pixels, TestAppContext, size};
    use std::{cell::RefCell, sync::mpsc, thread};
    use winsafe::SetLastError;

    fn area(x: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(0.)), size(px(width), px(height)))
    }

    #[test]
    fn every_window_learns_its_work_area_and_corner_once_the_app_has_arranged_the_screens() {
        thread_local! {
            static AREAS: RefCell<Vec<(u32, [f32; 3])>> = const { RefCell::new(Vec::new()) };
            static CORNERS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
        }
        extern "C" fn told(id: u32, area: LoomWindowPlace) {
            AREAS.with_borrow_mut(|areas| areas.push((id, [area.x, area.width, area.height])));
        }
        extern "C" fn moved(x: f32, _: f32) {
            CORNERS.with_borrow_mut(|corners| corners.push(x));
        }
        fn arrange(x: f32, width: f32, height: f32) {
            let (frame, work) = (area(x, width, height), area(x, width, height - 40.));
            SCREENS.set(vec![Screen { id: DisplayId::new(1), frame, work, offset: point(px(-x), px(0.)) }]);
        }
        extern "C" fn changed() {
            arrange(2560., 1280., 720.);
        }
        place::loom_host_on_work_area(told);
        place::loom_host_on_corner(moved);
        loom_displays_observe(changed);
        arrange(1920., 1920., 1080.);
        let mut cx = TestAppContext::builder().with_text_system(gpui_platform::current_text_system()).build();
        cx.update(watch);
        let windows = [0, 1].map(|_| cx.open_window(size(px(480.), px(320.)), screen_view));
        assert_eq!(AREAS.take(), [0, 1].map(|id| (id, [1920., 1920., 1040.])));
        for window in windows {
            window.update(&mut cx, |_, window, cx| {
                panes::enter(window);
                place::moved(window, cx);
            }).unwrap();
        }
        let corners = CORNERS.take();
        cx.platform().simulate_display_added(DisplayId::new(2), None);
        cx.advance_clock(SETTLE);
        cx.run_until_parked();
        assert_eq!(AREAS.take(), [0, 1].map(|id| (id, [2560., 1280., 680.])));
        assert_eq!(corners.len(), 2);
        assert_eq!(CORNERS.take(), corners.iter().map(|x| x + 640.).collect::<Vec<_>>());
        SCREENS.take();
    }

    #[test]
    fn a_device_without_monitors_is_named_after_an_unrelated_error() {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            SetLastError(co::ERROR::ACCESS_DENIED);
            sender.send(path("no such display")).unwrap();
        });
        assert_eq!(receiver.recv_timeout(Duration::from_secs(5)).as_deref(), Ok("no such display"));
    }

    #[test]
    fn display_devices_keep_gaps_and_the_last_monitor_at_each_number() {
        let monitor = |name: &str, device| (name.to_owned(), LoomDisplay { device, ..Default::default() });
        let unnumbered = monitor("WinDisc", -1);
        assert!(listed(vec![unnumbered.clone()], true).is_empty());
        let monitors = vec![monitor("old", 2), unnumbered, monitor("first", 0), monitor("last", 2)];
        assert_eq!(listed(monitors.clone(), false).into_iter().flatten().collect::<Vec<_>>(), monitors);
        let devices = listed(monitors, true);
        assert_eq!(devices, [Some(monitor("first", 0)), None, Some(monitor("last", 2))]);
    }

    #[test]
    fn every_monitor_has_the_number_of_its_display_device() {
        let monitors = displays();
        let count = monitors.iter().filter(|(path, _)| path != "WinDisc").count();
        let devices = listed(monitors, true);
        assert_eq!(devices.iter().flatten().count(), count);
        for (index, entry) in devices.into_iter().enumerate() {
            let Some((path, _)) = entry else { continue };
            let device = EnumDisplayDevices(None, None).nth(index).unwrap().unwrap();
            assert!(device.StateFlags.has(co::DISPLAY_DEVICE::ATTACHED_TO_DESKTOP));
            let name = device.DeviceName();
            let mut attached = EnumDisplayDevices(Some(&name), Some(co::EDD::GET_DEVICE_INTERFACE_NAME)).map_while(Result::ok);
            assert!(path == name || attached.any(|monitor| monitor.DeviceID() == path));
        }
    }

    #[test]
    fn the_session_has_one_primary_display_with_usable_values() {
        let found = displays();
        println!("{found:#?}");
        assert_eq!(found.iter().filter(|(_, display)| display.primary).count(), 1);
        for (path, display) in &found {
            assert!(!path.is_empty());
            assert!(display.right > display.left && display.bottom > display.top);
            assert!(display.work_left >= display.left && display.work_right <= display.right);
            assert!(display.work_top >= display.top && display.work_bottom <= display.bottom);
            assert!(display.dpi >= 96);
            if path == "WinDisc" {
                continue;
            }
            let bounds = name(u32::try_from(display.device).expect(path)).and_then(|name| bounds(&name)).unwrap();
            assert_eq!(
                (bounds.left, bounds.top, bounds.right, bounds.bottom),
                (display.left, display.top, display.right, display.bottom)
            );
        }
        assert!(name(u32::MAX).is_none() && bounds("no such display").is_none());
    }
}
