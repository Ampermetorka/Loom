use super::{AWAITED, SCROLL_MODIFIERS, input, loom_host_redraw};
use gpui::{Pixels, Point};
use std::cell::Cell;

#[derive(Clone, Copy)]
pub(super) struct Step {
    pub at: Point<Pixels>,
    pub dx: f32,
    pub dy: f32,
    pub modifiers: u32,
}

thread_local! {
    pub(super) static HELD: Cell<Option<Step>> = const { Cell::new(None) };
}

pub(super) fn flush() {
    if let Some(step) = HELD.take() {
        step.give();
    }
}

impl Step {
    fn joined(self, next: Self) -> Option<Self> {
        let is_sideways = |step: Self| step.dx.abs() > step.dy.abs();
        let goes_on = self.at == next.at
            && self.modifiers == next.modifiers
            && is_sideways(self) == is_sideways(next)
            && self.dx * next.dx >= 0.
            && self.dy * next.dy >= 0.;
        goes_on.then_some(Self {
            dx: self.dx + next.dx,
            dy: self.dy + next.dy,
            ..next
        })
    }

    pub(super) fn give(self) {
        input(|h| {
            SCROLL_MODIFIERS.set(self.modifiers);
            (h.scroll)(self.at.x.into(), self.at.y.into(), self.dx, self.dy, false);
        });
    }

    pub(super) fn give_by_frame(self) {
        let joined = HELD.get().and_then(|held| held.joined(self));
        if joined.is_none() {
            flush();
        }
        if AWAITED.get().is_some() {
            HELD.set(Some(joined.unwrap_or(self)));
            loom_host_redraw();
        } else {
            self.give();
        }
    }
}
