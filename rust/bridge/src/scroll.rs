use crate::{LoomBridgeAnswer, REFUSED_ANSWER, find, keep, with};
use loom_motion::{Edges, GlideFrames, GlidePlan};
#[cfg(test)]
use loom_motion::GlideSamples;
pub use loom_runtime::controls::native_scroll::EditorScroll;
use loom_runtime::controls::{
    paging::{self, Paging},
    Point,
    reveal::Item,
    scroll::Scroller,
    stretch::{self, Strip},
};
use std::sync::{Arc, Mutex};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScrollEdges {
    limit: f64,
    length: f64,
    top: bool,
    bottom: bool,
}

impl From<ScrollEdges> for Edges {
    fn from(e: ScrollEdges) -> Self {
        stretch::edges(e.limit, e.length, e.top, e.bottom, false, true)
    }
}

#[repr(C)]
pub struct GlideResult {
    plan: LoomBridgeAnswer,
    anchor: f64,
    velocity: f64,
    finish: f64,
    rest: f64,
    bounce: f64,
}

impl GlideResult {
    pub const MISSING: Self = Self {
        plan: REFUSED_ANSWER,
        anchor: 0.,
        velocity: 0.,
        finish: 0.,
        rest: 0.,
        bounce: f64::NAN,
    };

