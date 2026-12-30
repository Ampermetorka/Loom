#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{Curve, CurveKind, Point, Preset, Rect, Timing, element_transition::*, exit_order::*};
use std::sync::Arc;

#[test]
fn testThePrefixStopsBeforeTheLastSeparator() {
    for (id, prefix) in [
        ("tooltip_3", "tooltip"),
        ("row-2_7", "row-2"),
        ("row_2-7", "row_2"),
        ("tooltip", "tooltip"),
        ("_3", ""),
        ("", ""),
    ] {
        assert_eq!(sink_prefix(id), prefix);
    }
}
#[test]
fn testARetiringLayerSinksBelowTheLowestLiveSibling() {
    let owners = [Some("title"), Some("tooltip_1"), Some("tooltip_2"), None];
    assert_eq!(sink_target(3, "tooltip", owners), Some(1));
    assert_eq!(sink_target(3, "", owners), Some(0));
}
#[test]
fn testLayersWithoutAnOwnerDoNotCount() {
    assert_eq!(sink_target(2, "", [None, Some("title"), None]), Some(1));
    assert_eq!(sink_target(2, "tooltip", [None; 3]), None);
}
#[test]
fn testALayerAlreadyBelowItsSiblingsStays() {
    assert_eq!(sink_target(0, "tooltip", [None, Some("tooltip_1")]), None);
    assert_eq!(sink_target(1, "tooltip", [Some("title"), None, Some("tooltip_1")]), None);
    assert_eq!(sink_target(1, "tooltip", [Some("title"), Some("tooltip_1")]), None);
}
#[test]
fn testARemovedViewPlaysTheNearestExitUpToItsRoot() {
    let own = Curve::named("easeIn", 0.7, 0.1);
    let path = |(root, parent, child), top: usize| [(2, child), (1, parent), (0, root)].into_iter().take(3 - top);
    assert_eq!(exit(path(("fade|shrink", "", ""), 0), Some(own), 1.), Some(Exit::Side(0, "shrink")));
    assert_eq!(exit(path(("fade|shrink", "|fade", "pop"), 0), None, 0.), Some(Exit::Side(1, "fade")));
    assert_eq!(exit(path(("fade|shrink", "|fade", "pop|slideLeft"), 0), None, 0.), Some(Exit::Side(2, "slideLeft")));
    assert_eq!(exit(path(("fade|shrink", "none", ""), 0), None, 1.), Some(Exit::Side(1, "none")));
    assert_eq!(exit(path(("fade|shrink", "", ""), 1), Some(own), 1.), Some(Exit::Fade(own)));
    assert_eq!(
        exit(path(("fade|shrink", "fade|", "|"), 1), None, 1.),
        Some(Exit::Fade(Curve::named("linear", 1., 0.)))
    );
    assert_eq!(exit(path(("fade|shrink", "pop", "fade"), 1), None, 0.), None);
}
#[test]
fn testATransitionIsReadByItsSigns() {
    for text in ["fädé|shrink", "🙂|shrink@0.5/0.2/easeIn+blur4/0.3+below+x3", "|shrink|grow"] {
        assert!(sides(text).1.is_some());
    }
    let s = Side::read(sides("🙂é/0.4|né🙂@0.5/0.2/easeIn+blur4/0.3+below+x3").1.unwrap(), |v| v.parse().ok());
    assert_eq!(s.name, "né🙂");
    assert_eq!((s.scale, s.duration, s.blur, s.blur_duration), (Some(0.5), Some(0.2), Some(4.), Some(0.3)));
    assert_eq!(s.timing, Some(Timing::Preset(Preset::EaseIn)));
    assert!(s.sinks);
    assert_eq!(s.offset, Some(Point { x: 3., y: 0. }));
}
#[test]
fn interruption_preserves_the_shown_pose_and_active_deadline() {
    let c = Context {
        frame: Rect::new(0., 0., 40., 30.),
        container_width: None,
        mirrored: false,
        own: None,
        animation: 0.2,
        update_duration: 0.,
        blur_limit: 16.,
    };
    let read = |v| Side::read(v, |v| v.parse().ok());
    let mut m = Moving::entering(read("grow@0.5/1/linear+blur8+x4"), c, 0.);
    let p = m.pose(0.5);
    assert_eq!((p.opacity, p.scale, p.offset.x, p.blur(4., 16.)), (0.5, 0.75, 2., 6.));
    assert!(m.leaving(read("softShrink@0.25/1+blur8"), c, 0.5));
    assert_eq!(m.pose(0.5), p);
    assert!(m.moves(0.69));
    assert!(!m.moves(0.71));
}
#[test]
fn retiring_siblings_chain_and_lifted_views_follow_depth() {
    let order: Arc<[u64]> = Arc::from([10, 20, 30, 40]);
    let ghost =
        |id, at, moved| Leaving { element: id, followers: Followers::from(order.clone(), at), moved, lifted: vec![] };
    let mut leaving = vec![ghost(20, 2, false), ghost(30, 3, false), ghost(5, 1, true), ghost(90, 4, true)];
    leaving[0].lifted.push(5);
    let out = ExitOrder::arrange(&[10, 40], &leaving, |id| id as f64);
    assert_eq!(out.before[&40], [5, 20, 30]);
    assert_eq!(out.last, [90]);
    assert!(out.lifted.contains(&5));
    let stage = Restack { drawn: Arc::from([10, 40]), surviving: &[10, 40], former: &[10, 20, 30, 40] };
    stage.apply([(&mut leaving[0], Some("row"))], |id| (id == 10).then_some("row-10"), |_| 0.);
    let out = ExitOrder::arrange(&[10, 40], &leaving, |_| 0.);
    assert_eq!(out.before[&10], [20]);
}

