use gpui::{App, DispatchPhase, MouseDownEvent, Window};
#[cfg(test)]
use std::cell::Cell;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
thread_local! {
    static RECEIVED: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
}

pub fn received() {
    #[cfg(target_os = "linux")]
    {
        super::activation::heard();
        linux::heard();
    }
    #[cfg(target_os = "windows")]
    windows::received();
    #[cfg(test)]
    if let Some(received) = RECEIVED.get() {
        received();
    }
}

fn captured<E>(_: &E, phase: DispatchPhase, _: &mut Window, _: &mut App) {
    if phase.capture() {
        received();
    }
}

pub fn listen(window: &mut Window) {
    window.on_mouse_event(captured::<MouseDownEvent>);
}

pub fn watch(cx: &mut App) {
    #[cfg(target_os = "linux")]
    linux::started();
    #[cfg(target_os = "windows")]
    windows::received();
    cx.intercept_keystrokes(|_, _, _| received()).detach();
}

#[cfg(test)]
pub fn observe(received: extern "C" fn()) {
    RECEIVED.set(Some(received));
}
