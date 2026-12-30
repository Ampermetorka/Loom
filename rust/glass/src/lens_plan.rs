use crate::{Rect, rect_ops};

const RENDER_OUTSET: f64 = 32.;
const MASK_OUTSET: f64 = 128.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub progress: f64,
    pub scale: f64,
    pub surface: bool,
    pub closes: bool,
    pub bounds: Rect,
    pub mask: Rect,
    pub corner_radius: f64,
}

pub fn thumb(canvas: Rect, frame: Rect, progress: f64, scale: f64) -> Option<Thumb> {
    if ![frame.x, frame.y, frame.width, frame.height, progress, scale].into_iter().all(f64::is_finite) {
        return None;
    }
    let progress = progress.clamp(0., 1.);
    let shown = rect_ops::union(canvas, frame);
    let grown = |by: f64| rect_ops::inset(shown, -by, -by);
    Some(Thumb {
        progress,
        scale: scale.max(1.),
        surface: progress > 0. && frame.width > 0. && frame.height > 0.,
        closes: progress == 0.,
        bounds: grown(RENDER_OUTSET),
        mask: grown(MASK_OUTSET),
        corner_radius: frame.height / 2.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: Rect = Rect { x: 0., y: 0., width: 80., height: 40. };
    const LENS: Rect = Rect { x: 10., y: 20., width: 40., height: 30. };
    const MOVED: Rect = Rect { x: 60., y: 20., width: 40., height: 30. };

    fn shown(frame: Rect, progress: f64, scale: f64) -> Thumb {
        thumb(CANVAS, frame, progress, scale).unwrap()
    }

    #[test]
    fn broken_geometry_is_refused() {
        let good = [10., 20., 40., 30., 0.5, 2.];
        for index in 0..good.len() {
            for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let mut values = good;
                values[index] = broken;
                let [x, y, width, height, progress, scale] = values;
                assert_eq!(thumb(CANVAS, Rect::new(x, y, width, height), progress, scale), None, "{index} {broken}");
            }
        }
    }

    #[test]
    fn progress_is_clamped_and_the_scale_is_at_least_one() {
        for (progress, scale, expected) in [(-0.2, 0.5, (0., 1.)), (0.25, 1.5, (0.25, 1.5)), (2., 3., (1., 3.))] {
            let plan = shown(Rect::new(1.25, -2., 4., 8.), progress, scale);
            assert_eq!((plan.progress, plan.scale), expected);
            assert_eq!(plan.surface, progress > 0.);
        }
        assert_eq!(shown(LENS, -1., 2.), shown(LENS, 0., 2.));
    }

    #[test]
    fn a_surface_needs_an_area() {
        assert!(shown(LENS, 0.01, 2.).surface);
        assert!(!shown(LENS, 0., 2.).surface);
        for empty in [Rect::new(0., 0., 0., 30.), Rect::new(0., 0., 40., 0.)] {
            assert!(!shown(empty, 1., 2.).surface);
        }
    }

    #[test]
    fn bounds_and_mask_cover_the_canvas_and_the_lens() {
        assert_eq!(shown(LENS, 0., 2.).bounds, Rect::new(-32., -32., 144., 114.));
        let moved = shown(MOVED, 0., 2.);
        assert_eq!(moved.bounds, Rect::new(-32., -32., 164., 114.));
        assert_eq!(moved.mask, Rect::new(-128., -128., 356., 306.));
        assert_eq!(moved.corner_radius, 15.);
        let tall = shown(Rect::new(60., 20., 40., 30.5), 0., 2.);
        assert_eq!(tall.bounds, Rect::new(-32., -32., 164., 114.5));
        assert_eq!((tall.mask, tall.corner_radius), (Rect::new(-128., -128., 356., 306.5), 15.25));
    }

    #[test]
    fn only_a_lowered_lens_closes() {
        assert!(shown(LENS, 0., 2.).closes);
        assert!(shown(MOVED, -0.2, 2.).closes);
        assert!(!shown(MOVED, 0.5, 2.).closes);
        assert!(!shown(LENS, 0.1, 2.).closes);
    }
}
