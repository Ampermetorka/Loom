use crate::border::guard;
use loom_vectors::{
    geometry::Rect,
    text_path::{RoundedPath, TextPath},
};

control_calls! {
    fn loom_text_path_frames(input:TextPath,animated:bool) -> usize = 0, input.frames(&RoundedPath::new(&input.rect, input.radius), animated);
}

#[test]
fn path_frames_match_the_animated_and_stationary_tracks() {
    let rect = Rect {
        x: 2.,
        y: -4.,
        width: 100.,
        height: 50.,
    };
    for speed in [0., 100.] {
        let input = TextPath {
            rect,
            radius: 80.,
            offset: 0.,
            speed,
            inset: -3.,
            copies: 2,
        };
        for animated in [false, true] {
            let plan = input.plan(&[], animated, 12.);
            let expected = plan.animation.map_or(0, |a| a.steps.len());
            assert_eq!(loom_text_path_frames(input, animated), expected);
        }
    }
}
