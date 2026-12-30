mod fling;
mod gpu;
mod ime;
mod stage;
mod text;
mod touch;

extern crate loom_bridge as _;

use fling::FlingState;
use touch::{TouchAction, TouchOutcome, TouchSample, TouchTracker};

use android_activity::{
    AndroidApp, InputStatus, MainEvent, PollEvent,
    input::{InputEvent, KeyAction, Keycode, MotionAction},
};
use safer_ffi::prelude::*;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn loom_android_start() -> bool;
    fn loom_android_frame(w: f32, h: f32, scale: f32, time: f64);
    fn loom_android_tap(x: f32, y: f32, clicks: u32);
    fn loom_android_hold_delay(x: f32, y: f32) -> f64;
    fn loom_android_hold(x: f32, y: f32);
    fn loom_android_scroll(x: f32, y: f32, dx: f32, dy: f32) -> bool;
    fn loom_android_back(release: bool) -> bool;
    fn loom_android_ime_batch(session: u64, begin: bool, seq: u64) -> bool;
    fn loom_android_ime_compose(session: u64, cursor: i32, seq: u64) -> bool;
    fn loom_android_ime_commit(session: u64, cursor: i32, seq: u64) -> bool;
    fn loom_android_ime_compose_region(session: u64, start: i32, end: i32, seq: u64) -> bool;
    fn loom_android_ime_finish_compose(session: u64, seq: u64) -> bool;
    fn loom_android_ime_selection(session: u64, start: i32, end: i32, seq: u64) -> bool;
    fn loom_android_ime_replace(session: u64, start: i32, end: i32, cursor: i32, seq: u64) -> bool;
    fn loom_android_ime_delete(session: u64, before: i32, after: i32, code_points: bool, seq: u64) -> bool;
    fn loom_android_ime_action(session: u64, action: u32, seq: u64) -> bool;
    fn loom_android_ime_dismiss(session: u64, seq: u64);
    fn loom_android_stop();
}

#[ffi_export]
pub fn loom_android_log(text: char_p::Ref<'_>) {
    let message = text.to_str();
    log::info!("Swift {message}");
    if message.starts_with("submit ") {
        ime::notify_action(message);
    }
}

thread_local! {static WAKE:Cell<Option<Instant>>=const{Cell::new(None)};}
#[unsafe(no_mangle)]
pub extern "C" fn loom_host_wake(seconds: f64, _reason: u32) {
    let when = Instant::now() + Duration::from_secs_f64(seconds.clamp(0., 86400.));
    WAKE.set(Some(WAKE.get().map_or(when, |old| old.min(when))));
}
#[unsafe(no_mangle)]
pub extern "C" fn loom_host_pace(seconds: f64) {
    loom_host_wake(seconds, 0)
}
#[unsafe(no_mangle)]
pub extern "C" fn loom_host_redraw(_reason: u32) {
    loom_host_wake(0., 0)
}

fn prepare(app: &AndroidApp) -> std::io::Result<()> {
    let assets = app.asset_manager();
    let (archive, folder) = if let Some(asset) = assets.open(c"demo.tar") {
        (asset, "demo")
    } else if let Some(asset) = assets.open(c"settings.tar") {
        (asset, "settings")
    } else {
        return Err(std::io::Error::other("missing demo.tar or settings.tar"));
    };
    let root = app
        .internal_data_path()
        .ok_or_else(|| std::io::Error::other("no internal storage"))?
        .join(folder);
    tar::Archive::new(archive).unpack(&root)?;
    std::env::set_current_dir(root)
}