#[test]
fn retired_content_keeps_its_original_resource_and_scroll_position_until_exit() {
    use loom_motion::retiring::{Draw, Retired, Retiring};
    let mut host = Retiring::default();
    let c = Context {
        frame: Rect::new(4., 6., 12., 15.),
        container_width: Some(40.),
        mirrored: false,
        own: None,
        animation: 0.4,
        update_duration: 0.,
        blur_limit: 16.,
    };
    let side = |s| Side::read(s, |v| v.parse().ok());
    let entered = Moving::entering(side("grow@0.5/1/linear"), c, 0.);
    let resource = Arc::new(String::from("old picture"));
    let weak = Arc::downgrade(&resource);
    let retained = Retired::departing(resource, entered, side("fade/1/linear"), c, 0.5).unwrap().in_scroll(
        11,
        Point { x: 0., y: 2. },
        Point { x: 0., y: 7. },
    );
    let ghost = Leaving { element: 1, followers: Followers::from(Arc::from([1, 2]), 1), moved: false, lifted: vec![3] };
    host.keep(ghost, retained);
    assert!(host.begin(0.5, &[2], true, |_| 0.5, |_| (Point { x: 0., y: 5. }, Point { x: 0., y: 8. })));
    let mut order = vec![];
    host.draw(0.5, &[2], |draw| match draw {
        Draw::Live(id) => order.push(id),
        Draw::Retired { element, visual, pose } => {
            assert_eq!(visual.as_str(), "old picture");
            assert_eq!((pose.opacity, pose.scale, pose.offset.y), (0.5, 0.75, 2.));
            order.push(element);
        }
    });
    assert_eq!(order, [1, 2]);
    assert!(host.lifts(3));
    assert!(!host.begin(1.5, &[2], false, |_| 0.5, |_| panic!()));
    assert!(weak.upgrade().is_none());
    assert!(!host.lifts(3));
}

fn plain(own: Option<Curve>, animation: f64) -> Context {
    Context {
        frame: Rect::new(0., 0., 80., 30.),
        container_width: None,
        mirrored: false,
        own,
        animation,
        update_duration: 0.,
        blur_limit: 16.,
    }
}

fn read_side(text: &str) -> Side<'_> {
    Side::read(text, |v| v.parse().ok())
}

fn enter(text: &str, context: Context) -> Moving {
    Moving::entering(read_side(text), context, 0.)
}

fn leave(text: &str) -> Moving {
    let mut moving = Moving::default();
    assert!(moving.leaving(read_side(text), plain(None, 0.), 0.));
    moving
}

fn follows(moving: &Moving, value: impl Fn(f64) -> f64, curve: Curve) {
    for time in [0., 0.05, 0.1, 0.15, 0.25, 0.3] {
        assert!((value(time) - curve.progress(time)).abs() < 1e-12, "{time} {:?}", moving.pose(time));
    }
}

