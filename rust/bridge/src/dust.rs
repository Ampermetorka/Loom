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

#[cfg(test)]
mod tests {
    #[test]
    fn a_word_emitter_takes_the_inset_rect_and_the_attractor_of_its_size() {
        let e = super::emitter(104., 24.);
        assert_eq!((e.rect.x, e.rect.y, e.rect.width, e.rect.height, e.rate), (2., 2., 100., 20., 700.));
        assert_eq!((e.radius, e.falloff), (104., -52.));
    }
}
