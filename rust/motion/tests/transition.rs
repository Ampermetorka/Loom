#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{Point, Rect, modal::*, pages::*};
fn stage() -> StageGeometry {
    StageGeometry::new(800.)
}
fn d() -> PageMetrics {
    PageMetrics::default()
}
fn plan(a: f64, b: f64, c: f64, d: f64) -> TransitionPlan {
    TransitionPlan { incoming_from: a, incoming_to: b, outgoing_from: c, outgoing_to: d }
}
#[test]
fn testPushSlidesInFromTheTrailingEdgeAndRetreatsTheOutgoingPageByAThird() {
    assert_eq!(stage().transition(true, d(), d(), 0., None, None), plan(800., 0., 0., -267.))
}
#[test]
fn testPopRevealsThePreviousPageFromItsRetreatAndSlidesTheOutgoingPageOut() {
    assert_eq!(
        stage().transition(false, PageMetrics { inset_left: 4., ..d() }, d(), 0., None, None),
        plan(-267., 4., 0., 800.)
    )
}
#[test]
fn testInteractivePopStartsWhereTheSwipeLeftThePage() {
    assert_eq!(stage().transition(false, d(), d(), 320., Some(-120.), None), plan(-120., 0., 320., 800.))
}
#[test]
fn testSlotInsetsNarrowTheRetreatAndScaleTheDuration() {
    let g = StageGeometry { leading: 240., ..stage() };
    assert_eq!(g.transition(true, d(), d(), 0., None, None).outgoing_to, -187.);
    assert!((g.scaled(0.4) - 0.52).abs() <= 1e-4);
    assert!(page_motion(g, 0.4, None).1.is_none())
}
#[test]
fn testFullSlidePushMovesTheOutgoingPageByTheWholeSlot() {
    assert_eq!(
        stage().transition(true, PageMetrics { full_slide: true, ..d() }, d(), 0., None, None).outgoing_to,
        -800.
    )
}
#[test]
fn testKeptLeftPagesStayBesideTheirPredecessor() {
    let m = PageMetrics { keep_left: 300., ..d() };
    assert_eq!(stage().transition(true, m, d(), 0., None, None), plan(800., 300., 0., 0.));
    assert_eq!(
        StageGeometry { exit_x: 1000., ..stage() }.transition(true, d(), m, 300., None, None).outgoing_to,
        1000.
    );
    assert_eq!(stage().transition(false, d(), m, 300., None, None).incoming_from, 0.);
    let a = stage().transition(true, PageMetrics { keep_left: 800., ..d() }, d(), 0., None, None);
    assert_eq!((a.incoming_to, a.outgoing_to), (0., -267.))
}
#[test]
fn testSkinSectionMotionSetsTheShiftDurationAndCurve() {
    let t = timing("easeOut").unwrap();
    let section = SectionMotion::new(0.25, t, Some(60.));
    assert_eq!(stage().transition(true, d(), d(), 0., None, section.shift).outgoing_to, -60.);
    assert_eq!(page_motion(StageGeometry { leading: 240., ..stage() }, 0.4, Some(section)), (0.25, Some(t)))
}
#[test]
fn testZeroDurationStopsAnInFlightSlideAndFade() {
    assert!(slide(0., 200., true, false, || None, 1., true).unwrap().offset.is_some());
    assert!(matches!(fade(1., 0.5, true, false, || None, 1., true), Fade::Animate { .. }));
    assert_eq!(
        slide(200., 40., true, true, || Some(0.), 0., true),
        Some(Slide { target: 40., offset: None, stop: true })
    );
    assert_eq!(fade(0.5, 1., true, true, || Some(1.), 0., true), Fade::Set { opacity: 1., stop: true })
}
#[test]
fn testSwipeMovesBothPagesAndFadesTheActiveOne() {
    let a = SwipeBackPlan::new(stage(), d(), PageMetrics { inset_left: 2., opaque: false, ..d() }, None);
    let v = a.frame(200.);
    assert_eq!(v.active_x, 200.);
    assert_eq!(v.travelled, 200.);
    assert_eq!(v.previous_x, -267. + 200. / 3. + 2.);
    assert_eq!(v.active_opacity, 0.5)
}
#[test]
fn testCancelledSwipeSettlesWhereTheSwipeStartedWithTheSkinsMotion() {
    let a = SwipeBackPlan::new(stage(), d(), d(), None);
    assert_eq!((a.active_rest_x, a.previous_rest_x()), (0., -267.));
    let section = SectionMotion::new(0.25, timing("easeOut").unwrap(), Some(60.));
    let a = SwipeBackPlan::new(stage(), d(), d(), section.shift);
    assert_eq!(a.frame(0.).travelled, 0.);
    assert_eq!((a.active_rest_x, a.previous_rest_x()), (0., -60.));
    assert_eq!(page_motion(stage(), 0.4, Some(section)).0, 0.25)
}
#[test]
fn testLayoutTokensDriveBothSwipeAndTransitionAndRestoreDefaults() {
    let a = NavigationMetrics::tokens(Some(4), None, Some(8));
    let g = a.stage(600.);
    assert_eq!(g.retreat(false, None), -150.);
    assert_eq!(g.swipe(200., 0., -150., false).previous_x, -100.);
    assert_eq!(a.shadow_radius, 8.);
    let a = NavigationMetrics::default();
    assert_eq!(a.stage(600.).retreat(false, None), -200.);
    assert_eq!(a.shadow_radius, 20.)
}
#[test]
fn testMorphSamplesCoverBothEndsAndRetainLiveControlExposure() {
    let control = Rect::new(10., 20., 40., 40.);
    let modal = Rect::new(0., 0., 300., 400.);
    let motion = ModalMotion::new(control, modal, true, None, springs(true));
    let mut a = Morph {
        control,
        style: ModalMorphStyle {
            control_corner_radius: 12.,
            corner_radius: 20.,
            control_corners: Corners::mask(15),
            has_control: true,
            border_width: 1.,
            background_alpha: Some(1.),
            shadow_opacity: 0.26,
        },
        content_size: modal.size,
        anchor: Point { x: 0.5, y: 0.5 },
        landing: None,
    };
    let first = a.frame(&motion, 0.);
    let away = Point { x: 900., y: 900. };
    a.landing = Some(Landing { origin: away, unit: away, ..Landing::new(control, Rect::new(0., 0., 500., 500.)) });
    let live = a.frame(&motion, 0.);
    let last = a.frame(&motion, 1.);
    assert_eq!((first.radius, first.background_opacity, live.background_opacity), (12., 0., 1.));
    assert_eq!(
        (last.control_opacity, last.content_opacity, last.content_scale, last.content_position.y),
        (0., 1., 1., 200.)
    );
    assert!((last.shadow_opacity - 0.26).abs() < 1e-5)
}
#[test]
fn testOnlyAnActiveHorizontalAncestorConsumesTheSwipe() {
    let consumed = |x| SwipeTracker::is_consumed([false, true], |v| v && x > 0.);
    assert!(consumed(1.));
    assert!(!consumed(0.));
    assert!(!SwipeTracker::is_consumed([], |v: bool| v))
}
#[test]
fn testFingerDeltaFollowsScrollDirectionAndLayoutDirection() {
    assert_eq!(SwipeTracker::finger_delta(5., true, false), 5.);
    assert_eq!(SwipeTracker::finger_delta(5., false, false), -5.);
    assert_eq!(SwipeTracker::finger_delta(5., true, true), -5.);
    assert!(SwipeTracker::begins(3., 0.));
    assert!(!SwipeTracker::begins(3., 1.) && !SwipeTracker::begins(0., 0.))
}
#[test]
fn testTheFirstMoveStartsAtZeroAndLaterMovesAccumulateTowardTheDirection() {
    let mut a = SwipeTracker::new(4., 0.);
    assert_eq!(a.direction, Direction::Back);
    a.track(4., 0.01);
    assert!(a.moved());
    assert_eq!(a.distance, 0.);
    a.track(30., 0.02);
    a.track(-10., 0.03);
    assert_eq!(a.distance, 20.);
    let mut b = SwipeTracker::new(-4., 0.);
    assert_eq!(b.direction, Direction::Forward);
    b.track(-4., 0.01);
    b.track(-30., 0.02);
    assert_eq!(b.distance, 30.);
    b.settle(12.);
    assert_eq!(b.distance, 12.)
}
#[test]
fn testFinishingPreservesTravelAndAbortingNeverCommits() {
    let mut a = SwipeTracker::new(2., 0.);
    assert_eq!(a.phase, SwipePhase::Began);
    a.track(2., 0.01);
    a.track(140., 0.02);
    assert_eq!(a.phase, SwipePhase::Changed);
    let b = a.ending(400., 0.03, false, true);
    assert_eq!((b.phase, b.distance), (SwipePhase::Committed, 140.));
    let mut c = a.aborted();
    c.track(60., 0.04);
    c.settle(10.);
    assert_eq!(c.distance, 140.);
    assert_eq!(c.ending(400., 0.05, false, true).phase, SwipePhase::Cancelled);
    assert_eq!(a.ending(400., 0.03, true, true).phase, SwipePhase::Cancelled)
}
#[test]
fn testDistancePastAQuarterCommitsAndACancelNeverFlings() {
    let mut a = SwipeTracker::new(4., 0.);
    a.track(4., 0.2);
    a.track(210., 0.4);
    assert!(a.should_commit(800., 0.41, false, true));
    assert!(!a.should_commit(800., 0.41, true, true));
    assert!(a.should_commit(800., 0.41, true, false));
    a.settle(150.);
    assert!(!a.should_commit(800., 0.41, false, false))
}
fn fast(sign: f64) -> SwipeTracker {
    let mut a = SwipeTracker::new(4. * sign, 0.);
    a.track(4. * sign, 0.008);
    a.track(30. * sign, 0.016);
    a.track(30. * sign, 0.024);
    a
}
#[test]
fn testAFastShortSwipeFlingsOnlyRightAfterItsLastMove() {
    let a = fast(1.);
    assert_eq!(a.distance, 60.);
    assert!(a.velocity > SwipeTracker::FLING_MINIMUM_VELOCITY);
    assert!(a.should_commit(800., 0.03, false, true));
    assert!(!a.should_commit(800., 0.2, false, true));
    assert!(!a.should_commit(800., 0.03, false, false))
}
#[test]
fn testFlingProjectsIntoTheRequestedDirectionAndRequiresAStage() {
    for sign in [-1., 1.] {
        let a = fast(sign);
        assert!(a.should_commit(800., 0.03, false, true));
        assert!(!a.should_commit(0., 0.03, false, false));
        assert!(!a.should_commit(800., 0.03, true, true))
    }
}
#[test]
fn testPreloadedStackShowsOnlyTheFinalPageWithoutMotion() {
    let mut a = ScreenNavigation::new(0);
    a.insert(2, 1);
    assert_eq!(a.push_all(&[]), None);
    assert_eq!(a.push_all(&[1, 2, 1, 3]), Some(3));
    assert_eq!(a.screens(), [0, 2, 1, 3]);
    for v in [3, 1, 2] {
        assert_eq!(a.pop(), Some(v))
    }
    assert_eq!(a.pop(), None)
}
#[test]
fn testStackAndInteractiveTransitionCommitFromTheTrackedDistance() {
    let mut a = ScreenNavigation::new(0);
    a.insert(1, 1);
    let mut q = SwipeTracker::new(5., 0.);
    q.track(5., 0.01);
    q.track(160., 0.02);
    let g = StageGeometry::new(480.);
    let f = g.swipe(q.distance, 0., -160., false);
    q.settle(f.active_x);
    assert!(q.should_commit(480., 0.03, false, true));
    let t = g.transition(false, d(), d(), f.active_x, Some(f.previous_x), None);
    assert_eq!(t.incoming_from, f.previous_x);
    assert_eq!(t.outgoing_to, 480.);
    assert_eq!(a.pop(), Some(1));
    assert_eq!(a.pop(), None);
    assert_eq!(a.screens(), [0])
}
#[test]
fn testAPauseResetsTheVelocity() {
    let mut a = SwipeTracker::new(4., 0.);
    a.track(4., 0.008);
    a.track(40., 0.016);
    a.track(1., 0.5);
    assert_eq!(a.velocity, 0.);
    assert!(!a.should_commit(800., 0.51, false, true))
}