#[test]
fn a_view_grows_from_the_scale_of_its_transition() {
    let grow = enter("grow@0.5/0.3/linear", plain(None, 0.));
    follows(&grow, |time| (grow.pose(time).scale - 0.5) / 0.5, Curve::named("linear", 0.3, 0.));
    follows(&grow, |time| grow.pose(time).opacity, Curve::named("linear", 0.3, 0.));
    assert_eq!(grow.end(), 0.3);
    let stiff = enter("springGrow", plain(None, 0.));
    follows(&stiff, |time| (stiff.pose(time).scale - 0.2) / 0.8, bouncy());
    follows(&stiff, |time| stiff.pose(time).opacity, Curve::named("easeInOut", 0.2, 0.));
    let soft = enter("nativeSoftGrow", plain(None, 0.));
    let gentle = Curve::new(CurveKind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, 0.3, 0.);
    follows(&soft, |time| (soft.pose(time).scale - 0.1) / 0.9, gentle);
    follows(&soft, |time| soft.pose(time).opacity, Curve::named("easeOut", 0.2, 0.));
    assert_eq!(soft.end(), 0.3);
}

fn bouncy() -> Curve {
    let spring = |spring_duration| Curve::new(CurveKind::Spring { mass: 5., stiffness: 900., damping: 88., spring_duration }, 0.2, 0.);
    let length = spring(0.).playing_duration();
    assert!(length > 0.5);
    spring(length)
}

#[test]
fn a_slide_moves_at_its_own_pace_and_fades_only_when_its_name_says_so() {
    let plain_slide = enter("slideRight/0.4/easeIn", plain(None, 0.));
    follows(&plain_slide, |time| 1. - plain_slide.pose(time).offset.x / 80., Curve::named("easeIn", 0.4, 0.));
    assert!([0., 0.2].iter().all(|&time| plain_slide.pose(time).opacity == 1. && plain_slide.pose(time).scale == 1.));
    let springing = enter("slideRightFade/0.4/spring", plain(None, 0.));
    let gentle = Curve::new(CurveKind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, 0.4, 0.);
    follows(&springing, |time| 1. - springing.pose(time).offset.x / 80., gentle);
    follows(&springing, |time| springing.pose(time).opacity, Curve::named("easeOut", 0.4, 0.));
    let quiet = leave("slideTop");
    assert_eq!((quiet.pose(0.1).opacity, quiet.pose(1.).offset), (1., Point { x: 0., y: -30. }));
    let fading = leave("slideTopFade/0.4/linear");
    follows(&fading, |time| 1. - fading.pose(time).opacity, Curve::named("linear", 0.4, 0.));
}

#[test]
fn an_unknown_name_stays_still_on_entry_and_fades_on_exit() {
    let still = Moving::default().pose(0.);
    for name in ["", "none", "shrink"] {
        let entering = enter(name, plain(None, 0.));
        assert!(!entering.moves(0.) && entering.pose(0.) == still, "{name}");
    }
    assert_eq!(enter("fade", plain(None, 0.)).pose(0.), Pose { opacity: 0., ..still });
    for name in ["grow", "fade"] {
        let exit = leave(name);
        follows(&exit, |time| 1. - exit.pose(time).opacity, Curve::named("easeInOut", 0.2, 0.));
        assert_eq!(exit.pose(0.2), Pose { opacity: 0., ..still }, "{name}");
    }
    assert_eq!(leave("shrink@0.7").pose(0.2).scale, 0.7);
    let stiff = leave("springShrink");
    follows(&stiff, |time| (1. - stiff.pose(time).scale) / 0.8, bouncy());
    let soft = leave("nativeSoftShrink");
    follows(&soft, |time| 1. - soft.pose(time).opacity, Curve::named("easeOut", 0.2, 0.));
}

#[test]
fn a_side_without_a_time_takes_the_curve_of_its_view() {
    let own = Curve::named("easeIn", 0.6, 0.);
    let fade = enter("fade", plain(Some(own), 0.6));
    follows(&fade, |time| fade.pose(time).opacity, own);
    assert_eq!(fade.end(), 0.6);
    assert_eq!((sides("grow|shrink").1, sides("grow").1), (Some("shrink"), None));
}

fn soft(seconds: f64) -> Curve {
    Curve::new(CurveKind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, seconds, 0.)
}

fn stiff(seconds: f64) -> Curve {
    Curve { duration: seconds, ..bouncy() }
}

fn updating(update_duration: f64) -> Context {
    Context { update_duration, ..plain(None, 0.) }
}

#[test]
fn soft_names_grow_on_the_slow_spring_and_leave_by_a_short_fade() {
    for name in ["softGrow", "softGrowHold", "nativeSoftGrow"] {
        let grow = enter(&format!("{name}@1.15/0.4"), plain(None, 0.));
        follows(&grow, |time| (grow.pose(time).scale - 1.15) / -0.15, soft(0.4));
        follows(&grow, |time| grow.pose(time).opacity, Curve::named("easeOut", 0.2, 0.));
        let exit = leave(name);
        follows(&exit, |time| 1. - exit.pose(time).opacity, Curve::named("easeOut", 0.2, 0.));
        assert_eq!(exit.pose(0.2).scale, 1., "{name}");
    }
    let shrink = leave("softShrink/0.4");
    follows(&shrink, |time| (1. - shrink.pose(time).scale) / 0.9, soft(0.4));
}

