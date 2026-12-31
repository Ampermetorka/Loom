use crate::scroll::ControlRect;
use loom_render::word_dust::native;

#[derive(Default)]
#[repr(C)]
pub struct Emitter {
    rect: ControlRect,
    radius: f64,
    falloff: f64,
    rate: f32,
}

pub fn emitter(width: f64, height: f64) -> Emitter {
    let ([x, y, width_inset, height_inset], rate) = native::word(width, height);
    let (radius, falloff) = native::attractor(width, height);
    Emitter {
        rect: ControlRect { x, y, width: width_inset, height: height_inset },
        radius,
        falloff,
        rate,
    }
}
