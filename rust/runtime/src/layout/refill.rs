use std::{cell::Cell, ops::Range, time::{Duration, Instant}};

const SLICE: Duration = Duration::from_millis(2);
const ROWS: u32 = 2;

#[derive(Clone, Copy)]
pub struct Refill {
    deadline: Instant,
    distance: f64,
}

thread_local! {
    static ACTIVE: Cell<Option<Refill>> = const { Cell::new(None) };
}

impl Refill {
    pub fn new(distance: f64) -> Self {
        Self { deadline: Instant::now() + SLICE, distance }
    }

    pub(super) fn spent(self) -> bool {
        Instant::now() >= self.deadline
    }

    pub fn run<T>(self, fill: impl FnOnce() -> T) -> T {
        struct Restore(Option<Refill>);
        impl Drop for Restore {
            fn drop(&mut self) { ACTIVE.set(self.0); }
        }
        let _restore = Restore(ACTIVE.replace(Some(self)));
        fill()
    }

    pub(super) fn current() -> Option<Self> {
        ACTIVE.get()
    }

    pub(super) fn ahead(self) -> f64 {
        self.distance.abs() + 1.
    }

    pub(super) fn slice(self, now: &Range<u32>, next: &mut Range<u32>, required: Range<u32>) {
        if now.is_empty() || now.end < required.start || now.start > required.end { return; }
        let spent = self.spent();
        if self.distance > 0. {
            next.start = next.start.max(now.start).min(required.start);
            next.end = if spent { required.end } else { next.end.max(required.end).min(now.end.saturating_add(ROWS)) };
        } else {
            next.start = if spent { required.start } else { next.start.min(required.start).max(now.start.saturating_sub(ROWS)) };
            next.end = next.end.min(now.end).max(required.end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_start_at_the_near_edge_and_stop_at_the_deadline() {
        let now = 10..25;
        let open = Instant::now() + Duration::from_secs(60);
        let forward = Refill { distance: 140., deadline: open };
        let backward = Refill { distance: -140., deadline: open };
        let window = |fill: Refill, required| {
            let mut next = 5..32;
            fill.slice(&now, &mut next, required);
            next
        };
        assert_eq!(window(forward, 12..26), 10..27);
        assert_eq!(window(backward, 9..24), 8..25);
        let spent = Instant::now();
        assert_eq!(window(Refill { deadline: spent, ..forward }, 12..26), 10..26);
        assert_eq!(window(Refill { deadline: spent, ..backward }, 9..24), 9..25);
        assert_eq!(window(Refill { deadline: spent, ..forward }, 18..30), 10..30);
        assert_eq!(window(Refill { deadline: spent, ..backward }, 3..17), 3..25);
        assert_eq!(window(forward, 28..32), 5..32);
    }

    #[test]
    fn a_nested_fill_returns_the_outer_budget() {
        assert!(Refill::current().is_none());
        Refill::new(-120.).run(|| {
            let first = Refill::current().unwrap();
            Refill::new(90.).run(|| assert_eq!(Refill::current().unwrap().ahead(), 91.));
            assert_eq!(Refill::current().unwrap().deadline, first.deadline);
            assert_eq!(Refill::current().unwrap().ahead(), 121.);
        });
        assert!(Refill::current().is_none());
    }
}