#[test]
fn a_pop_settles_by_itself_and_a_bounce_takes_a_fixed_time() {
    for name in ["pop@0.9", "scale@0.9/3"] {
        let pop = enter(name, plain(None, 0.));
        assert_eq!(pop.pose(0.).scale, 0.6, "{name}");
        assert!((pop.end() - 1.084422).abs() < 1e-6, "{name} {}", pop.end());
        follows(&pop, |time| pop.pose(time).opacity, Curve::named("linear", 0.2, 0.));
    }
    let bounce = enter("bounce/3", plain(None, 0.));
    follows(&bounce, |time| (bounce.pose(time).scale - 0.1) / 0.9, stiff(0.3));
    follows(&bounce, |time| bounce.pose(time).opacity, Curve::named("easeOut", 0.2, 0.));
    assert_eq!(enter("bounce@0.4", plain(None, 0.)).pose(0.).scale, 0.4);
}

#[test]
fn a_leading_slide_starts_outside_its_container() {
    let frame = Rect::new(30., 5., 60., 20.);
    for (container_width, mirrored, x) in [(Some(200.), false, -90.), (Some(200.), true, 170.), (None, true, 60.)] {
        let slide = enter("slideLeading", Context { frame, container_width, mirrored, ..plain(None, 0.) });
        follows(&slide, |time| 1. - slide.pose(time).offset.x / x, Curve::named("easeOut", 0.2, 0.));
        follows(&slide, |time| slide.pose(time).opacity, Curve::named("easeOut", 0.2, 0.));
    }
    let slide = enter("slide", plain(None, 0.));
    follows(&slide, |time| 1. - slide.pose(time).offset.y / 12., Curve::named("easeOut", 0.25, 0.));
    follows(&slide, |time| slide.pose(time).opacity, Curve::named("linear", 0.25, 0.));
}

#[test]
fn a_fade_takes_the_curve_of_its_side_then_of_the_view_then_of_the_update() {
    let own = Curve::named("easeIn", 0.7, 0.1);
    let fades = |text: &str, context: Context, curve: Curve| {
        let fade = enter(text, context);
        follows(&fade, |time| fade.pose(time).opacity, curve);
        assert!((fade.end() - curve.delay - curve.duration).abs() < 1e-12, "{text}");
    };
    for name in ["fade", "opacity"] {
        let context = Context { update_duration: 1., ..plain(Some(own), 0.7) };
        fades(&format!("{name}/0.4/linear"), context, Curve::named("linear", 0.4, 0.));
        fades(&format!("{name}/0.4/spring"), context, soft(0.4));
        fades(&format!("{name}/0.4"), context, Curve::named("easeInOut", 0.4, 0.));
        fades(name, context, own);
        fades(name, updating(0.3), Curve::named("linear", 0.3, 0.));
        fades(name, updating(0.), Curve::named("linear", 0.2, 0.));
        for update in [0., 0.25, 1.] {
            fades(&format!("{name}/0.5"), updating(update), Curve::named("easeInOut", 0.5, 0.));
        }
    }
    fades("fade/0/spring", updating(0.), soft(0.001));
}

#[test]
fn a_view_without_a_transition_fades_only_in_an_animated_update() {
    for name in ["", "unknown"] {
        let fade = enter(name, updating(0.25));
        follows(&fade, |time| fade.pose(time).opacity, Curve::named("easeOut", 0.25, 0.));
        assert_eq!(enter(name, updating(0.)).pose(0.).opacity, 1., "{name}");
    }
}

