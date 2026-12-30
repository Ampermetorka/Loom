use loom_glass::{Rect, lens_plan};

#[test]
fn progress_and_scale_are_clamped() {
    let frame = Rect::new(10., 20., 40., 30.);
    let canvas = Rect::new(0., 0., 80., 40.);
    for (progress, expected) in [(1.4, 1.), (-0.2, 0.), (0.3, 0.3)] {
        let plan = lens_plan::thumb(canvas, frame, progress, 2.).unwrap();
        assert_eq!(plan.progress, expected);
    }
    for (scale, expected) in [(0.5, 1.), (3., 3.)] {
        let plan = lens_plan::thumb(canvas, frame, 0., scale).unwrap();
        assert_eq!(plan.scale, expected);
    }
}
