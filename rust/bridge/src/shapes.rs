#![forbid(unsafe_code)]

use loom_motion::{Size, effects};

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomBlurRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomBlurFrames {
    gradient: LoomBlurRect,
    solid: LoomBlurRect,
}

pub(crate) fn blur_frames(width: f64, height: f64, shown: f64, edge: f64, top: bool) -> LoomBlurFrames {
    let layout = effects::blur(Size { width, height }, shown, edge, top);
    let [gradient, solid] = [layout.gradient, layout.solid]
        .map(|r| LoomBlurRect { x: r.origin.x, y: r.origin.y, width: r.size.width, height: r.size.height });
    LoomBlurFrames { gradient, solid }
}

pub(crate) fn blur_stops(output: &mut [f64]) -> bool {
    write(output, effects::GRADIENT_STOPS.iter().flat_map(|&(at, alpha)| [at, alpha]))
}

fn write(output: &mut [f64], values: impl Iterator<Item = f64>) -> bool {
    let mut written = 0;
    for value in values {
        let Some(slot) = output.get_mut(written) else { return false };
        *slot = value;
        written += 1;
    }
    written == output.len()
}
