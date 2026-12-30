use super::panes;
use futures::{StreamExt, channel::mpsc};
use gpui::{App, Bounds, Pixels, Window};
use safer_ffi::prelude::*;
use std::{
    cell::Cell,
    sync::{LazyLock, Mutex, PoisonError},
    time::Duration,
};

mod wayland;
mod x11;

const SETTLE: Duration = Duration::from_millis(100);

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomArea {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomMonitor {
    bounds: LoomArea,
    work: LoomArea,
    scale: f64,
    refresh: f64,
    primary: bool,
}

impl From<Bounds<Pixels>> for LoomArea {
    fn from(Bounds { origin, size }: Bounds<Pixels>) -> Self {
        Self { x: origin.x.into(), y: origin.y.into(), width: size.width.into(), height: size.height.into() }
    }
}

type Named = (String, LoomMonitor);

enum Session {
    Wayland(wayland::Outputs),
    X11(x11::Screen),
}

type Changes = mpsc::UnboundedSender<()>;

struct Watched {
    session: Session,
    changes: Option<mpsc::UnboundedReceiver<()>>,
}

pub static FRONT: Mutex<LoomArea> = Mutex::new(LoomArea { x: 0., y: 0., width: 0., height: 0. });
static WATCHED: LazyLock<Mutex<Option<Watched>>> = LazyLock::new(|| Mutex::new(connect()));

thread_local! {
    static CHANGED: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
}

fn connect() -> Option<Watched> {
    let (sender, changes) = mpsc::unbounded();
    let session = match wayland::connect(sender.clone()) {
        Some(outputs) => Session::Wayland(outputs),
        None => Session::X11(x11::connect(sender)?),
    };
    Some(Watched { session, changes: Some(changes) })
}

fn watched<T>(f: impl FnOnce(&mut Watched) -> T) -> Option<T> {
    WATCHED.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(f)
}

fn monitors() -> Vec<Named> {
    watched(|w| match &mut w.session {
        Session::Wayland(outputs) => outputs.monitors(),
        Session::X11(screen) => screen.monitors().unwrap_or_default(),
    })
    .unwrap_or_default()
}

pub fn watch(cx: &mut App) {
    let Some(changed) = CHANGED.get() else { return };
    let Some(mut changes) = watched(|w| w.changes.take()).flatten() else { return };
    cx.spawn(async move |cx| {
        while changes.next().await.is_some() {
            cx.background_executor().timer(SETTLE).await;
            while changes.try_recv().is_ok() {}
            changed();
        }
    })
    .detach();
}

pub fn follow(pane: u32, window: &Window, cx: &App) {
    if panes::is_front(pane) {
        let changed = update_scale(window);
        name_front(window, cx, changed);
    }
}

pub fn bounds_changed(pane: u32, window: &Window, cx: &App) {
    if panes::is_front(pane) && update_scale(window) {
        name_front(window, cx, true);
    }
}

fn update_scale(window: &Window) -> bool {
    CHANGED.get().is_some() && watched(|w| match &mut w.session {
        Session::X11(screen) => screen.set_scale(window.scale_factor(), window.content_scale()),
        Session::Wayland(_) => false,
    }) == Some(true)
}

fn name_front(window: &Window, cx: &App, changed: bool) {
    if let Some(display) = window.display(cx) {
        *FRONT.lock().unwrap_or_else(PoisonError::into_inner) = display.bounds().into();
    }
    if changed && let Some(notify) = CHANGED.get() {
        notify();
    }
}

#[cfg(all(test, feature = "capture"))]
#[test]
#[ignore = "requires a private X11 server and GPUI_TEST_ISOLATED_DISPLAY=$DISPLAY"]
fn the_host_can_read_the_new_scale_during_notification() {
    use gpui::{AppContext, TestAppContext};
    assert_eq!(std::env::var("GPUI_TEST_ISOLATED_DISPLAY").unwrap(), std::env::var("DISPLAY").unwrap());
    thread_local! { static TOLD: Cell<Vec<f64>> = const { Cell::new(Vec::new()) }; }
    extern "C" fn changed() {
        let mut told = TOLD.take();
        if loom_monitors_front().width > 0. {
            told.extend(monitors().first().map(|(_, monitor)| monitor.scale));
        }
        TOLD.set(told);
    }
    use x11rb::{connection::Connection, protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode}, wrapper::ConnectionExt as _};
    let (writer, index) = x11rb::rust_connection::RustConnection::connect(None).unwrap();
    let root = writer.setup().roots[index].root;
    let property = AtomEnum::RESOURCE_MANAGER;
    let saved = writer.get_property(false, root, property, AtomEnum::STRING, 0, u32::MAX).unwrap().reply().unwrap();
    let set = |data: &[u8]| writer.change_property8(PropMode::REPLACE, root, property, AtomEnum::STRING, data).unwrap().check().unwrap();
    let use_xft = std::env::var_os("GPUI_X11_SCALE_FACTOR").is_none();
    if use_xft {
        set(b"Xft.dpi: 172.8\n");
    }
    let mut cx = TestAppContext::single();
    let handle = cx.add_window(|_, _| gpui::Empty);
    assert!(loom_monitors_observe(changed));
    let initial = monitors()[0].1.scale;
    cx.update_window(handle.into(), |_, window, cx| {
        let pane = panes::front_id();
        if use_xft {
            let start = monitors();
            assert_eq!(initial, 172.8 / 96.);
            let apply = |dpi: f32, zoom: f32, window: &mut Window, cx: &mut App| {
                window.set_content_scale(zoom, cx);
                window.set_scale_factor(dpi / 96. * zoom);
                bounds_changed(pane, window, cx);
            };
            window.set_content_scale(1.25, cx);
            window.set_scale_factor(172.8_f32 / 96. * 1.25);
            follow(pane, window, cx);
            apply(172.8, 1., window, cx);
            let startup = TOLD.take();
            let unzoomed = monitors();
            set(b"Xft.dpi: 96\n");
            apply(96., 1.2, window, cx);
            let physical = monitors();
            set(b"Xft.dpi: 168.5\n");
            assert_eq!(monitors(), physical);
            apply(168.5, 1.2, window, cx);
            let zoomed = monitors();
            apply(168.5, 1., window, cx);
            let transition = TOLD.take();
            if saved.type_ == x11rb::NONE {
                writer.delete_property(root, property.into()).unwrap().check().unwrap();
            } else {
                set(&saved.value);
            }
            assert_eq!((startup, transition), (vec![], vec![1., 168.5 / 96.]));
            assert_eq!(unzoomed, start);
            assert_eq!(monitors(), zoomed);
            for layout in [&start, &zoomed] {
                assert_eq!(layout.len(), physical.len());
                for ((_, before), (_, after)) in physical.iter().zip(layout) {
                    let logical = |rect: LoomArea| LoomArea {
                        x: rect.x / after.scale, y: rect.y / after.scale,
                        width: rect.width / after.scale, height: rect.height / after.scale,
                    };
                    assert_eq!(after.bounds, logical(before.bounds));
                    assert_eq!(after.work, logical(before.work));
                }
            }
        }
        window.set_content_scale(0.85, cx);
        window.set_scale_factor(1.5 * 0.85);
        follow(pane, window, cx);
        window.set_content_scale(0.9, cx);
        window.set_scale_factor(1.5 * 0.9);
        bounds_changed(pane, window, cx);
        window.set_scale_factor(3. * 0.9);
        bounds_changed(pane, window, cx);
        follow(pane, window, cx);
    }).unwrap();
    CHANGED.set(None);
    let expected: &[f64] = if initial == 1.5 { &[3.] } else { &[1.5, 3.] };
    assert_eq!(TOLD.take(), expected);
}

#[ffi_export]
pub fn loom_monitors_front() -> LoomArea {
    *FRONT.lock().unwrap_or_else(PoisonError::into_inner)
}

#[ffi_export]
pub fn loom_monitors_observe(changed: extern "C" fn()) -> bool {
    CHANGED.set(Some(changed));
    watched(|_| ()).is_some()
}

#[ffi_export]
pub fn loom_monitors_list(monitor: extern "C" fn(char_p::Raw, LoomMonitor)) {
    for (name, value) in monitors() {
        if let Ok(name) = char_p::Box::try_from(name) {
            monitor(name.as_ref().into(), value);
        }
    }
}
