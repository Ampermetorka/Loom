use safer_ffi::prelude::*;
use std::sync::{Mutex, MutexGuard, PoisonError};

type Changed = extern "C" fn(bool);

static TOLD: Mutex<Option<(Changed, bool)>> = Mutex::new(None);

fn told() -> MutexGuard<'static, Option<(Changed, bool)>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn notify_access_changed() {
    if let Some((changed, last)) = &mut *told() {
        let now = system::screen_reader();
        if std::mem::replace(last, now) != now {
            changed(now);
        }
    }
}

#[ffi_export]
pub fn loom_assistive_observe(changed: extern "C" fn(bool)) -> bool {
    system::watch();
    let mut told = told();
    let now = system::screen_reader();
    *told = Some((changed, now));
    now
}

#[cfg(target_os = "windows")]
mod system {
    use loom_win32_shell::assistive::{AssistiveWatch, screen_reader_is_running};
    use std::sync::OnceLock;

    pub fn screen_reader() -> bool {
        screen_reader_is_running() || crate::desktop::access::is_active()
    }

    pub fn watch() {
        static WATCH: OnceLock<Option<AssistiveWatch>> = OnceLock::new();
        WATCH.get_or_init(|| AssistiveWatch::start(super::notify_access_changed));
    }
}

#[cfg(target_os = "linux")]
mod system {
    use crate::desktop::screen_reader;

    pub fn screen_reader() -> bool {
        screen_reader::is_running()
    }

    pub fn watch() {
        screen_reader::watch();
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::desktop::access::set_active_for_test;
    use std::cell::RefCell;

    thread_local! { static HEARD: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) }; }

    extern "C" fn hear(running: bool) {
        HEARD.with_borrow_mut(|heard| heard.push(running));
    }

    #[test]
    fn the_app_hears_of_a_screen_reader_when_it_comes_and_goes() {
        let _guard = crate::desktop::media::tests::exclusive();
        set_active_for_test(false);
        let runs = loom_assistive_observe(hear);
        for active in [true, true, false, false] {
            set_active_for_test(active);
        }
        assert_eq!(HEARD.take(), if runs { vec![] } else { vec![true, false] });
    }
}
