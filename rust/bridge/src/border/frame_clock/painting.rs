use super::super::{guard, lend};
use loom_motion::element_transition::Side;
use loom_runtime::number::parse_double;

#[repr(C)]
#[derive(Default)]
struct TransitionSide {
    name: usize,
    blur: f64,
    has_blur: bool,
    sinks: bool,
    lifts: bool,
    immediate: bool,
}

impl From<Side<'_>> for TransitionSide {
    fn from(side: Side<'_>) -> Self {
        Self {
            name: side.name.len(),
            blur: side.blur.unwrap_or_default(),
            has_blur: side.blur.is_some(),
            sinks: side.sinks,
            lifts: side.lifts,
            immediate: side.immediate,
        }
    }
}

control_calls! {
    fn loom_transition_side(text:*const u8,count:usize) -> TransitionSide = TransitionSide::default(),
        lend(text, count, |bytes| {
            let text = bytes.and_then(|b| str::from_utf8(b).ok()).unwrap_or_default();
            Side::read(text, parse_double).into()
        });
}

mod sampling;
mod gradient;
mod wallpaper;
