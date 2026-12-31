use loom_win32_shell::awake::Awake;
use safer_ffi::prelude::*;
use std::sync::{Mutex, PoisonError};

struct Holds<Held> {
    count: usize,
    held: Option<Held>,
}

static HOLDS: Mutex<Holds<Awake>> = Mutex::new(Holds { count: 0, held: None });

impl<Held> Holds<Held> {
    fn change(&mut self, holds: bool, start: impl FnOnce() -> Option<Held>) -> bool {
        if holds {
            self.held = self.held.take().or_else(start);
            self.count += usize::from(self.held.is_some());
        } else {
            self.count = self.count.saturating_sub(1);
            self.held = self.held.take().filter(|_| self.count > 0);
        }
        self.held.is_some()
    }
}

#[ffi_export]
pub fn loom_display_awake(holds: bool) -> bool {
    HOLDS.lock().unwrap_or_else(PoisonError::into_inner).change(holds, Awake::start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn the_screen_stays_on_until_the_last_hold_ends() {
        let (screen, mut holds) = (Rc::new(()), Holds { count: 0, held: None });
        let start = || Some(screen.clone());
        assert!(holds.change(true, start));
        assert!(holds.change(true, || unreachable!()));
        assert_eq!(Rc::strong_count(&screen), 2);
        assert!(holds.change(false, start));
        assert_eq!(Rc::strong_count(&screen), 2);
        assert!(!holds.change(false, start));
        assert_eq!(Rc::strong_count(&screen), 1);
        assert!(!holds.change(false, start));
        assert!(holds.change(true, start));
        assert!(!holds.change(false, start));
    }

    #[test]
    fn a_refused_hold_is_not_counted_and_the_next_one_asks_again() {
        let mut holds = Holds { count: 0, held: None };
        assert!(!holds.change(true, || None));
        assert!(holds.change(true, || Some(())));
        assert!(!holds.change(false, || None));
    }

    #[test]
    fn windows_accepts_a_hold_again_after_it_ended() {
        for _ in 0..3 {
            assert!(loom_display_awake(true));
            assert!(!loom_display_awake(false));
        }
    }
}