    pub fn new(plan: GlidePlan) -> Self {
        Self {
            plan: keep(|_| 0, || Some(plan)),
            anchor: plan.anchor(),
            velocity: plan.momentum().input().velocity,
            finish: plan.finish(),
            rest: plan.rest(),
            bounce: plan.bounce_time().unwrap_or(f64::NAN),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomGlideSample {
    pub offset: f64,
    pub speed: f64,
}

pub fn sample(id: u64, time: f64) -> LoomGlideSample {
    with::<GlidePlan, _>(id, |plan| LoomGlideSample {
        offset: plan.offset(time),
        speed: plan.speed(time),
    })
    .unwrap_or_default()
}

pub fn glide(
    time: f64,
    anchor: f64,
    velocity: f64,
    edges: ScrollEdges,
    scale: f64,
    phase: f64,
    period: f64,
) -> GlideResult {
    GlideResult::new(GlidePlan::new(
        time,
        anchor,
        velocity,
        edges.into(),
        scale,
        Some(GlideFrames::new(phase, period)),
    ))
}

#[cfg(test)]
fn samples(id: u64, start: f64, limit: f64) -> LoomBridgeAnswer {
    keep(
        |s: &GlideSamples| s.times.len(),
        || {
            let plan = find::<GlidePlan>(id)?;
            let end = plan.finish().min(limit).max(start);
            let frames = plan.frames();
            let last = if end == f64::INFINITY { start } else { end };
            let count = (last - start) / frames.period();
            if !start.is_finite()
                || !count.is_finite()
                || count > 65_536.
                || !((start.abs() + frames.phase().abs()) / frames.period() < 1e15)
            {
                return None;
            }
            let mut result = GlideSamples::default();
            plan.samples(start, Some(limit), &mut result);
            Some(result)
        },
    )
}

#[cfg(test)]
mod glide_tests;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScrollBar {
    start: f64,
    track: f64,
    visible: f64,
    content: f64,
}

#[cfg(test)]
pub(super) fn test_bar(start: f64, track: f64, visible: f64, content: f64) -> ScrollBar {
    ScrollBar {
        start,
        track,
        visible,
        content,
    }
}

impl From<ScrollBar> for Scroller {
    fn from(b: ScrollBar) -> Self {
        Self {
            start: b.start,
            track: b.track,
            visible: b.visible,
            content: b.content,
        }
    }
}

use loom_motion::NavigationPlan;
use loom_runtime::{
    layout::request::{self, Anchor},
    model::Frame,
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ControlRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<Frame> for ControlRect {
    fn from(r: Frame) -> Self {
        Self { x: r.x, y: r.y, width: r.width, height: r.height }
    }
}

impl From<ControlRect> for Frame {
    fn from(r: ControlRect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

use loom_runtime::controls::{
    stretch::{Stretch, Tick},
    swipe_wheel::EventPhase,
};

#[repr(C)]
pub struct StretchTick {
    track: ScrollEdges,
    offset: f64,
    delta: f64,
    scale: f64,
    now: f64,
    timestamp: f64,
    phase: u64,
    action: u8,
}

#[repr(C)]
pub struct StretchStep {
    state: LoomBridgeAnswer,
    offset: f64,
    settling: bool,
}

impl StretchStep {
    pub const EMPTY: Self = Self {
        state: REFUSED_ANSWER,
        offset: f64::NAN,
        settling: false,
    };
}

pub fn advance(id: u64, input: StretchTick) -> StretchStep {
    let mut state = with::<Stretch, _>(id, Clone::clone).unwrap_or_default();
    let StretchTick {
        track,
        offset,
        delta,
        scale,
        now,
        timestamp,
        phase,
        action,
    } = input;
    let track = track.into();
    let mut output = offset;
    match action {
        0 => {
            output = state.offset(
                Tick {
                    phase: EventPhase(phase),
                    delta,
                    timestamp,
                    now,
                },
                offset,
                track,
                scale,
            )
        }
        1 => output = state.pull(offset, delta, track, scale),
        2 => state.release(offset, track, scale, now),
        3 => state.settle(offset, delta, track, scale, now),
        4 => state.follow(track, delta),
        5 => output = state.settled_offset(now).unwrap_or(f64::NAN),
        _ => return StretchStep::EMPTY,
    }
    let settling = state.settling.is_some();
    StretchStep {
        state: keep(|_: &Stretch| 0, || Some(state)),
        offset: output,
        settling,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free;

    const TRACK: ScrollEdges = ScrollEdges {
        limit: 2000.,
        length: 500.,
        top: true,
        bottom: true,
    };
    #[test]
    fn a_glide_sample_track_ends_at_its_rest() {
        let glide = glide(1.02, 120., 500., TRACK, 2., 1., 1. / 120.);
        assert!(glide.finish > 1.02 && glide.rest > 120.);
        let keys = samples(glide.plan.id, 1.02, glide.finish);
        let frames = find::<GlideSamples>(keys.id).unwrap();
        assert_eq!(frames.times.len(), keys.length);
        assert_eq!(frames.offsets.last(), Some(&glide.rest));
        assert!(free(keys.id) && free(glide.plan.id));
    }

    #[test]
    fn invalid_sampling_cannot_spin_or_allocate_unbounded_tracks() {
        let plan = glide(0., 120., 3000., TRACK, 2., 0., 1e-30);
        for start in [0., f64::NAN, f64::MAX] {
            assert_eq!(samples(plan.plan.id, start, plan.finish), REFUSED_ANSWER);
        }
        assert!(free(plan.plan.id));
    }

    #[test]
    fn a_glide_without_an_end_keeps_its_start_and_its_rest() {
        let plan = glide(f64::INFINITY, 500., 3000., TRACK, 2., 10., 1. / 120.);
        let keys = samples(plan.plan.id, 10., plan.finish);
        let frames = find::<GlideSamples>(keys.id).unwrap();
        assert_eq!(frames.times, [10., f64::INFINITY]);
        assert_eq!(frames.offsets.last(), Some(&plan.rest));
        assert!(free(keys.id) && free(plan.plan.id));
    }

    #[test]
    fn reveal_and_mirrored_scroll_are_relative_to_the_viewport() {
        use loom_runtime::layout::{box_model::Size, request::Seen, tree::Point};
        let view = Seen {
            viewport: Frame { x: 10., y: 20., width: 200., height: 300. },
            size: Size { width: 200., height: 300. },
            offset: Point { x: 10., y: 120. },
            insets: [0., 0.],
        };
        let row = Frame { x: 70., y: 270., width: 30., height: 40. };
        assert_eq!(request::row_offset(row, view, 8.), None);
        assert_eq!(request::row_offset(row, Seen { insets: [5., 20.], ..view }, 8.), Some(357.));
        let strip = Seen { offset: Point { x: 200., y: 20. }, ..view };
        assert_eq!(request::element_offset(row, strip, true, true, Anchor::Start, 5.), Some(85.));
        assert_eq!(request::element_offset(row, strip, true, false, Anchor::Start, 5.), Some(265.));
    }
}

use loom_runtime::controls::wheel::{Phase as RoutePhase, ScrollOutcome, ScrollRoute};

#[repr(C)]
#[derive(Default)]
pub struct WheelRoute {
    target: u8,
    momentum: u8,
    delivery: u8,
    phase: u8,
    inertia: u8,
    resolved: bool,
    claims: bool,
    needs_hit: bool,
}

pub fn route(
    phase: u64,
    momentum: u64,
    target: bool,
    resolved: bool,
    coasting: bool,
    claims: bool,
    hit: i8,
) -> WheelRoute {
    let mut state =
        ScrollRoute::from_bindings(target.then_some(1), resolved, coasting.then_some(2), claims);
    let phase = RoutePhase::from_flags(phase);
    let momentum = RoutePhase::from_flags(momentum);
    if hit < 0 && state.needs_hit(phase, momentum) {
        return WheelRoute {
            needs_hit: true,
            ..Default::default()
        };
    }
    let outcome = state.route(phase, momentum, || (hit > 0).then_some(3));
    let (target, resolved, coasting, claims) = state.bindings();
    let code = |phase| match phase {
        RoutePhase::None => 0,
        RoutePhase::Began => 1,
        RoutePhase::Ended => 3,
        RoutePhase::Cancelled => 4,
        _ => 2,
    };
    let (delivery, phase, inertia) = match outcome {
        ScrollOutcome::Pass => (0, 0, 0),
        ScrollOutcome::Swallow => (4, 0, 0),
        ScrollOutcome::Deliver {
            instance,
            phase,
            momentum,
        } => (instance as u8, code(phase), code(momentum)),
    };
    WheelRoute {
        target: target.unwrap_or_default() as u8,
        momentum: coasting.unwrap_or_default() as u8,
        delivery,
        phase,
        inertia,
        resolved,
        claims,
        needs_hit: false,
    }
}

#[cfg(test)]
#[repr(C)]
#[derive(Default)]
pub struct Pin {
    edge: bool,
    populated: bool,
}

#[cfg(test)]
pub fn pin(
    held: bool,
    bottom: bool,
    sticky: bool,
    rtl: bool,
    value: f64,
    limit: f64,
    height: f64,
    lead: f64,
    top: f64,
    end: f64,
    padding: f64,
) -> Pin {
    let edge = !held
        && if bottom {
            sticky
        } else if rtl {
            value >= limit - 0.5
        } else {
            value <= 0.5
        };
    Pin {
        edge,
        populated: height - lead > top + end + padding + 0.5,
    }
}

#[cfg(test)]
pub fn pin_target(
    value: f64,
    before: f64,
    after: f64,
    elastic: bool,
    rtl: bool,
    old: f64,
    new: f64,
) -> f64 {
    let next = value + if rtl { old - new } else { new - old };
    if elastic && (value < 0. || value > before + 0.5) {
        next
    } else {
        loom_motion::clamped(next, after)
    }
}

#[cfg(test)]
mod wheel_route_tests {
    use super::*;
    #[test]
    fn resolution_is_lazy_and_lost_momentum_is_swallowed() {
        assert!(!route(32, 0, false, false, false, false, -1).needs_hit);
        assert!(route(1, 0, false, false, false, false, -1).needs_hit);
        let begin = route(1, 0, false, false, false, false, 1);
        assert!(begin.resolved);
        assert_eq!((begin.delivery, begin.target, begin.phase), (3, 3, 1));
        let end = route(8, 0, true, true, false, false, -1);
        assert_eq!((end.delivery, end.momentum, end.phase), (1, 1, 3));
        assert!(!end.resolved && end.claims);
        assert_eq!(route(0, 4, false, false, true, true, -1).delivery, 2);
        let gone = route(0, 8, false, false, false, true, -1);
        assert_eq!(gone.delivery, 4);
        assert!(!gone.claims);
    }

    #[test]
    fn row_pins_follow_the_visible_edge_and_keep_overscroll() {
        assert!(pin(false, false, false, true, 199.5, 200., 40., 0., 0., 0., 0.).edge);
        assert_eq!(pin_target(199., 200., 200., false, true, 10., 1.), 200.);
        assert_eq!(pin_target(-8., 200., 200., true, false, 10., 1.), -17.);
        let mut flight =
            loom_motion::Flight::new(100., 199., 100., true, NavigationPlan::spring(1.), 0.);
        flight.follow(93., 202., None, 0.);
        assert_eq!(flight.to, 202.);
        flight.follow(93., 202., Some(41.), 0.);
        assert_eq!(flight.to, 41.);
    }
}

#[cfg(test)]
use loom_runtime::layout::page::PageLayout;

#[cfg(test)]
pub fn pin_survivor(positions: &[f64], grid: bool) -> isize {
    let mut valid = positions
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, y)| !y.is_nan());
    let choice = if grid || positions.len() == 1 {
        valid.next()
    } else {
        PageLayout::stable_row(&valid.collect::<Vec<_>>(), &mut Vec::new())
    };
    choice.map_or(-1, |(index, _)| index as isize)
}

pub fn stay(
    plan: Option<&GlidePlan>,
    from: f64,
    velocity: f64,
    top: f64,
    bottom: f64,
    height: f64,
    now: f64,
) -> f64 {
    let forward = plan.map_or(velocity >= 0., |p| p.rest() >= p.anchor());
    let time = |offset: f64| {
        if let Some(plan) = plan {
            return plan.time_reaching(offset).max(now);
        }
        let distance = if forward {
            offset - from
        } else {
            from - offset
        };
        if distance <= 0. {
            now
        } else if velocity == 0. {
            f64::INFINITY
        } else {
            now + distance / velocity.abs()
        }
    };
    let above = top - height;
    let (enters, leaves) = if forward {
        (time(above), time(bottom))
    } else {
        (time(bottom), time(above))
    };
    if leaves.is_finite() {
        leaves - enters
    } else {
        f64::INFINITY
    }
}

pub(crate) fn crossed(times: &[f64], offsets: &[f64], origin: f64, kinks: &[f64]) -> Option<Vec<(f64, f64)>> {
    let count = times.len().min(offsets.len());
    if count > 1_048_576 || kinks.len() > 1_048_576 {
        return None;
    }
    let mut sorted = kinks
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .collect::<Vec<_>>();
    sorted.sort_by(f64::total_cmp);
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let track = origin + offsets[i];
        if i > 0 && !sorted.is_empty() {
            let prev = origin + offsets[i - 1];
            let low = sorted.partition_point(|&v| v <= prev.min(track));
            let high = sorted.partition_point(|&v| v < prev.max(track));
            if high > low {
                if high - low + samples.len() > 1_048_576 {
                    return None;
                }
                for at in low..high {
                    let kink = sorted[if prev < track {
                        at
                    } else {
                        low + (high - 1 - at)
                    }];
                    let p = (kink - prev) / (track - prev);
                    samples.push((
                        times[i - 1] + (times[i] - times[i - 1]) * p,
                        prev + (track - prev) * p,
                    ));
                }
            }
        }
        samples.push((times[i], track));
    }
    Some(samples)
}
pub fn follow(times: &[f64], offsets: &[f64], origin: f64, kinks: &[f64]) -> LoomBridgeAnswer {
    crate::bytes(|| {
        let samples = crossed(times, offsets, origin, kinks)?;
        let mut bytes = Vec::with_capacity(samples.len() * 16);
        for (time, offset) in samples {
            bytes.extend_from_slice(&time.to_le_bytes());
            bytes.extend_from_slice(&offset.to_le_bytes());
        }
        Some(bytes)
    })
}
pub fn course(id: u64, from: f64, v: f64, top: f64, bottom: f64, height: f64, now: f64) -> f64 {
    if id == 0 {
        return stay(None, from, v, top, bottom, height, now);
    }
    with::<GlidePlan, _>(id, |plan| {
        stay(Some(plan), from, v, top, bottom, height, now)
    })
    .unwrap_or(f64::INFINITY)
}

#[cfg(test)]
mod anchor_tests {
    use super::*;
    #[test]
    fn offset_crossings_follow_backwards_and_forwards_in_order() {
        let (times, offsets): (Vec<_>, Vec<_>) = crossed(&[1., 2., 3.], &[10., 0., 10.], 5., &[7., 13., 7., 5., 15.]).unwrap().into_iter().unzip();
        assert_eq!(offsets, [15., 13., 7., 7., 5., 7., 7., 13., 15.]);
        assert_eq!(times, [1., 1.2, 1.8, 1.8, 2., 2.2, 2.2, 2.8, 3.]);
    }
    #[test]
    fn order_preserves_the_earliest_surviving_anchor() {
        assert_eq!(pin_survivor(&[50., f64::NAN, 5., 8., 8.], false), 2);
        assert_eq!(pin_survivor(&[50., f64::NAN, 5., 8., 8.], true), 0);
        assert_eq!(pin_survivor(&[f64::NAN], false), -1);
        assert_eq!(stay(None, 50., -10., 30., 55., 5., 0.), 2.5);
    }
}

#[derive(Default, Copy, Clone)]
pub struct Slide {
    pub distance: f64,
    pub action: u8,
}
impl Slide {
    pub fn step(
        distance: f64,
        missing: bool,
        moved: bool,
        vertical: bool,
        bounce: f64,
        scale: f64,
    ) -> Self {
        let invalid = Self {
            action: 2,
            ..Self::default()
        };
        if missing || !distance.is_finite() {
            return invalid;
        }
        if distance.abs() <= 0.01 {
            return Self::default();
        }
        if moved || !vertical {
            return invalid;
        }
        let distance = if bounce == 0. {
            distance
        } else {
            align_bounce(distance, scale)
        };
        Self {
            distance,
            action: 1,
        }
    }
}
pub fn align_bounce(distance: f64, scale: f64) -> f64 {
    if scale > 0. && scale.is_finite() {
        (distance * scale).round() / scale
    } else {
        distance
    }
}
#[cfg(test)]
mod slide_tests {
    use super::*;
    #[test]
    fn the_page_only_slides_one_vertical_scroller() {
        assert_eq!(Slide::step(0.01, false, true, false, 0., 2.).action, 0);
        assert_eq!(Slide::step(0., true, false, true, 0., 2.).action, 2);
        assert_eq!(Slide::step(1., false, true, true, 0., 2.).action, 2);
        assert_eq!(Slide::step(1., false, false, false, 0., 2.).action, 2);
        let step = Slide::step(-1.25, false, false, true, -0.1, 2.);
        assert_eq!((step.action, step.distance), (1, -1.5));
    }
}

#[cfg(test)]
#[repr(C)]
#[derive(Default)]
pub struct LiveFlight {
    value: f64,
    pub(crate) remaining: f64,
    active: bool,
}
#[cfg(test)]
pub fn displayed(old: f64, residual: f64, start: f64, duration: f64, now: f64) -> LiveFlight {
    let remaining = NavigationPlan::remaining(Some(start + duration), now, 0.);
    let active = remaining > 0. && residual.is_finite();
    LiveFlight {
        value: if active { old - residual } else { old },
        remaining: remaining.max(0.),
        active,
    }
}
#[cfg(test)]
mod navigation_live {
    use super::*;
    #[test]
    fn the_next_jump_begins_at_the_visible_position() {
        let jump_displacement =
            |old, presented, target, viewport, limit, replacing, settled, scale| {
                let order = loom_runtime::layout::navigation::Order {
                    old,
                    presented,
                    target,
                    viewport,
                    limit,
                    ..Default::default()
                };
                order.displacement(replacing, settled, scale).0
            };
        let p = displayed(300., 25., 9., 2., 10.);
        assert!(p.active && p.value == 275. && p.remaining == 1.);
        assert_eq!(
            jump_displacement(300., p.value, 325., 200., 1200., true, 325., 2.),
            50.
        );
        assert_eq!(
            jump_displacement(300., p.value, 1125., 200., 1200., true, 1125., 2.),
            200.
        );
        assert_eq!(jump_displacement(300., 300., 700., 200., 700., false, 700., 2.), 400.);
        assert_eq!(jump_displacement(700., 700., 300., 200., 700., false, 300., 2.), -400.);
        let expired = displayed(300., 25., 9., 2., 11.);
        assert!(!expired.active && expired.value == 300. && expired.remaining == 0.);
    }
}

pub fn request(
    id: &str,
    kind: u8,
    anchor: &str,
    number: f64,
    animated: bool,
    duration: f64,
) -> Option<request::ScrollRequest> {
    use request::Aim;
    let value = if number.is_finite() { number } else { 0. };
    let aim = match kind {
        0 => Aim::Anchor(Anchor::named(anchor), value),
        1 => Aim::Reveal(value),
        2 if number.is_finite() => Aim::Offset(number),
        3 if number.is_finite() => Aim::By(number),
        4 => Aim::Centered(if value > 0. { value } else { 1. }),
        5 | 6 => Aim::Minimal {
            top: kind == 5,
            previous: value,
        },
        _ => return None,
    };
    let request = request::ScrollRequest { id: id.to_owned(), aim, animated, duration: None };
    Some(request.lasting(Some(duration)))
}
#[cfg(test)]
mod action_tests {
    use super::*;
    #[test]
    fn direct_actions_keep_the_same_defaults_as_document_effects() {
        let aim = |kind, value| request("entry", kind, "end", value, true, f64::NAN).map(|r| r.aim);
        assert_eq!(
            aim(0, f64::NAN),
            Some(request::Aim::Anchor(Anchor::End, 0.))
        );
        assert_eq!(aim(1, 10.), Some(request::Aim::Reveal(10.)));
        assert_eq!(aim(2, 25.), Some(request::Aim::Offset(25.)));
        for (seconds, animated, duration) in [
            (f64::NAN, true, None),
            (0.07, true, Some(0.07)),
            (60., true, Some(10.)),
            (0., false, Some(0.)),
        ] {
            let asked = request("entry", 2, "", 25., true, seconds).unwrap();
            assert_eq!((asked.animated, asked.duration), (animated, duration));
        }
        assert_eq!(aim(3, -5.), Some(request::Aim::By(-5.)));
        assert_eq!(aim(3, f64::INFINITY), None);
        assert_eq!(aim(4, 2.), Some(request::Aim::Centered(2.)));
        assert_eq!(
            aim(5, 12.),
            Some(request::Aim::Minimal {
                top: true,
                previous: 12.
            })
        );
        assert_eq!(
            aim(6, 5.),
            Some(request::Aim::Minimal {
                top: false,
                previous: 5.
            })
        );
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct PathFrame {
    time: f64,
    x: f64,
    y: f64,
    scale: f64,
    opacity: f64,
}

#[repr(C)]
#[derive(Default)]
pub struct PathRun {
    count: usize,
    scales: bool,
    fades: bool,
}

pub fn path_run(
    stops: &[f64],
    base: f64,
    times: &[f64],
    offsets: &[f64],
    out: &mut [PathFrame],
) -> Option<PathRun> {
    if times.len() != offsets.len() || out.len() != times.len() || times.len() < 2 {
        return None;
    }
    let path = loom_runtime::display::ScrollPath::from_samples(base, stops)?;
    let mut count = 0;
    let (moves, scales, fades) = path.ride(offsets, |index, [x, y, scale, opacity]| {
        out[count] = PathFrame {
            time: times[index],
            x,
            y,
            scale,
            opacity,
        };
        count += 1;
    });
    Some(PathRun {
        count: if moves { count } else { 0 },
        scales,
        fades,
    })
}

#[test]
fn path_tracks_keep_plateau_edges_and_rebase_the_scale() {
    let stops = [0., 0., 1., 2., 1., 10., 20., 3., 3., 0.];
    let mut frames = [PathFrame::default(); 6];
    let times = [0., 1., 2., 3., 4., 5.];
    let path = path_run(&stops, 0., &times, &[0., 0., 0., 5., 10., 10.], &mut frames).unwrap();
    assert!(path.fades && path.scales);
    assert_eq!(path.count, 5);
    assert_eq!(frames[1].time, 2.);
    assert_eq!(
        (frames[2].x, frames[2].y, frames[2].scale, frames[2].opacity),
        (10., 1., 1.25, 0.5)
    );
    assert_eq!(
        path_run(&stops, 0., &times, &[0.; 6], &mut frames)
            .unwrap()
            .count,
        0
    );
    assert!(path_run(&stops[..9], 0., &times, &[5.; 6], &mut frames).is_none());
    assert!(path_run(&[0.; 10], 0., &times, &[5.; 6], &mut frames).is_none());
}

use loom_runtime::{controls::segments_wheel::WheelEvent, identity::InstanceId};

#[repr(C)]
#[derive(Default)]
pub struct TurnInput {
    x: f64,
    y: f64,
    offset: f64,
    limit: f64,
    phase: u64,
    momentum: u64,
    precise: bool,
    replayed: bool,
    present: bool,
    rendered: bool,
    horizontal: bool,
    passes: bool,
    rtl: bool,
    pager: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct TurnStep {
    state: LoomBridgeAnswer,
    target: bool,
    keep: bool,
    clear: bool,
    hold: bool,
    release: bool,
    reset: bool,
    latched: bool,
}

const LATCHED: InstanceId = InstanceId(1);

pub fn turn(id: u64, t: TurnInput) -> Option<TurnStep> {
    let (state, handle) = if id == 0 {
        let opened = keep(|_| 0, || Some(Mutex::new(stretch::StripWheel::default())));
        let handle = find::<Mutex<stretch::StripWheel>>(opened.id)?;
        (opened, handle)
    } else {
        (LoomBridgeAnswer::default(), find::<Mutex<stretch::StripWheel>>(id)?)
    };
    let mut s = handle.lock().ok()?;
    let mut out = TurnStep { state, ..TurnStep::default() };
    let e = WheelEvent {
        token: 1,
        delta: Point { x: t.x, y: t.y },
        phase: EventPhase(t.phase),
        momentum: EventPhase(t.momentum),
        shift: false,
    };
    let mut earlier = Vec::new();
    let available = (t.present && !(t.replayed && t.horizontal)).then_some(Strip {
        offset: t.offset,
        furthest: t.limit,
        horizontal_only: t.horizontal,
        passes_wheel: t.passes,
        rtl: t.rtl,
        pager: t.pager,
        rendered: t.rendered,
    });
    out.target = s
        .route(
            e,
            t.precise,
            &mut earlier,
            || available.map(|_| LATCHED),
            |_| available,
        )
        .is_some();
    out.keep = s.has_target();
    out.hold = out.target && !s.buffered().is_empty();
    out.clear = s.buffered().is_empty() || (out.hold && s.buffered().len() == 1);
    out.release = !earlier.is_empty();
    out.reset = stretch::StripWheel::starts(e.phase) || out.release;
    out.latched = s.is_latched();
    Some(out)
}

#[test]
fn undecided_horizontal_routes_release_the_native_events_on_a_vertical_move() {
    let phase = EventPhase::BEGAN.0;
    let send = |id, phase, y| {
        turn(
            id,
            TurnInput {
                phase,
                y,
                precise: true,
                limit: 40.,
                horizontal: true,
                rendered: true,
                present: true,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let start = send(0, phase, 0.);
    let id = start.state.id;
    assert_ne!(id, 0);
    assert!(start.target && start.hold && start.clear && start.keep && start.latched);
    let mid = send(id, 4, 0.);
    assert_eq!(mid.state.id, 0);
    assert!(!mid.clear);
    let end = send(id, 4, 9.);
    assert!(end.release && end.clear && !end.hold && !end.target && end.latched);
    assert!(crate::free(id));
}

#[test]
fn segment_wheel_replay_does_not_buffer_the_trackpad_again_in_a_strip() {
    let mut id = 0;
    let mut send = |phase, y, replayed| {
        let step = turn(
            id,
            TurnInput {
                phase,
                y,
                precise: true,
                replayed,
                limit: 40.,
                horizontal: true,
                rendered: true,
                present: true,
                ..Default::default()
            },
        )
        .unwrap();
        if step.state.id != 0 {
            id = step.state.id;
        }
        step
    };
    for (phase, y, replayed) in [(1, 0., true), (4, -1., true), (4, -4., false)] {
        let step = send(phase, y, replayed);
        assert!(step.clear && !step.hold && !step.target && !step.release && !step.keep);
    }
    assert!(send(1, 0., false).hold);
    assert!(crate::free(id));
}

fn motion_open<M: Send + Clone + Default + 'static>(id: u64) -> LoomBridgeAnswer {
    keep(
        |_| 0,
        || {
            let next = if id == 0 {
                M::default()
            } else {
                find::<Mutex<M>>(id)?.lock().ok()?.clone()
            };
            Some(Mutex::new(next))
        },
    )
}

fn motion_apply<M: Send + 'static, T>(id: u64, apply: impl FnOnce(&mut M) -> T) -> Option<T> {
    let object = find::<Mutex<M>>(id)?;
    let mut motion = object.lock().ok()?;
    Some(apply(&mut motion))
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PagingFrame {
    pub selected: i64,
    count: i64,
    offset: f64,
    width: f64,
    disabled: bool,
    rtl: bool,
}

impl PagingFrame {
    fn release(self, state: &mut Paging, speed: f64) -> i64 {
        state.release_target(
            self.selected,
            self.count,
            self.disabled,
            self.offset,
            self.width,
            speed,
        )
    }
}

#[cfg(test)]
#[repr(C)]
pub struct PagingTravel {
    offset: f64,
    neighbor: i64,
}

#[repr(C)]
#[derive(Default)]
pub struct PagingStep {
    state: LoomBridgeAnswer,
    delta: f64,
    target: i64,
    kind: u8,
    consumed: bool,
    active: bool,
}

pub fn paging_handle(
    id: u64,
    copy: bool,
    phase: u64,
    momentum: u64,
    dx: f64,
    dy: f64,
    time: f64,
    inverted: bool,
    answer: u8,
    frame: PagingFrame,
) -> PagingStep {
    use paging::Step;
    let (state, handle_id) = if id == 0 || copy {
        let opened = motion_open::<Paging>(id);
        if opened.id == 0 {
            return PagingStep::default();
        }
        (opened, opened.id)
    } else {
        (LoomBridgeAnswer::default(), id)
    };
    motion_apply(handle_id, |paging: &mut Paging| {
        let (consumed, step) = paging.handle(
            EventPhase(phase),
            EventPhase(momentum),
            Point { x: dx, y: dy },
            time,
            inverted,
            |_| (answer != 0).then_some(answer == 1),
        );
        let mut target = frame.selected;
        let (kind, delta) = match step {
            Step::None => (0, 0.),
            Step::Begin(x) => {
                paging.selected_at_start = Some(frame.selected);
                (1, x)
            }
            Step::Track(x) => (2, x),
            Step::Cancel => {
                paging.selected_at_start = None;
                (3, 0.)
            }
            Step::Release(x) => {
                target = frame.release(paging, if frame.rtl { -x } else { x });
                (4, x)
            }
            Step::Offer(x) => (5, x),
        };
        PagingStep {
            state,
            delta,
            target,
            kind,
            consumed,
            active: paging.is_paging(),
        }
    })
    .unwrap_or_else(|| {
        if state.id != 0 {
            crate::free(state.id);
        }
        PagingStep::default()
    })
}

#[cfg(test)]
pub fn paging_offset(
    current: f64,
    delta: f64,
    selected: i64,
    count: i64,
    width: f64,
) -> PagingTravel {
    let offset = paging::offset(current, delta, selected, count, width);
    let neighbor = paging::neighbor(selected, offset)
        .filter(|n| (0..count).contains(n))
        .unwrap_or(-1);
    PagingTravel { offset, neighbor }
}

#[test]
fn a_horizontal_paging_offer_waits_for_the_host_before_tracking() {
    let frame = PagingFrame::default();
    let began = paging_handle(0, false, EventPhase::BEGAN.0, 0, 0., 0., 1., false, 0, frame);
    let id = began.state.id;
    assert_ne!(id, 0);
    assert!(!motion_apply(id, |state: &mut Paging| state.is_paging()).unwrap());
    assert_eq!((began.consumed, began.kind), (false, 0));

    let first_move = |answer| {
        paging_handle(
            id,
            false,
            EventPhase::CHANGED.0,
            0,
            -20.,
            2.,
            1.02,
            false,
            answer,
            frame,
        )
    };
    let offer = first_move(0);
    assert_eq!(offer.state.id, 0);
    assert_eq!((offer.consumed, offer.kind, offer.delta), (false, 5, 20.));
    assert!(!offer.active);
    let begin = first_move(if offer.delta > 0. { 1 } else { 2 });
    assert_eq!((begin.consumed, begin.kind, begin.delta), (true, 1, 20.));
    assert!(begin.active);

    let track = paging_handle(
        id,
        false,
        EventPhase::CHANGED.0,
        0,
        -10.,
        0.,
        1.04,
        false,
        0,
        frame,
    );
    assert_eq!((track.consumed, track.kind, track.delta), (true, 2, 10.));
    let release = paging_handle(id, false, EventPhase::ENDED.0, 0, 0., 0., 1.06, false, 0, frame);
    assert_eq!((release.consumed, release.kind), (false, 4));
    assert!((release.delta - 750.).abs() < 1e-6);
    assert!(!release.active);

    for (momentum, time, consumed) in [
        (EventPhase::CHANGED, 1.08, true),
        (EventPhase::ENDED, 1.1, true),
        (EventPhase::CHANGED, 1.12, false),
    ] {
        let step = paging_handle(id, false, 0, momentum.0, 0., 0., time, false, 0, frame);
        assert_eq!((step.consumed, step.kind), (consumed, 0));
    }
    assert!(crate::free(id));
}

#[test]
fn a_vertical_gesture_passes_and_an_inverted_horizontal_gesture_can_cancel() {
    let frame = PagingFrame::default();
    let vertical = paging_handle(0, false, EventPhase::BEGAN.0, 0, 2., 15., 2., true, 0, frame);
    let id = vertical.state.id;
    assert_ne!(id, 0);
    assert_eq!((vertical.consumed, vertical.kind), (false, 0));
    assert!(!vertical.active);
    let ignored = paging_handle(id, false, EventPhase::CHANGED.0, 0, 30., 0., 2.02, true, 0, frame);
    assert_eq!((ignored.consumed, ignored.kind), (false, 0));

    let first_move =
        |answer| paging_handle(id, false, EventPhase::BEGAN.0, 0, 15., 1., 3., true, answer, frame);
    let offer = first_move(0);
    assert_eq!((offer.consumed, offer.kind, offer.delta), (false, 5, 15.));
    let begin = first_move(1);
    assert_eq!((begin.consumed, begin.kind, begin.delta), (true, 1, 15.));
    let cancel = paging_handle(id, false, EventPhase::CANCELLED.0, 0, 0., 0., 3.05, true, 0, frame);
    assert_eq!((cancel.consumed, cancel.kind), (true, 3));
    assert!(!cancel.active);
    assert!(crate::free(id));
}

#[test]
fn copied_paging_gestures_can_accept_the_same_move_independently() {
    let frame = PagingFrame::default();
    let began = paging_handle(0, false, EventPhase::BEGAN.0, 0, 0., 0., 1., true, 0, frame);
    let first = began.state.id;
    assert_ne!(first, 0);
    assert_eq!(began.kind, 0);
    let movement = |id, copy, x, answer| {
        paging_handle(id, copy, EventPhase::CHANGED.0, 0, x, 0., 1., true, answer, frame)
    };
    let begin = movement(first, true, 12., 1);
    let copied = begin.state.id;
    assert!(copied != 0 && copied != first);
    assert_eq!((begin.kind, begin.delta, begin.active), (1, 12., true));
    let declined = movement(first, false, 12., 2);
    assert_eq!(declined.state.id, 0);
    assert_eq!((declined.kind, declined.active), (0, false));
    let track = movement(copied, false, 3., 2);
    assert_eq!((track.kind, track.delta, track.active), (2, 3., true));
    assert!(crate::free(first));
    assert!(crate::free(copied));
}

#[test]
fn paging_release_checks_the_selection_and_the_remaining_pages() {
    let release = |start, count, disabled| {
        let mut motion = Paging::default();
        if start >= 0 {
            assert_eq!(motion.record_offset(1., start, 0., -80.), start + 1);
        }
        let frame = PagingFrame {
            selected: 1,
            count,
            disabled,
            offset: -80.,
            width: 200.,
            rtl: false,
        };
        let speed = motion.velocity(2.);
        let target = frame.release(&mut motion, speed);
        assert_eq!(frame.release(&mut motion, speed), 1);
        target
    };
    assert_eq!(release(1, 3, false), 2);
    assert_eq!(release(0, 3, false), 1);
    assert_eq!(release(-1, 3, false), 1);
    assert_eq!(release(1, 2, false), 1);
    assert_eq!(release(1, 3, true), 1);
}

#[test]
fn paging_travel_returns_the_neighbor_of_the_clamped_offset() {
    for (delta, offset, neighbor) in [
        (10., 10., 0),
        (-10., -10., 2),
        (0., 0., -1),
        (-250., -200., 2),
    ] {
        let travel = paging_offset(0., delta, 1, 3, 200.);
        assert_eq!((travel.offset, travel.neighbor), (offset, neighbor));
    }
    assert_eq!(paging_offset(0., 10., 0, 3, 200.).neighbor, -1);
    assert_eq!(paging_offset(0., -10., 2, 3, 200.).neighbor, -1);
}

#[test]
fn paging_release_uses_the_original_selection_and_the_direction_of_the_page() {
    for (selected, rtl, expected) in [(1, false, 0), (1, true, 2), (2, false, 2)] {
        let mut frame = PagingFrame {
            selected: 1,
            count: 3,
            width: 200.,
            rtl,
            ..Default::default()
        };
        let start = paging_handle(0, false, EventPhase::BEGAN.0, 0, -10., 0., 1., false, 1, frame);
        let id = start.state.id;
        assert_ne!(id, 0);
        assert!(start.active && start.consumed);
        frame.offset = if rtl { -10. } else { 10. };
        frame.selected = selected;
        let end = paging_handle(id, false, EventPhase::ENDED.0, 0, 0., 0., 1.02, false, 0, frame);
        assert_eq!((end.kind, end.active, end.target), (4, false, expected));
        assert!(crate::free(id));
    }
}

#[test]
fn paging_record_samples_logical_offsets_and_keeps_the_first_selection() {
    for (selected, expected) in [(1, 2), (0, 0)] {
        let mut motion = Paging::default();
        assert_eq!(motion.record_offset(1., 1, 0., -8.), 2);
        assert_eq!(motion.record_offset(1.01, selected, -8., -12.), selected + 1);
        let frame = PagingFrame {
            selected,
            count: 3,
            offset: -12.,
            width: 200.,
            disabled: false,
            rtl: true,
        };
        let speed = motion.velocity(1.04);
        assert_eq!(frame.release(&mut motion, speed), expected);
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn a_scroll_at_its_edge_keeps_the_edge() {
        for (offset, edge) in [(0., true), (0.5, true), (0.6, false), (-3., true), (40., false)] {
            assert_eq!(pin(false, false, false, false, offset, 211., 311., 0., 0., 0., 0.).edge, edge, "{offset}");
            assert!(!pin(true, false, false, false, offset, 211., 311., 0., 0., 0., 0.).edge);
        }
    }

    #[test]
    fn a_chat_stays_at_the_bottom_only_with_content() {
        let chat = pin(false, true, true, false, 60., 211., 311., 0., 0., 0., 0.);
        assert!(chat.edge);
        assert!(chat.populated);
        assert!(!pin(true, true, true, false, 85., 211., 311., 0., 0., 0., 0.).edge);
        assert!(!pin(false, true, false, false, 85., 211., 311., 0., 0., 0., 0.).edge);
        let end = 311. - 100. - 0. - 0.5;
        let empty = pin(false, true, true, false, 85., 211., 311., 0., 100., end, 0.);
        assert!(!empty.populated);
        assert!(empty.edge);
        assert!(pin(false, true, true, false, 85., 211., 311., 0., 100., end - 0.1, 0.).populated);
        assert!(!pin(false, true, true, false, 85., 211., 311., 0.2, 100., end - 0.1, 0.).populated);
    }

    #[test]
    fn the_earliest_longest_run_survives_missing_rows_and_tied_positions() {
        let choices = [None, Some(0), Some(1), Some(2)];
        for length in 0..=7usize {
            for pattern in 0..1usize << (length * 2) {
                let values: Vec<Option<i32>> = (0..length).map(|at| choices[(pattern >> (at * 2)) & 3]).collect();
                let positions: Vec<f64> = values
                    .iter()
                    .map(|value| value.map_or(f64::NAN, |value| value as f64 * 0.5 - 1.))
                    .collect();
                let mut lengths = vec![0; length];
                for i in (0..length).rev() {
                    let Some(start) = values[i] else { continue };
                    lengths[i] = 1;
                    for j in i + 1..length {
                        if values[j].is_some_and(|next| start <= next) {
                            lengths[i] = lengths[i].max(lengths[j] + 1);
                        }
                    }
                }
                let best = lengths.iter().copied().max().filter(|&best| best > 0);
                let expected = best.map_or(-1, |best| lengths.iter().position(|&other| other == best).unwrap() as isize);
                assert_eq!(pin_survivor(&positions, false), expected, "{values:?}");
            }
        }
    }
}
