mod activity;
mod dispatcher;
mod display;
mod fonts;
#[allow(dead_code)]
#[path = "../../src/ime.rs"]
mod ime;
mod input;
mod keyboard;
mod keys;
mod layers;
mod motion;
mod pacing;
mod pipeline_file;
mod platform;
mod signal;
mod text_input;
mod window;

pub use activity::{app, cache_path, end, init, install_stamp, pause_particles};
pub use fonts::open_missing_fonts;
pub use layers::system_layer_mode;
pub use ndk::trace;
pub use signal::on_timer;

use gpui::{Platform, PlatformTextSystem};
use std::{rc::Rc, sync::Arc};

thread_local! {
    static PROTECTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FRAME: std::cell::Cell<Option<fn(u32)>> = const { std::cell::Cell::new(None) };
    static TOUCH: std::cell::Cell<Option<fn(&mut gpui::TouchEvent)>> = const { std::cell::Cell::new(None) };
}

pub fn observe_frames(observer: Option<fn(u32)>) {
    FRAME.set(observer);
}

fn requested(reason: u32) {
    if let Some(observer) = FRAME.get() { observer(reason); }
}

pub fn observe_touch(observer: fn(&mut gpui::TouchEvent)) {
    TOUCH.set(Some(observer));
}

pub fn current_platform(_headless: bool) -> Rc<dyn Platform> {
    Rc::new(platform::AndroidPlatform::new())
}

pub fn current_text_system() -> Arc<dyn PlatformTextSystem> {
    fonts::system()
}

pub fn protect(excluded: bool) -> bool {
    use android_activity::WindowManagerFlags as Flags;
    PROTECTED.set(excluded);
    let (add, remove) = if excluded { (Flags::SECURE, Flags::empty()) } else { (Flags::empty(), Flags::SECURE) };
    app().set_window_flags(add, remove);
    true
}
