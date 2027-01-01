#[cfg(target_os = "linux")]
use super::portal::settings as system;
use safer_ffi::prelude::*;
use std::sync::{Mutex, MutexGuard, PoisonError};
#[cfg(target_os = "windows")]
use windows as system;

#[cfg(target_os = "windows")]
mod windows;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomAppearance {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
    pub dark: bool,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
}

type Changed = extern "C" fn(LoomAppearance, bool, bool);

static TOLD: Mutex<Option<(Changed, LoomAppearance)>> = Mutex::new(None);

fn told() -> MutexGuard<'static, Option<(Changed, LoomAppearance)>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LoomAppearance {
    fn look(self) -> ([f64; 4], bool) {
        ([self.red, self.green, self.blue, self.alpha], self.dark)
    }

    fn display(self) -> [bool; 2] {
        [self.reduced_motion, self.reduced_transparency]
    }
}

pub fn current() -> LoomAppearance {
    system::current().into()
}

fn tell(told: &mut Option<(Changed, LoomAppearance)>, now: LoomAppearance) {
    if let Some((changed, last)) = told
        && *last != now
    {
        let before = std::mem::replace(last, now);
        changed(now, before.look() != now.look(), before.display() != now.display());
    }
}

pub fn refresh() {
    let mut told = told();
    if told.is_some() {
        tell(&mut told, current());
    }
}

pub fn listen(changed: Changed) -> LoomAppearance {
    let mut told = told();
    let now = current();
    *told = Some((changed, now));
    now
}

#[ffi_export]
pub fn loom_appearance_observe(changed: extern "C" fn(LoomAppearance, bool, bool)) -> LoomAppearance {
    system::watch(refresh);
    listen(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! { static HEARD: RefCell<Vec<(LoomAppearance, bool, bool)>> = const { RefCell::new(Vec::new()) }; }

    extern "C" fn hear(now: LoomAppearance, look: bool, display: bool) {
        HEARD.with_borrow_mut(|heard| heard.push((now, look, display)));
    }

    #[test]
    fn colors_and_display_options_are_told_apart_and_only_when_they_change() {
        let plain = LoomAppearance::default();
        let dark = LoomAppearance { green: 0.5, alpha: 1., dark: true, ..plain };
        let still = LoomAppearance { reduced_motion: true, ..dark };
        let opaque = LoomAppearance { reduced_transparency: true, ..still };
        let mut told = Some((hear as Changed, plain));
        for now in [plain, dark, dark, still, still, opaque, plain] {
            tell(&mut told, now);
        }
        assert_eq!(HEARD.take(), [(dark, true, false), (still, false, true), (opaque, false, true), (plain, true, true)]);
        for other in [LoomAppearance { red: 0.1, ..dark }, LoomAppearance { alpha: 0., ..dark }, LoomAppearance { dark: false, ..dark }] {
            assert!(other.look() != dark.look() && other.display() == dark.display());
        }
    }
}