#[test]
fn a_side_shifts_by_its_slide_and_its_offset() {
    let own = Curve::named("easeIn", 0.7, 0.1);
    let paced = Curve::named("easeInOut", 0.4, 0.);
    for (text, x, y, curve) in [
        ("fade+x5+y-7", 5., -7., own),
        ("fade/0.4+y6", 0., 6., paced),
        ("fade/0.4/spring+y6", 0., 6., soft(0.4)),
        ("slideLeft/0.4/spring", -80., 0., soft(0.4)),
        ("slideTopFade@12/0.4", 0., -12., paced),
    ] {
        let shift = enter(text, plain(Some(own), 0.7));
        let left = |time| {
            let at = shift.pose(time).offset;
            1. - (at.x + at.y) / (x + y)
        };
        assert_eq!(shift.pose(0.).offset, Point { x, y }, "{text}");
        follows(&shift, left, curve);
    }
    let both = enter("slideBottom/0.4+x5", plain(Some(own), 0.7));
    assert_eq!(both.pose(0.).offset, Point { x: 5., y: 30. });
    for (text, x, y, curve) in [
        ("slideRight/0.4+x5", 80., 0., paced),
        ("slideBottomFade@9/0.4/spring", 0., 9., soft(0.4)),
        ("fade/0.4+x5+y-7", 5., -7., paced),
        ("fade/0.4/spring+y6", 0., 6., paced),
    ] {
        let shift = leave(text);
        follows(&shift, |time| (shift.pose(time).offset.x + shift.pose(time).offset.y) / (x + y), curve);
        assert_eq!(shift.pose(1.).offset, Point { x, y }, "{text}");
    }
    assert_eq!(enter("fade+x0+y0", plain(None, 0.)).pose(0.).offset, Point::default());
    assert_eq!(leave("fade+x0").pose(1.).offset, Point::default());
    assert_eq!(leave("slideLeft@inf").pose(1.).offset.x, -100_000.);
}

#[test]
fn a_view_shrinks_at_the_pace_of_its_side_and_fades() {
    let paced = Curve::named("easeInOut", 0.4, 0.);
    for (text, to, scale, fade) in [
        ("shrink/0.4", 0.2, paced, paced),
        ("shrink/0.4/spring", 0.2, paced, soft(0.4)),
        ("springShrink@0.5/0.4", 0.5, stiff(0.4), paced),
        ("springShrink/0.4/spring", 0.2, stiff(0.4), soft(0.4)),
        ("nativeSoftShrink/0.4", 0.1, soft(0.4), Curve::named("easeOut", 0.2, 0.)),
    ] {
        let exit = leave(text);
        follows(&exit, |time| (1. - exit.pose(time).scale) / (1. - to), scale);
        follows(&exit, |time| 1. - exit.pose(time).opacity, fade);
    }
    for text in ["fade/0.4", "grow/0.4", "bounce/0.4", "/0.4"] {
        let exit = leave(text);
        follows(&exit, |time| 1. - exit.pose(time).opacity, paced);
        assert_eq!(exit.pose(1.).scale, 1., "{text}");
    }
    let spring = leave("fade/0.4/spring");
    follows(&spring, |time| 1. - spring.pose(time).opacity, soft(0.4));
    let slide = leave("slideLeftFade/0.4/spring");
    follows(&slide, |time| 1. - slide.pose(time).opacity, Curve::named("easeOut", 0.4, 0.));
}

#[test]
fn a_blur_runs_between_its_side_and_the_view_within_the_limit() {
    let limit = 30.;
    let context = Context { blur_limit: limit, ..plain(None, 0.) };
    let sides = |text: &str| {
        let mut exit = Moving::default();
        assert!(exit.leaving(read_side(text), context, 0.));
        (enter(text, context), exit)
    };
    let (enter, exit) = sides("fade/0.4+blur8");
    let paced = Curve::named("easeInOut", 0.4, 0.);
    follows(&enter, |time| (8. - enter.pose(time).blur(3., limit)) / 5., paced);
    follows(&exit, |time| (exit.pose(time).blur(5., limit) - 5.) / 3., paced);
    let (enter, exit) = sides("grow/2/spring+blur8/0.1");
    follows(&enter, |time| 1. - enter.pose(time).blur(0., limit) / 8., Curve::named("easeOut", 0.1, 0.));
    follows(&exit, |time| exit.pose(time).blur(0., limit) / 8., Curve::named("easeOut", 0.1, 0.));
    let (enter, exit) = sides("slideLeft+blur8");
    assert_eq!((enter.pose(0.).blur(3., limit), exit.pose(1.).blur(3., limit)), (8., 3.));
    for text in ["fade+blur31", "fade+blur1e300", "fade+blurinf"] {
        let (enter, exit) = sides(text);
        assert_eq!((enter.pose(0.).blur_radius, exit.pose(1.).blur_radius), (limit, limit), "{text}");
    }
    for text in ["fade", "fade+below", "fade+blur0", "fade+blur-4", "fade+blur"] {
        let (enter, exit) = sides(text);
        assert_eq!((enter.pose(0.).blur(3., limit), exit.pose(1.).blur(3., limit)), (3., 3.), "{text}");
    }
}
