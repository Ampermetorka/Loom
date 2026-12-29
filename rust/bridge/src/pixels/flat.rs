use crate::scroll::ControlRect;
use loom_motion::placement::TextFillTracker;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layer {
    pub frame: ControlRect,
    pub level: usize,
}

pub fn overlaps(a: ControlRect, b: ControlRect) -> bool {
    TextFillTracker::intersects(a.menu_rect(), b.menu_rect())
}

pub fn level(layers: &[Layer], frame: ControlRect) -> usize {
    let mut lifted = 0;
    let mut highest = 0;
    for layer in layers {
        let level = if layer.level == 0 {
            lifted += 1;
            lifted
        } else {
            layer.level
        };
        if level > highest && overlaps(layer.frame, frame) {
            highest = level;
        }
    }
    highest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, width: f64) -> ControlRect {
        ControlRect {
            x,
            y: 0.,
            width,
            height: 10.,
        }
    }

    fn stack() -> Vec<Layer> {
        [0., 20.]
            .map(|x| Layer {
                frame: rect(x, 10.),
                level: 0,
            })
            .to_vec()
    }

    fn put(layers: &mut Vec<Layer>, x: f64, width: f64) -> usize {
        let frame = rect(x, width);
        let level = level(layers, frame);
        if level > 0 {
            layers.push(Layer { frame, level });
        }
        level
    }

    #[test]
    fn a_picture_goes_above_the_highest_view_it_overlaps() {
        let mut layers = stack();
        assert_eq!(put(&mut layers, 12., 5.), 0);
        assert_eq!(put(&mut layers, 5., 10.), 1);
        assert_eq!(put(&mut layers, 25., 10.), 2);
        assert_eq!(put(&mut layers, 5., 20.), 2);
    }

    #[test]
    fn a_picture_stays_above_what_is_already_raised() {
        let mut layers = stack();
        assert_eq!(put(&mut layers, 35., 10.), 0);
        assert_eq!(put(&mut layers, 25., 20.), 2);
        assert_eq!(put(&mut layers, 35., 10.), 2);
        assert_eq!(put(&mut layers, 8., 4.), 1);
        assert_eq!(put(&mut layers, 11., 5.), 1);
        assert_eq!(put(&mut layers, 50., 10.), 0);
        layers.push(Layer {
            frame: rect(40., 4.),
            level: 0,
        });
        assert_eq!(put(&mut layers, 42., 6.), 3);
        assert_eq!(put(&mut layers, 47., 1.), 3);
    }

    #[test]
    fn touching_edges_and_empty_frames_do_not_overlap() {
        let a = rect(0., 10.);
        assert!(overlaps(a, rect(9., 10.)));
        assert!(!overlaps(a, rect(10., 10.)));
        assert!(!overlaps(a, rect(30., 10.)));
        assert!(!overlaps(a, rect(5., 0.)));
        assert!(!overlaps(a, ControlRect { y: 10., ..a }));
    }
}
