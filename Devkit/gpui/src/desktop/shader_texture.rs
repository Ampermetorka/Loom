#[cfg(test)]
pub use loom_render::shader_texture::fits;
pub use loom_render::shader_texture::{Inputs, Texture};
use std::{cell::RefCell, mem::take};

thread_local! {
    static INPUTS: RefCell<Inputs> = RefCell::default();
}

pub fn inputs() -> Inputs {
    INPUTS.with_borrow_mut(take)
}

pub fn bind(inputs: &Inputs) {
    INPUTS.with_borrow_mut(|given| *given = inputs.clone());
}

#[cfg(test)]
mod tests {
    use super::{Texture, bind, inputs};
    use loom_render::shader_texture::{MAX_BYTES, Picture, Wrap};
    use std::sync::Arc;

    #[test]
    fn unusable_textures_are_refused_and_their_size_counts_every_pixel() {
        for (columns, rows, bytes, numbers) in [
            (0, 1, 0, 0),
            (2, 2, 15, 0),
            (2, 2, 16, 4),
            (2, 2, 0, 3),
            (2049, 1, 2049 * 4, 0),
            (2048, 513, 2048 * 513 * 4, 0),
        ] {
            assert!(
                Picture::new(columns, rows, &vec![0; bytes], &vec![0.; numbers], false).is_none(),
                "{columns} {rows} {bytes} {numbers}"
            );
        }
        let picture = Picture::new(1024, 1024, &vec![0; 4 << 20], &[], false).unwrap();
        assert_eq!(picture.bytes(), 4 << 20);
        assert_eq!(MAX_BYTES / picture.bytes(), 8);
    }

    #[test]
    fn binding_replaces_the_previous_inputs_and_a_draw_consumes_them_once() {
        let picture = Arc::new(Picture::new(1, 1, &[], &[0.5], false).unwrap());
        let first = Arc::downgrade(&picture);
        bind(&[Some(Texture::new(1, picture, Wrap::Clamp, false)), None]);
        assert!(first.upgrade().is_some());

        let next = Arc::new(Picture::new(1, 1, &[], &[0.75], false).unwrap());
        let last = Arc::downgrade(&next);
        bind(&[None, Some(Texture::new(2, next, Wrap::Zero, false))]);
        assert!(first.upgrade().is_none());
        let [empty, given] = inputs();
        assert!(empty.is_none());
        let texture = given.unwrap();
        assert_eq!(texture.wrap(), Wrap::Zero);
        assert_eq!(texture.sample([0.5, 0.5], 0.), [0.75, 0., 0., 1.]);
        assert!(inputs().iter().all(Option::is_none));
        drop(texture);
        assert!(last.upgrade().is_none());
    }

    #[test]
    fn one_place_of_a_picture_is_read_for_a_list_of_records() {
        let picture = Arc::new(Picture::new(1, 1, &[51, 102, 255, 255], &[], true).unwrap());
        let texture = Texture::new(1, picture.clone(), Wrap::Clamp, true);
        assert_eq!(texture.sample([0.5, 0.5], 0.), [1., 0.4, 0.2, 1.]);
        let outside = Texture::new(1, picture, Wrap::new(3).unwrap(), true);
        assert_eq!(outside.sample([2., 0.5], 0.), [0.; 4]);
        assert!(Wrap::new(9).is_none());
    }
}
