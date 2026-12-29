use loom_glass::{
    Point, Rect, Size,
    field_passes::FieldUnion,
    sdf::{self, Step},
};

fn near(actual: f64, expected: f64, accuracy: f64) {
    assert!(
        (actual - expected).abs() <= accuracy,
        "{actual} != {expected}"
    );
}

fn segments(steps: &[Step]) -> Option<Vec<f32>> {
    sdf::segments(steps, 0.02, sdf::SEGMENT_LIMIT)
}

#[test]
fn margin_follows_the_captured_swiftui_shape_images() {
    for (m, expected) in [
        (190.0, 37.90279930729474),
        (160.0, 37.90279930729474),
        (150.0, 33.9567669781506),
        (100.0, 15.20403615531149),
        (80.0, 8.890357668551713),
        (40.0, 8.890357668551713),
    ] {
        near(sdf::margin(m, false), expected, 1e-12);
    }
    let mid = sdf::margin(115.0, false);
    assert!(mid > 15.20403615531149 && mid < 26.2473000454228);
}

#[test]
fn dark_image_margin_is_native_and_light_is_unchanged() {
    for (m, expected) in [
        (64.0, 8.890357668551713),
        (79.0, 8.890357668551713),
        (80.0, 9.108050347595269),
        (95.0, 14.62043122145985),
        (100.0, 16.51394288682274),
        (114.0, 21.94648645627689),
        (130.0, 28.35906798674353),
        (150.0, 36.24367288349053),
        (160.0, 39.83030308810147),
        (200.0, 39.83030308810147),
    ] {
        near(sdf::margin(m, true), expected, 0.03);
    }
    near(sdf::margin(150.0, false), 33.9567669781506, 1e-12);
    assert_eq!(
        sdf::image_rect(Rect::new(0.0, 0.0, 200.0, 180.0), true),
        Rect::new(-40.0, -40.0, 280.0, 260.0)
    );
}

#[test]
fn image_rect_is_the_grown_box_rounded_out_to_whole_points() {
    for (input, expected) in [
        (
            Rect::new(0.1108887685044948, 0.0, 199.77822246299098, 190.0),
            Rect::new(-38.0, -38.0, 276.0, 266.0),
        ),
        (
            Rect::new(5.8708399882238345, 0.0, 188.25832002355233, 170.0),
            Rect::new(-33.0, -38.0, 266.0, 246.0),
        ),
        (
            Rect::new(0.0, 0.0, 200.0, 180.0),
            Rect::new(-38.0, -38.0, 276.0, 256.0),
        ),
        (
            Rect::new(0.0, 0.0, 200.0, 150.0),
            Rect::new(-34.0, -34.0, 268.0, 218.0),
        ),
    ] {
        assert_eq!(sdf::image_rect(input, false), expected);
    }
}

#[test]
fn group_image_rects_follow_captured_containers() {
    assert_eq!(
        sdf::group_image_rect(
            Rect::new(80.06653594970703, 93.0, 119.86692810058594, 114.0),
            114.0,
            20.0,
            false
        ),
        Rect::new(59.0, 72.0, 162.0, 156.0)
    );
    assert_eq!(
        sdf::group_image_rect(Rect::new(210.0, 96.0, 120.0, 108.0), 114.0, 40.0, false),
        Rect::new(170.0, 56.0, 200.0, 188.0)
    );
}

