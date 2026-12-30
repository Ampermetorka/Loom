use super::super::{guard, lend};
use crate::clock::ParsedCurve;
use loom_motion::element_transition::Side;
use loom_runtime::number::parse_double;

#[repr(C)]
#[derive(Default)]
struct TransitionSide {
    name: usize,
    scale: f64,
    duration: f64,
    blur: f64,
    curve: u32,
    has_scale: bool,
    has_duration: bool,
    has_blur: bool,
    sinks: bool,
    lifts: bool,
    immediate: bool,
}

impl From<Side<'_>> for TransitionSide {
    fn from(side: Side<'_>) -> Self {
        Self {
            name: side.name.len(),
            scale: side.scale.unwrap_or_default(),
            duration: side.duration.unwrap_or_default(),
            blur: side.blur.unwrap_or_default(),
            curve: if side.spring { 7 } else { side.timing.map_or(0, |t| ParsedCurve::timing(t).kind) },
            has_scale: side.scale.is_some(),
            has_duration: side.duration.is_some(),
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