fn input(app: &AndroidApp, scale: f32, start: Instant, touch: &mut TouchTracker, fling: &mut FlingState) {
    let Ok(mut events) = app.input_events_iter() else {
        return;
    };
    while events.next(|event| {
        if let InputEvent::KeyEvent(key) = event {
            if key.key_code() == Keycode::Back
                && unsafe { loom_android_back(key.action() == KeyAction::Up) }
            {
                loom_host_redraw(0);
                return InputStatus::Handled;
            }
            if key.action() == KeyAction::Down {
                let action = match key.key_code() {
                    Keycode::Enter | Keycode::NumpadEnter => Some(100),
                    Keycode::Del => Some(101),
                    Keycode::ForwardDel => Some(102),
                    Keycode::DpadLeft => Some(103),
                    Keycode::DpadRight => Some(104),
                    Keycode::MoveHome => Some(105),
                    Keycode::MoveEnd => Some(106),
                    Keycode::Tab => Some(if key.meta_state().shift_on() { 108 } else { 107 }),
                    Keycode::Escape => Some(109),
                    _ => None,
                };
                if let Some(code) = action && ime::enqueue_hardware_action(code) {
                    loom_host_redraw(0);
                    return InputStatus::Handled;
                }
            }
        }
        let InputEvent::MotionEvent(event) = event else {
            return InputStatus::Unhandled;
        };
        let action = match event.action() {
            MotionAction::Down => TouchAction::Down,
            MotionAction::Move => TouchAction::Move,
            MotionAction::Up => TouchAction::Up,
            _ => TouchAction::Cancel,
        };
        let pointer_count = event.pointer_count();
        if pointer_count == 0 {
            touch.reset();
            fling.stop();
            return InputStatus::Handled;
        }
        let p = event.pointer_at_index(0);
        let sample = TouchSample {
            action,
            pointer_id: p.pointer_id(),
            pointer_count,
            x: p.x() / scale,
            y: p.y() / scale,
            time_s: event.event_time() as f64 * 1e-9,
        };
        match touch.process(sample) {
            TouchOutcome::Down { x, y } => {
                if fling.stop() {
                    touch.suppress_tap();
                } else {
                    touch.arm_hold(unsafe { loom_android_hold_delay(x, y) }, Instant::now());
                }
            }
            TouchOutcome::Scroll { origin_x, origin_y, dx, dy, .. } => {
                fling.stop();
                fling.record_scroll(dy);
                unsafe { loom_android_scroll(origin_x, origin_y, dx, dy); }
                loom_host_redraw(0);
            }
            TouchOutcome::Release { origin_x, origin_y, final_dx, final_dy, velocity_y, .. } => {
                if final_dx != 0.0 || final_dy != 0.0 {
                    fling.record_scroll(final_dy);
                    unsafe { loom_android_scroll(origin_x, origin_y, final_dx, final_dy); }
                    loom_host_redraw(0);
                }
                if fling.start(origin_x, origin_y, velocity_y, start.elapsed().as_secs_f64()) {
                    loom_host_wake(1.0 / 60.0, 0);
                }
            }
            TouchOutcome::Tap { x, y, clicks } => {
                fling.stop();
                log::info!("tap {x:.1} {y:.1}");
                unsafe { loom_android_tap(x, y, clicks) }
                loom_host_redraw(0);
            }
            TouchOutcome::Cancelled => {
                fling.stop();
            }
            TouchOutcome::Ignored => {}
        }
        InputStatus::Handled
    }) {}
}

