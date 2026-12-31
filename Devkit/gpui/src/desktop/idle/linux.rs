use safer_ffi::prelude::*;
use std::{
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection as _,
    protocol::{screensaver::ConnectionExt as _, xproto::Window},
    rust_connection::RustConnection,
};
use zbus::blocking::{Connection, connection::Builder};

const MONITOR: &str = "org.gnome.Mutter.IdleMonitor";
const CORE: &str = "/org/gnome/Mutter/IdleMonitor/Core";
pub(super) const PATIENCE: Duration = Duration::from_millis(250);

static BUS: LazyLock<Option<Connection>> = LazyLock::new(|| Builder::session().ok()?.method_timeout(PATIENCE).build().ok());
static DISPLAY: LazyLock<Option<(RustConnection, Window)>> = LazyLock::new(|| {
    let (connection, index) = RustConnection::connect(None).ok()?;
    let root = connection.setup().roots.get(index)?.root;
    Some((connection, root))
});

fn mutter() -> Option<i64> {
    let reply = BUS.as_ref()?.call_method(Some(MONITOR), CORE, Some(MONITOR), "GetIdletime", &()).ok()?;
    reply.body().deserialize::<u64>().ok()?.try_into().ok()
}

fn screen_saver() -> Option<i64> {
    let (connection, root) = DISPLAY.as_ref()?;
    let info = connection.screensaver_query_info(*root).ok()?.reply().ok()?;
    Some(info.ms_since_user_input.into())
}

struct LastInput(Mutex<Instant>);

impl LastInput {
    fn now() -> Self {
        Self(Mutex::new(Instant::now()))
    }

    fn lock(&self) -> MutexGuard<'_, Instant> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn heard(&self) {
        *self.lock() = Instant::now();
    }

    fn since(&self) -> Duration {
        self.lock().elapsed()
    }
}

static LAST_INPUT: LazyLock<LastInput> = LazyLock::new(LastInput::now);

pub fn started() {
    LazyLock::force(&LAST_INPUT);
}

pub fn heard() {
    LAST_INPUT.heard();
}

fn seconds(wayland: bool, mutter: impl FnOnce() -> Option<i64>, screen_saver: impl FnOnce() -> Option<i64>, since_input: impl FnOnce() -> Duration) -> f64 {
    let system = mutter().or_else(|| if wayland { None } else { screen_saver() });
    let system = system.and_then(|milliseconds| u64::try_from(milliseconds).ok());
    system.map_or_else(|| since_input().as_secs_f64(), |milliseconds| milliseconds as f64 / 1000.0)
}

#[ffi_export]
pub fn loom_idle_time(wayland: bool) -> f64 {
    seconds(wayland, || mutter().or_else(super::wayland::idle), screen_saver, || LAST_INPUT.since())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const SINCE: Duration = Duration::from_secs(3);

    fn read(wayland: bool, mutter: Option<i64>, screen_saver: Option<i64>) -> f64 {
        seconds(wayland, || mutter, || screen_saver, || SINCE)
    }

    #[test]
    fn mutter_milliseconds_become_seconds() {
        assert_eq!(read(false, Some(61_500), None), 61.5);
    }

    #[test]
    fn mutter_wins_over_the_screen_saver_extension() {
        assert_eq!(read(false, Some(2_000), Some(90_000)), 2.0);
    }

    #[test]
    fn the_screen_saver_extension_answers_without_mutter() {
        assert_eq!(read(false, None, Some(45_000)), 45.0);
    }

    #[test]
    fn a_wayland_session_ignores_the_screen_saver_extension() {
        assert_eq!(seconds(true, || None, || panic!("the extension is not asked"), || SINCE), 3.0);
    }

    #[test]
    fn a_wayland_session_uses_mutter() {
        assert_eq!(read(true, Some(7_000), None), 7.0);
    }

    #[test]
    fn own_input_answers_without_system_sources() {
        let input = LastInput::now();
        thread::sleep(Duration::from_millis(30));
        let quiet = input.since();
        assert!(quiet >= Duration::from_millis(30));
        assert_eq!(seconds(false, || None, || None, || quiet), quiet.as_secs_f64());
        input.heard();
        assert!(input.since() < quiet);
    }

    #[test]
    fn the_system_source_is_asked_again_after_a_failure() {
        assert_eq!(read(false, None, None), 3.0);
        assert_eq!(read(false, Some(1_000), None), 1.0);
        assert_eq!(read(false, None, None), 3.0);
    }

    #[test]
    fn the_reading_is_what_the_platform_reports() {
        assert_eq!(read(false, Some(12_000), None), 12.0);
    }
}
