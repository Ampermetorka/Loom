use crate::border::guard;
use loom_vectors::{
    geometry::Rect,
    text_path::{Place, RoundedPath, TextPath},
};

#[repr(C)]
#[derive(Default)]
struct Measure {
    radius: f64,
    length: f64,
}

control_calls! {
    fn loom_text_path_measure(rect:Rect,radius:f64) -> Measure = Measure::default(), {
        let path = RoundedPath::new(&rect, radius);
        Measure { radius: path.radius(), length: path.length() }
    };
    fn loom_text_path_place(rect:Rect,radius:f64,distance:f64,inset:f64) -> Place = Place::default(), RoundedPath::new(&rect, radius).place(distance, inset);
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
    let path = RoundedPath::new(&rect, 80.);
    let measure = loom_text_path_measure(rect, 80.);
    assert_eq!(measure.radius, 25.);
    assert_eq!(measure.length, path.length());
    for distance in [-120., 0., 5., 140., 2000.] {
        assert_eq!(
            loom_text_path_place(rect, measure.radius, distance, -3.),
            path.place(distance, -3.)
        );
    }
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

#[test]
fn a_rounded_rect_path_walks_the_perimeter_clockwise() {
    use std::f64::consts::PI;
    let rect = Rect {
        x: 0.,
        y: 0.,
        width: 284.,
        height: 316.,
    };
    let measure = loom_text_path_measure(rect, 34.);
    let place = |distance: f64| loom_text_path_place(rect, measure.radius, distance, 0.);
    let near = |found: f64, wanted: f64, accuracy: f64| {
        assert!((found - wanted).abs() <= accuracy, "{found} {wanted}");
    };
    let straight = 2. * (284. - 68.) + 2. * (316. - 68.);
    let arcs = 2. * PI * 34.;
    near(measure.length, straight + arcs, 0.001);
    let start = place(0.);
    near(start.point[0], 34., 0.001);
    near(start.point[1], 0., 0.001);
    let quarter = PI * 17. / 2.;
    let corner = place(216. + quarter);
    near(corner.angle, PI / 4., 0.001);
    let diagonal = 34. * (PI / 4.).sin();
    near(corner.point[0], 250. + diagonal, 0.001);
    near(corner.point[1], 34. - diagonal, 0.001);
    let right = place(216. + quarter * 2. + 10.);
    near(right.point[0], 284., 0.001);
    near(right.point[1], 44., 0.001);
    let wrapped = place(measure.length + 5.);
    near(wrapped.point[0], 39., 0.001);
    let behind = place(-5.);
    let back = 34. - 34. * (5_f64 / 34.).sin();
    near(behind.point[0], back, 0.01);
}