fn dispatch_ime(pending_at: &mut Option<Instant>, pending_seq: &mut u64) {
    let commands = ime::drain();
    if commands.is_empty() {
        return;
    }
    for cmd in commands {
        let (applied, seq, at) = match cmd {
            ime::ImeCommand::Batch { session, begin, seq, at } => {
                (unsafe { loom_android_ime_batch(session, begin, seq) }, seq, at)
            }
            ime::ImeCommand::Compose { session, text, cursor, seq, at } => {
                ime::set_dispatch_text(&text);
                (unsafe { loom_android_ime_compose(session, cursor, seq) }, seq, at)
            }
            ime::ImeCommand::Commit { session, text, cursor, seq, at } => {
                ime::set_dispatch_text(&text);
                (unsafe { loom_android_ime_commit(session, cursor, seq) }, seq, at)
            }
            ime::ImeCommand::ComposeRegion { session, start, end, seq, at } => {
                (unsafe { loom_android_ime_compose_region(session, start, end, seq) }, seq, at)
            }
            ime::ImeCommand::FinishCompose { session, seq, at } => {
                (unsafe { loom_android_ime_finish_compose(session, seq) }, seq, at)
            }
            ime::ImeCommand::Selection { session, start, end, seq, at } => {
                (unsafe { loom_android_ime_selection(session, start, end, seq) }, seq, at)
            }
            ime::ImeCommand::Replace { session, start, end, text, cursor, seq, at } => {
                ime::set_dispatch_text(&text);
                (unsafe { loom_android_ime_replace(session, start, end, cursor, seq) }, seq, at)
            }
            ime::ImeCommand::Delete { session, before, after, code_points, seq, at } => {
                (unsafe { loom_android_ime_delete(session, before, after, code_points, seq) }, seq, at)
            }
            ime::ImeCommand::Action { session, action, seq, at } => {
                (unsafe { loom_android_ime_action(session, action, seq) }, seq, at)
            }
            ime::ImeCommand::Dismiss { session, seq, at } => {
                unsafe { loom_android_ime_dismiss(session, seq) };
                (true, seq, at)
            }
        };
        if applied {
            *pending_at = Some(pending_at.map_or(at, |old| old.min(at)));
            *pending_seq = (*pending_seq).max(seq);
            loom_host_redraw(0);
        }
    }
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("LoomAndroid")
            .with_max_level(log::LevelFilter::Info),
    );
    let start = Instant::now();
    std::panic::set_hook(Box::new(|info| log::error!("{info}")));
    ime::init(&app);
    if let Err(e) = prepare(&app) {
        log::error!("assets: {e}");
        return;
    }
    if !unsafe { loom_android_start() } {
        return;
    }
    log::info!("screen loaded {:?}", start.elapsed());
    let mut gpu = None;
    let mut touch = TouchTracker::default();
    let mut fling = FlingState::default();
    let mut running = true;
    let mut first = true;
    let mut active = false;
    let mut pending_ime_at: Option<Instant> = None;
    let mut pending_ime_seq: u64 = 0;
    while running {
        dispatch_ime(&mut pending_ime_at, &mut pending_ime_seq);
        let timeout = if active && gpu.is_some() {
            WAKE.get()
                .into_iter()
                .chain(touch.hold_deadline())
                .min()
                .map(|t| t.saturating_duration_since(Instant::now()))
        } else {
            None
        };
        let scale = app.config().density().unwrap_or(420) as f32 / 160.;
        app.poll_events(timeout, |event| {
            let PollEvent::Main(event) = event else {
                return;
            };
            match event {
                MainEvent::InitWindow { .. } => {
                    if let Some(win) = app.native_window() {
                        match pollster::block_on(gpu::Gpu::new(win)) {
                            Ok(renderer) => gpu = Some(renderer),
                            Err(e) => log::error!("GPU: {e}"),
                        }
                    }
                    loom_host_redraw(0);
                }
                MainEvent::TerminateWindow { .. } => {
                    gpu = None;
                    touch.reset();
                    fling.on_surface_changed();
                }
                MainEvent::WindowResized { .. }
                | MainEvent::RedrawNeeded { .. }
                | MainEvent::GainedFocus
                | MainEvent::ConfigChanged { .. } => loom_host_redraw(0),
                MainEvent::Resume { .. } => {
                    active = true;
                    loom_host_redraw(0);
                }
                MainEvent::Pause => {
                    active = false;
                    touch.reset();
                    fling.stop();
                }
                MainEvent::Destroy => running = false,
                MainEvent::InputAvailable => input(&app, scale, start, &mut touch, &mut fling),
                _ => {}
            }
        });
        dispatch_ime(&mut pending_ime_at, &mut pending_ime_seq);
        if let Some((x, y)) = touch.hold(Instant::now()) {
            log::info!("hold {x:.1} {y:.1}");
            unsafe { loom_android_hold(x, y) }
            loom_host_redraw(0);
        }
        if !active || !running || WAKE.get().is_none_or(|t| t > Instant::now()) {
            continue;
        }
        let (Some(renderer), Some(win)) = (&mut gpu, app.native_window()) else {
            continue;
        };
        WAKE.set(None);
        let size = [win.width() as u32, win.height() as u32];
        if size.contains(&0) {
            continue;
        }
        let begin = Instant::now();
        let wake_gen = fling.generation();
        if let Some((ox, oy)) = fling.origin() {
            let step = fling.advance(start.elapsed().as_secs_f64(), wake_gen);
            if step.delta_y != 0.0 && !unsafe { loom_android_scroll(ox, oy, 0.0, step.delta_y) } {
                fling.stop();
            } else if let Some(next_s) = step.next_wake_s {
                loom_host_wake(next_s, 0);
            }
        }
        stage::stage(|s| s.begin(size, scale));
        unsafe {
            loom_android_frame(
                size[0] as f32 / scale,
                size[1] as f32 / scale,
                scale,
                start.elapsed().as_secs_f64(),
            )
        }
        let layout = begin.elapsed().as_micros();
        if let Some(timing) = stage::stage(|s| s.draw(renderer)) {
            if let Some(edit_at) = pending_ime_at.take() {
                let edit_us = timing.present_at.saturating_duration_since(edit_at).as_micros() as u64;
                let submit_us = timing.submit_at.saturating_duration_since(edit_at).as_micros() as u64;
                ime::record_presented(pending_ime_seq, edit_us, submit_us);
                log::info!(
                    "ime_edit_us={edit_us} ime_submit_us={submit_us} frame_us={} layout_paint_us={layout}",
                    begin.elapsed().as_micros()
                );
            } else {
                log::info!(
                    "frame_us={} layout_paint_us={layout}",
                    begin.elapsed().as_micros()
                );
            }
            if first {
                log::info!(
                    "first_present_us={} size={size:?} scale={scale}",
                    start.elapsed().as_micros()
                );
                first = false
            }
        } else {
            loom_host_wake(0.05, 0)
        }
    }
    unsafe { loom_android_stop() }
}