#[test]
fn outlines_flatten_to_closed_segments_on_the_curve() {
    let k = 0.5522847498;
    let circle = [
        Step::Move(Point::new(10.0, 0.0)),
        Step::Cubic(
            Point::new(10.0, 10.0 * k),
            Point::new(10.0 * k, 10.0),
            Point::new(0.0, 10.0),
        ),
        Step::Cubic(
            Point::new(-10.0 * k, 10.0),
            Point::new(-10.0, 10.0 * k),
            Point::new(-10.0, 0.0),
        ),
        Step::Cubic(
            Point::new(-10.0, -10.0 * k),
            Point::new(-10.0 * k, -10.0),
            Point::new(0.0, -10.0),
        ),
        Step::Cubic(
            Point::new(10.0 * k, -10.0),
            Point::new(10.0, -10.0 * k),
            Point::new(10.0, 0.0),
        ),
        Step::Close,
    ];
    let s = segments(&circle).expect("circle segments");
    assert!(!s.is_empty());
    assert_eq!(s.len() % 4, 0);
    for i in (0..s.len()).step_by(4) {
        let next = (i + 4) % s.len();
        near(f64::from(s[i + 2]), f64::from(s[next]), 1e-5);
        near(f64::from(s[i + 3]), f64::from(s[next + 1]), 1e-5);
        let middle = (f64::from(s[i] + s[i + 2]) / 2.0).hypot(f64::from(s[i + 1] + s[i + 3]) / 2.0);
        near(middle, 10.0, 0.021);
    }
    assert_eq!(
        segments(&[
            Step::Move(Point::new(0.0, 0.0)),
            Step::Line(Point::new(4.0, 0.0)),
            Step::Line(Point::new(4.0, 3.0))
        ]),
        Some(vec![
            0.0, 0.0, 4.0, 0.0, 4.0, 0.0, 4.0, 3.0, 4.0, 3.0, 0.0, 0.0
        ])
    );
    assert_eq!(segments(&[]), None);
    let mut long = vec![Step::Move(Point::new(0.0, 0.0))];
    long.extend((1..=3000).map(|i| Step::Line(Point::new(f64::from(i), f64::from(i % 2)))));
    assert_eq!(segments(&long), None);
}

#[test]
fn unusable_outlines_are_rejected_instead_of_trapping() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e40, 1e300, 1e7] {
        assert_eq!(
            segments(&[
                Step::Move(Point::new(0.0, 0.0)),
                Step::Quad(Point::new(bad, 0.0), Point::new(10.0, 10.0)),
                Step::Close
            ]),
            None
        );
        assert_eq!(
            segments(&[
                Step::Move(Point::new(0.0, 0.0)),
                Step::Cubic(
                    Point::new(0.0, bad),
                    Point::new(5.0, 5.0),
                    Point::new(10.0, 10.0)
                ),
                Step::Close
            ]),
            None
        );
        assert_eq!(
            segments(&[
                Step::Move(Point::new(0.0, 0.0)),
                Step::Line(Point::new(bad, 3.0)),
                Step::Close
            ]),
            None
        );
        assert_eq!(
            segments(&[
                Step::Move(Point::new(bad, 0.0)),
                Step::Line(Point::new(1.0, 3.0)),
                Step::Close
            ]),
            None
        );
    }
    assert_eq!(
        segments(&[
            Step::Move(Point::new(0.0, 0.0)),
            Step::Quad(Point::new(1e6, 1e6), Point::new(1.0, 0.0)),
            Step::Close
        ]),
        None
    );
    let mut curves = vec![Step::Move(Point::new(0.0, 0.0))];
    curves.extend((0..5000).map(|i| {
        Step::Quad(
            Point::new(f64::from(i), 40.0),
            Point::new(f64::from(i) + 1.0, 0.0),
        )
    }));
    assert_eq!(segments(&curves), None);
    assert_eq!(segments(&[]), None);
    assert_eq!(segments(&[Step::Close]), None);
    assert_eq!(
        segments(&[
            Step::Line(Point::new(5.0, 5.0)),
            Step::Line(Point::new(9.0, 5.0)),
            Step::Close
        ]),
        None
    );
    assert_eq!(
        segments(&[
            Step::Line(Point::new(5.0, 5.0)),
            Step::Move(Point::new(0.0, 0.0)),
            Step::Line(Point::new(4.0, 0.0)),
            Step::Close
        ]),
        Some(vec![0.0, 0.0, 4.0, 0.0, 4.0, 0.0, 0.0, 0.0])
    );
}

#[test]
fn field_sizes_and_work_are_bounded() {
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1e40,
        -5.0,
        0.0,
        4097.0,
    ] {
        assert_eq!(sdf::pixel_size(bad, 100.0, 1.0), None);
        assert_eq!(sdf::pixel_size(100.0, bad, 1.0), None);
    }
    assert_eq!(sdf::pixel_size(100.0, 100.0, f64::NAN), None);
    assert_eq!(
        sdf::pixel_size(276.0, 266.0, 2.0).map(|size| size.0),
        Some(552)
    );
    assert!(sdf::affordable(552, 532, 12));
    assert!(!sdf::affordable(4096, 4096, sdf::SEGMENT_LIMIT as i64));
}

#[test]
fn halves_are_packed_little_endian() {
    let mut bytes = [0; 4];
    assert!(sdf::halves_into(&[0.5, 1.0], &mut bytes));
    assert_eq!(bytes, [0x00, 0x38, 0x00, 0x3c]);
}

