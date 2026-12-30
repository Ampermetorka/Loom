#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{
    Point, Rect, Size,
    follow::*,
    policy::{cube_frames, cube_times},
    transforms::{Affine, Matrix},
};
use std::f64::consts::PI;
fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}
fn s(width: f64, height: f64) -> Size {
    Size { width, height }
}
fn g(x: f64, y: f64) -> FollowGeometry {
    FollowGeometry { scale: p(x, y), pivot: p(30., -20.) }
}
fn close(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t)
}
fn check(m: Matrix, q: Point, x: f64, y: f64) {
    let r = m.flattened(q).apply(q);
    close(r.x, x, 1e-9);
    close(r.y, y, 1e-9)
}
const I: Matrix = Matrix::IDENTITY;
const A: Rect = Rect::new(0., 0., 100., 50.);
const B: Rect = Rect::new(0., 0., 200., 100.);
const O: Point = Point { x: 0., y: 0. };
const EASE: [f64; 4] = [0.42, 0., 0.58, 1.];
#[test]
fn testTheSpaceBetweenTwoLayersIsReadFromFourConvertedPoints() {
    assert_eq!(
        FollowGeometry::new(p(10., 200.), p(12., 200.), p(10., 199.), p(60., 150.), p(45., 170.)),
        FollowGeometry { scale: p(2., -1.), pivot: p(15., -20.) }
    )
}
#[test]
fn testAScaledSourceMovesItsFollowerTowardsTheSharedCentre() {
    let a = g(1., 1.);
    let h = a.scaled(0.5, 0.5);
    check(h, a.pivot, 30., -20.);
    check(h, O, 15., -10.);
    check(h, p(40., 0.), 35., -10.);
    check(a.scaled(2., 1.), p(40., 10.), 50., 10.)
}
#[test]
fn testAScaleIsMeasuredAgainstTheScaleTheSourceRestsAt() {
    let a = g(1., 1.);
    for (r, x, y, u, v) in
        [(2., true, true, 1.5, 1.5), (0., true, true, 3., 3.), (2., true, false, 1.5, 1.), (2., false, true, 1., 1.5)]
    {
        assert_eq!(a.scaled_to(3., r, x, y), a.scaled(u, v))
    }
    assert_eq!(a.scaled_to(2., 2., true, true), I)
}
#[test]
fn testATurnOfTheSourceSwingsItsFollowerAroundTheSourceCentre() {
    let a = g(1., 1.);
    let m = a.turned(PI / 2.);
    check(m, a.pivot, 30., -20.);
    check(m, O, 10., -50.);
    check(m, p(1., 0.), 10., -49.);
    assert_eq!(a.turned(0.), I)
}
#[test]
fn testATurnRunsTheOtherWayInASpaceThatIsFlippedOnOneAxis() {
    let f = g(1., -1.);
    check(f.turned(PI / 2.), O, 50., 10.);
    assert_eq!(f.turned(0.3), g(1., 1.).turned(-0.3));
    assert_eq!(g(-1., -1.).turned(0.3), g(1., 1.).turned(0.3))
}
#[test]
fn testAMoveInsideAMatrixIsScaledIntoTheSpaceOfTheFollower() {
    let a = g(2., -1.);
    assert_eq!(a.relative(I.translated(5., 7., 0.)), I.translated(10., -7., 0.));
    check(a.relative(Matrix::affine(Affine([0.5, 0., 0., 0.5, 0., 20.]))), O, 15., -30.)
}
#[test]
fn testRepeatedMotionIsFollowedOnlyOnTheViewItself() {
    assert!(follows(0., false, false) && follows(1., false, false));
    assert!(!follows(2., false, false) && !follows(0., true, false));
    assert!(follows(f32::INFINITY, true, true))
}
#[test]
fn testOffsetsAreMeasuredFromWhereTheSourceRests() {
    let a = g(1., -1.);
    let axes = [Axis::X, Axis::Y];
    assert_eq!(axes.map(|v| a.offset(12., 2., v)), [10., -10.]);
    assert_eq!(axes.map(Axis::path), ["position.x", "position.y"]);
    assert_eq!(axes.map(Axis::suffix), [".x", ".y"]);
    assert_eq!(axes.map(|v| v.value(p(3., 4.))), [3., 4.])
}
#[test]
fn testAFrameThatGrowsFromItsTopLeftCornerLeavesTheFollowerInPlace() {
    let mut m = FollowedMove::default();
    m.position(p(50., 25.), p(100., 50.));
    assert_eq!(m.offset, p(-50., -25.));
    m.bounds(A, B, CENTER, false);
    assert_eq!(m.offset, O);
    assert_eq!(m.start_offsets(g(1., 1.)).count(), 0)
}
#[test]
fn testAViewThatIsResizedWithItsLayerKeepsTheMoveOfTheCentre() {
    let mut m = FollowedMove::default();
    m.position(p(50., 25.), p(100., 50.));
    m.bounds(A, B, CENTER, true);
    assert_eq!(m.offset, p(-50., -25.));
    let mut c = FollowedMove::default();
    c.bounds(A, B, p(0., 1.), true);
    assert_eq!(c.offset, p(-50., 25.))
}
#[test]
fn testAScrolledOriginMovesTheFollowerTheOtherWay() {
    let mut m = FollowedMove::default();
    m.bounds(A.moved(10., 40.), A, CENTER, false);
    assert_eq!(m.offset, p(-10., -40.))
}
#[test]
fn testAMoveIsSplitIntoTheAxesThatReallyMove() {
    let mut m = FollowedMove::default();
    m.position(p(10.009, 5.), p(10., 25.));
    assert_eq!(m.start_offsets(g(1., -1.)).collect::<Vec<_>>(), [(Axis::Y, 20.)]);
    let v = m.start_offsets(FollowGeometry { scale: p(2., 1.), pivot: O }).collect::<Vec<_>>();
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].0, Axis::X);
    close(v[0].1, 0.018, 1e-9);
    assert_eq!(v[1], (Axis::Y, -20.))
}
#[test]
fn testOnlyAPlainMoveHasACountermove() {
    let m = I.translated(12., -8., 0.);
    assert_eq!(m.countermove(true), Some(I.translated(-12., -8., 0.)));
    assert_eq!(m.countermove(false), Some(I.translated(-12., 8., 0.)));
    for a in [m.scaled(2., 1., 1.), m.scaled(1., 2., 1.), m.rotated(0.1, [0., 0., 1.])] {
        assert!(a.countermove(true).is_none())
    }
}
#[test]
fn testAMatrixWithATurnDepthOrPerspectiveIsNotAScaleAndAMove() {
    let m = Matrix::affine(Affine([2., 0., 0., 3., 4., 5.]));
    assert!(m.only_scales_and_moves() && !m.only_moves());
    for i in [1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 14, 15] {
        let mut a = m;
        a.0[i] += 0.5;
        assert!(!a.only_scales_and_moves())
    }
}
#[test]
fn testAViewThatNeverFadedIsLeftAlone() {
    let mut h = None;
    assert_eq!(next_opacity(1., || unreachable!(), &mut h), None);
    assert_eq!(h, None)
}
#[test]
fn testAnOpacityIsSetOnceAndRemembered() {
    let mut h = None;
    assert_eq!(next_opacity(0.5, || 1., &mut h), Some(0.5));
    assert_eq!(h, Some(0.5));
    assert_eq!(next_opacity(0.5, || 0.5, &mut h), None);
    assert_eq!(h, Some(0.5))
}
#[test]
fn testAnOpacityThatSomethingElseChangedIsSetAgain() {
    let mut h = Some(0.5);
    for x in [0.5, 0.2] {
        assert_eq!(next_opacity(x, || 0.9, &mut h), Some(x))
    }
    assert_eq!(h, Some(0.2))
}
#[test]
fn testFullOpacityComesBackOnceAndIsForgotten() {
    let mut h = Some(0.5);
    assert_eq!(next_opacity(1., || 0.5, &mut h), Some(1.));
    assert_eq!(h, None);
    assert_eq!(next_opacity(1., || 0.3, &mut h), None)
}
#[test]
fn testFullOpacityThatIsAlreadyShownIsOnlyForgotten() {
    let mut h = Some(0.5);
    assert_eq!(next_opacity(1., || 1., &mut h), None);
    assert_eq!(h, None)
}
#[test]
fn testOnlyTheInnermostMovingLevelIsLeftOutOfTheOthers() {
    let mut a = FollowedLevels::default();
    assert_eq!(a.rest(), 1.);
    assert!(!a.add(0.5, || false));
    assert!(a.add(0.25, || true));
    assert!(!a.add(0.5, || true));
    assert_eq!(a.still, 0.25);
    assert_eq!(a.rest(), 0.0625)
}
#[test]
fn testDiscreteFramesSampleIntervalMidpointsInBothDirections() {
    let times: Vec<_> = cube_times().collect();
    let a: Vec<_> = cube_frames(0., 1.).collect();
    let b: Vec<_> = cube_frames(1., 0.).collect();
    assert_eq!(a.len(), 60);
    assert_eq!(times.len(), 61);
    assert_eq!(times[0], 0.);
    assert_eq!(times[60], 1.);
    for i in 0..60 {
        let x = loom_motion::bezier(EASE, (times[i] + times[i + 1]) / 2.);
        close(a[i], x, 1e-6);
        close(b[i], 1. - x, 1e-6)
    }
}
const OLD: Rect = Rect::new(10., 20., 120., 80.);
const NEW: Rect = Rect::new(100., 50., 60., 40.);
const GROUP: ZoomGroup = ZoomGroup { old: OLD, new: NEW };
#[test]
fn testInterruptedZoomUsesPresentedRadiusAndCustomAnchor() {
    let a = ZoomMotion::new(OLD, NEW, p(0.25, 1.), p(0.9, 1.2), 8., Some(30.)).unwrap();
    assert_eq!(a.transform, Affine([2., 0., 0., 2., -75., 10.]));
    let (x, y, b) = a.radius.unwrap();
    close(x, 6., 1e-12);
    assert_eq!((y, b), (20., true))
}
#[test]
fn testRadiusAnimationChecksBothModelAndVisualChange() {
    let f = |a, t| ZoomMotion::new(a, NEW, O, p(1., 0.), 8., t).unwrap().radius.map(|r| r.2);
    assert_eq!(f(OLD, Some(8.)), Some(true));
    assert_eq!(f(OLD, Some(4.)), Some(true));
    assert_eq!(f(NEW, Some(8.005)), Some(false));
    assert_eq!(f(OLD, None), None)
}
#[test]
fn testDescendantsFollowingParentNeedNoExtraTransform() {
    assert_eq!(GROUP.descendant_start(OLD, NEW), None);
    assert_eq!(GROUP.descendant_start(OLD.moved(0.5, -0.5), NEW), None);
    assert!(GROUP.descendant_start(OLD.moved(0.52, 0.), NEW).is_some())
}
#[test]
fn testFixedSizeBadgeCancelsParentScaleInBothDirections() {
    let a = Rect::new(14., 24., 18., 10.);
    let b = Rect::new(104., 54., 18., 10.);
    assert_eq!(GROUP.descendant_start(a, b), Some(Rect::new(102., 52., 9., 5.)));
    assert_eq!(ZoomGroup { old: NEW, new: OLD }.descendant_start(b, a), Some(Rect::new(18., 28., 36., 20.)))
}
#[test]
fn testAFrameReadAfterTheParentMovedStartsAtTheOldPlace() {
    assert_eq!(GROUP.before_move(Rect::new(104., 54., 18., 10.)), Rect::new(14., 24., 18., 10.));
    assert_eq!(GROUP.descendant_start(GROUP.before_move(Rect { origin: NEW.origin, size: OLD.size }), NEW), None)
}
#[test]
fn testDegenerateGeometrySkipsFlipAndFallsBackToUnmappedFrame() {
    assert!(ZoomMotion::new(OLD, Rect::ZERO, O, O, 1., Some(0.)).is_none());
    let a = ZoomGroup { old: Rect::ZERO, new: NEW };
    assert_eq!(a.descendant_start(OLD, NEW), Some(OLD));
    assert_eq!(a.descendant_start(NEW, NEW), None)
}
#[test]
fn testUniformScaleAcceptsSquareZoomAndPixelSnap() {
    for (a, b, c, d, v) in [
        (200., 200., 80., 80., true),
        (179., 178.5, 89.5, 89., true),
        (100., 40., 100., 80., false),
        (100., 100., 50., 80., false),
        (0., 10., 10., 10., false),
    ] {
        assert_eq!(uniform(s(a, b), s(c, d), 0.02), v)
    }
}
#[test]
fn testUniformScaleUsesRelativeToleranceInEitherDirection() {
    let l = s(2000., 2000.);
    for (q, v) in [
        (s(20., 10.), false),
        (s(20., 19.4), false),
        (s(20., 20.), true),
        (s(20., 19.8), true),
        (s(0., 10.), false),
        (s(f64::INFINITY, 10.), false),
        (s(f64::NAN, 10.), false),
    ] {
        assert_eq!(uniform(q, l, 0.02), v);
        assert_eq!(uniform(l, q, 0.02), v)
    }
    let n = s(10., 9.9);
    assert!(uniform(s(10., 10.), l, 0.));
    assert!(!uniform(n, l, 0.));
    assert!(uniform(n, l, 0.02));
    assert!(!uniform(n, l, 0.005))
}
#[test]
fn testFlipMapsNewCornersOntoTheOldFrame() {
    let a = Rect::new(10., 20., 120., 120.);
    let b = Rect::new(40., 70., 48., 48.);
    for q in [O, p(1., 0.), p(0., 1.), p(1., 1.), CENTER] {
        let v = maps(anchor(b, q), b, a, CENTER).unwrap();
        assert_eq!(v, anchor(a, q))
    }
}
#[test]
fn testFlipFromAMidZoomFrameKeepsTheCurrentVisual() {
    let a = Rect::new(16., 18., 90., 90.);
    let b = Rect::new(30., 44., 60., 60.);
    assert_eq!(maps(b.origin, b, a, CENTER), Some(a.origin));
    assert!(frames_match(a, a, 0.51));
    assert!(!frames_match(a, b, 0.51))
}
#[test]
fn testNonUniformFramesStillProduceAFiniteFlip() {
    let a = Rect::new(0., 0., 80., 20.);
    let b = Rect::new(4., 6., 40., 20.);
    let m = flip(a, b, CENTER).unwrap().0;
    assert_eq!((m[0], m[3]), (2., 1.));
    assert!(!uniform(a.size, b.size, 0.02))
}
#[test]
fn testCornerRadiusCompensationKeepsStartAndEndVisuals() {
    assert_eq!(model_radius(8., 2.), 4.);
    assert_eq!(visual_radius(4., 2.), 8.);
    for (a, b, n) in [(8., 2.5, 5), (2., 0.7, 3)] {
        let v: Vec<_> = radius_samples(a, 2., b, 1., n).collect();
        assert_eq!(v.len(), n);
        close(v[0], a / b, 1e-4);
        close(v[n - 1], 2., 1e-4)
    }
}
#[test]
fn testDegenerateSizesRejectFlip() {
    let r = Rect::new(0., 0., 10., 10.);
    assert!(flip(Rect::new(0., 0., 0., 10.), r, CENTER).is_none());
    assert!(maps(p(1., 1.), r, Rect::ZERO, CENTER).is_none())
}