#[test]
fn halves_encode_nan_without_trapping() {
    let mut bytes = [0; 2];
    assert!(sdf::halves_into(&[f32::NAN], &mut bytes));
    assert_eq!(bytes, [0x00, 0x7e]);
}

#[test]
fn fillable_rejects_excessive_crossings() {
    let mut bars = Vec::with_capacity(300 * 5);
    for i in 0..300 {
        let x = f64::from(i) * 2.0;
        bars.extend([
            Step::Move(Point::new(x, 0.0)),
            Step::Line(Point::new(x + 1.0, 0.0)),
            Step::Line(Point::new(x + 1.0, 100.0)),
            Step::Line(Point::new(x, 100.0)),
            Step::Close,
        ]);
    }
    assert!(sdf::fillable(&bars, 2.0));
    let mut path = Vec::with_capacity(401);
    for i in 0..400 {
        let x = if i % 2 == 0 { 0.0 } else { 100.0 };
        let point = Point::new(x, f64::from((i * 37) % 101) / 50.0);
        path.push(if i == 0 {
            Step::Move(point)
        } else {
            Step::Line(point)
        });
    }
    path.push(Step::Close);
    assert!(!sdf::fillable(&path, 2.0));
}

#[test]
fn curves_keep_their_endpoints_and_stay_within_tolerance() {
    let a = Point::new(3.0, 40.0);
    let b = Point::new(60.0, -20.0);
    let c = Point::new(90.0, 75.0);
    let d = Point::new(140.0, 10.0);
    for (step, end) in [(Step::Quad(b, c), c), (Step::Cubic(b, c, d), d)] {
        let outline = sdf::segments(&[Step::Move(a), step, Step::Close], 0.1, sdf::SEGMENT_LIMIT)
            .expect("closed curve");
        assert_eq!(outline[..2], [a.x as f32, a.y as f32]);
        let (lines, rest) = outline.as_chunks::<4>();
        assert!(rest.is_empty());
        let (closing, pieces) = lines.split_last().expect("closing segment");
        assert_eq!(
            *closing,
            [end.x as f32, end.y as f32, a.x as f32, a.y as f32]
        );
        assert!(!pieces.is_empty());
        for (i, &[x, y, x1, y1]) in pieces.iter().enumerate() {
            let t = (i as f64 + 0.5) / pieces.len() as f64;
            let u = 1.0 - t;
            let curve = |a, b, c, d| {
                if matches!(step, Step::Quad(..)) {
                    u * u * a + 2.0 * u * t * b + t * t * c
                } else {
                    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                }
            };
            let dx = curve(a.x, b.x, c.x, d.x) - f64::from(x + x1) / 2.0;
            let dy = curve(a.y, b.y, c.y, d.y) - f64::from(y + y1) / 2.0;
            assert!(dx.hypot(dy) < 0.101, "piece {i} of {step:?}");
        }
    }
}

#[test]
fn places_are_rounded_to_whole_pixels() {
    let members = [(Rect::new(10.4, 10.2, 20.0, 20.0), Size::new(9.0, 9.0))];
    let group = FieldUnion::new(&members, Rect::new(0.0, 0.0, 50.0, 50.0), 16.0, 24.0, 1.0)
        .expect("drawable group");
    assert_eq!(&group.parts[0].parameters[..2], &[10.0, 20.0]);
}

#[test]
fn a_group_that_cannot_be_drawn_has_no_plan() {
    let rect = Rect::new(0.0, 0.0, 50.0, 50.0);
    let size = Size::new(10.0, 10.0);
    let union =
        |members: &[(Rect, Size)], bounds| FieldUnion::new(members, bounds, 16.0, 24.0, 2.0);
    assert!(union(&[], rect).is_none());
    for bounds in [
        Rect::new(0.0, 0.0, 5000.0, 50.0),
        Rect::new(2e6, 0.0, 50.0, 50.0),
        Rect::new(0.0, f64::NAN, 50.0, 50.0),
    ] {
        assert!(union(&[(rect, size)], bounds).is_none(), "{bounds:?}");
    }
    for member in [
        Rect::new(0.0, 0.0, 1.0, 20.0),
        Rect::new(0.0, -2e6, 20.0, 20.0),
    ] {
        assert!(
            union(&[(rect, size), (member, size)], rect).is_none(),
            "{member:?}"
        );
    }
    assert!(union(&[(rect, size)], rect).is_some());
}
