use crate::{LoomBridgeAnswer, REFUSED_ANSWER, find, keep, with};
use loom_motion::{Edges, GlideFrames, GlidePlan, GlideSamples};
pub use loom_runtime::controls::native_scroll::release_bounce;
use loom_runtime::controls::{
    paging::{self, Paging},
    Point,
    reveal::Item,
    scroll::{Scroller, ScrollerPress},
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

pub fn distance(
    x: f64,
    y: f64,
    precise: bool,
    strip: bool,
    offset: f64,
    furthest: f64,
    horizontal_only: bool,
    passes_wheel: bool,
    rtl: bool,
    pager: bool,
) -> f64 {
    stretch::wheel_distance(
        Point { x, y },
        precise,
        strip.then_some(Strip {
            offset,
            furthest,
            horizontal_only,
            passes_wheel,
            rtl,
            pager,
            rendered: true,
        }),
    )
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

#[repr(C)]
pub struct ScrollPress {
    pub amount: f64,
    pub holds: bool,
    pub moves: bool,
}
pub fn press(point: f64, knob: f64, length: f64, jumps: bool, page: f64) -> ScrollPress {
    match Scroller::press(point, knob, length, jumps, page) {
        ScrollerPress::Holds { grab, moves } => ScrollPress {
            amount: grab,
            holds: true,
            moves,
        },
        ScrollerPress::Pages(amount) => ScrollPress {
            amount,
            holds: false,
            moves: false,
        },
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
}

impl StretchStep {
    pub const EMPTY: Self = Self {
        state: REFUSED_ANSWER,
        offset: f64::NAN,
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
    StretchStep {
        state: keep(|_: &Stretch| 0, || Some(state)),
        offset: output,
    }
}

pub fn settling(id: u64) -> bool {
    with::<Stretch, _>(id, |s| s.settling.is_some()).unwrap_or(false)
}

#[repr(C)]
pub struct StretchPlan {
    glide: GlideResult,
    edges: ScrollEdges,
    time: f64,
    scale: f64,
}

impl StretchPlan {
    pub const EMPTY: Self = Self {
        glide: GlideResult::MISSING,
        edges: ScrollEdges {
            limit: 0.,
            length: 0.,
            top: false,
            bottom: false,
        },
        time: 0.,
        scale: 1.,
    };
}

pub fn snapshot(id: u64) -> StretchPlan {
    let Some(plan) = with::<Stretch, _>(id, |s| s.settling).flatten() else {
        return StretchPlan::EMPTY;
    };
    let e = plan.edges();
    StretchPlan {
        edges: ScrollEdges {
            limit: e.furthest,
            length: e.length,
            top: e.bounces_at_start,
            bottom: e.bounces_at_end,
        },
        time: plan.anchor_time(),
        scale: 1. / plan.momentum().input().tolerance,
        glide: GlideResult::new(plan),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free;

    #[test]
    fn a_skin_chooses_the_knob_width_radius_and_inset() {
        let style = |width, expanded, radius| IndicatorStyle {
            width, expanded, inset: 4., radius, top: 6., bottom: 7., styled: true,
        };
        let unset = style(f64::NAN, f64::NAN, f64::NAN);
        assert_eq!([unset.width(false), unset.width(true)], [Scroller::WIDTH, Scroller::HOVER_WIDTH]);
        let skin = style(8., 11., 2.);
        assert_eq!([skin.width(false), skin.width(true)], [8., 11.]);
        assert_eq!(skin.radius(8., false), 2.);
        assert_eq!(skin.radius(11., true), 5.5);
        assert_eq!(unset.radius(3., false), 1.5);
        assert_eq!(style(8., f64::NAN, 2.).width(true), 8.);
        assert_eq!(style(3., f64::NAN, 2.).width(true), Scroller::HOVER_WIDTH);
        assert_eq!(style(3., f64::NAN, 5.).radius(3., false), 1.5);
    }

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

use loom_runtime::controls::scroll::{PageDirection, ScrollPosition};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Viewport {
    value: f64,
    content: f64,
    length: f64,
    leading: f64,
    trailing: f64,
    horizontal: bool,
}

#[test]
fn the_position_is_a_whole_percent_of_the_way_to_the_end() {
    for (value, percent) in [(333., 33.), (1000., 100.), (-40., 0.), (5000., 100.)] {
        let list = Viewport {
            value,
            content: 1200.,
            length: 200.,
            leading: 0.,
            trailing: 0.,
            horizontal: false,
        };
        let area = list.area(true, false);
        assert!(area.accessible);
        assert_eq!(
            (area.limit, area.fraction, list.position().scrolled_percent()),
            (1000., value / 1000., percent)
        );
        assert!(!list.area(true, true).accessible);
        assert!(!list.area(false, false).accessible);
    }
}

#[test]
fn a_page_is_the_visible_part_less_a_sliver_as_a_percent_of_the_way() {
    let list = Viewport {
        value: 0.,
        content: 1200.,
        length: 200.,
        leading: 10.,
        trailing: 0.,
        horizontal: false,
    };
    let strip = Viewport {
        content: 1300.,
        length: 300.,
        leading: 0.,
        horizontal: true,
        ..list
    };
    let near = Viewport {
        content: 240.,
        length: 220.,
        leading: 0.,
        ..list
    };
    assert!((list.position().page_percent() - 16.6).abs() <= 0.0001);
    assert!((strip.position().page_percent() - 27.6).abs() <= 0.0001);
    assert_eq!(near.position().page_percent(), 100.);
    let empty = Viewport {
        content: 50.,
        ..list
    };
    let (area, position) = (empty.area(true, false), empty.position());
    assert!(!area.accessible);
    assert_eq!(
        (area.limit, area.fraction, position.scrolled_percent(), position.page_percent()),
        (0., 0., 0., 100.)
    );
}

#[test]
fn page_lengths_and_percentage_destinations_use_the_viewport() {
    let list = Viewport {
        value: 0.,
        content: 1200.,
        length: 200.,
        leading: 10.,
        trailing: 0.,
        horizontal: false,
    };
    let strip = Viewport {
        content: 1300.,
        length: 300.,
        leading: 0.,
        horizontal: true,
        ..list
    };
    assert_eq!(list.position().page_length, 166.);
    assert_eq!(strip.position().page_length, 276.);
    let current = Viewport { value: 100., leading: 0., ..list }.position();
    for (percent, offset) in [(0., 0.), (25., 250.), (100., 1000.), (400., 1000.), (-4., 0.), (f64::NAN, 100.)] {
        assert_eq!(current.at_percent(percent), offset);
    }
}

#[repr(C)]
pub struct ScrollPlacement {
    pub offset: f64,
    pub bottom: i8,
}

impl ScrollPlacement {
    pub const UNCHANGED: Self = Self {
        offset: f64::NAN,
        bottom: -1,
    };
}

#[repr(C)]
#[derive(Default)]
pub struct ScrollArea {
    pub limit: f64,
    pub fraction: f64,
    pub accessible: bool,
}

impl Viewport {
    pub fn area(self, scroll: bool, pager: bool) -> ScrollArea {
        let p = self.position();
        ScrollArea {
            limit: p.furthest,
            fraction: if p.furthest > 0. {
                p.value / p.furthest
            } else {
                0.
            },
            accessible: scroll && !pager && p.furthest > 0.,
        }
    }

    pub fn position(self) -> ScrollPosition {
        ScrollPosition {
            value: self.value,
            furthest: (self.content - self.length).max(0.),
            viewport: self.length,
            page_length: ScrollPosition::page_step(
                self.length,
                if self.horizontal {
                    [0., 0.]
                } else {
                    [self.leading, self.trailing]
                },
            ),
            horizontal: self.horizontal,
            sticks_to_bottom: false,
        }
    }

    pub fn turn(self, direction: u8) -> f64 {
        let page = match direction {
            0 => PageDirection::Left,
            1 => PageDirection::Right,
            2 => PageDirection::Up,
            _ => PageDirection::Down,
        };
        self.position().turning(page, None).unwrap_or(f64::NAN)
    }

    pub fn motion(self, delta: f64) -> ScrollPlacement {
        let mut position = self.position();
        if !position.move_by(delta) {
            return ScrollPlacement::UNCHANGED;
        }
        ScrollPlacement {
            offset: position.value,
            bottom: if position.horizontal {
                -1
            } else {
                i8::from(position.sticks_to_bottom)
            },
        }
    }
}


#[repr(C)]
#[derive(Clone, Copy)]
pub struct IndicatorStyle {
    width: f64,
    expanded: f64,
    inset: f64,
    radius: f64,
    top: f64,
    bottom: f64,
    styled: bool,
}
fn value_or(value: f64, fallback: f64) -> f64 {
    if value.is_nan() { fallback } else { value }
}
impl IndicatorStyle {
    pub fn width(self, hover: bool) -> f64 {
        let width = value_or(self.width, Scroller::WIDTH);
        if hover {
            value_or(self.expanded, Scroller::HOVER_WIDTH.max(width))
        } else {
            width
        }
    }
    pub fn inset(self) -> f64 {
        value_or(self.inset, Scroller::INSET)
    }
    pub fn radius(self, width: f64, hover: bool) -> f64 {
        Scroller::radius(width, hover, self.radius)
    }
    pub fn insets(self, top: f64, bottom: f64, chrome_top: f64, chrome_bottom: f64) -> ControlRect {
        let extra = [self.top, self.bottom].map(|v| (!v.is_nan()).then_some(v));
        let [x, y] = Scroller::track_insets([top, bottom], [chrome_top, chrome_bottom], extra);
        ControlRect { x, y, ..Default::default() }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Track {
    top: f64,
    length: f64,
    start: f64,
    track: f64,
    needed: bool,
}
pub fn indicator_track(
    style: IndicatorStyle,
    height: f64,
    content: f64,
    top: f64,
    bottom: f64,
    chrome_top: f64,
    chrome_bottom: f64,
    margin: f64,
    minimum: f64,
) -> Track {
    let insets = style.insets(top, bottom, chrome_top, chrome_bottom);
    let (top, bottom) = if style.styled {
        (insets.x, insets.y)
    } else {
        (top.max(0.), bottom.max(0.))
    };
    let length = height - top - bottom;
    let start = top + margin;
    let track = if minimum > 0. {
        minimum.max(length - margin * 2.)
    } else {
        length - margin * 2.
    };
    let bar = Scroller {
        start,
        track,
        visible: height,
        content,
    };
    Track {
        top,
        length,
        start,
        track,
        needed: (minimum > 0. || length > margin * 2.) && bar.needed(),
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Knob {
    bar: ScrollBar,
    style: IndicatorStyle,
    width: f64,
    normal: f64,
    hover: f64,
    offset: f64,
}
impl Knob {
    pub fn frame(self, expanded: bool, scale: f64) -> ControlRect {
        let bar = Scroller::from(self.bar);
        let (y, height) = bar.knob(self.offset, scale);
        let width = value_or(
            if expanded { self.hover } else { self.normal },
            self.style.width(expanded),
        );
        ControlRect {
            x: self.width - self.style.inset() - width,
            y,
            width,
            height,
        }
    }
    pub fn contains(self, x: f64, y: f64, top: f64, length: f64) -> bool {
        let edge = self.width - Scroller::REACH;
        let left = if self.style.styled {
            edge.min(self.frame(false, f64::NAN).x)
                .min(self.frame(true, f64::NAN).x)
        } else {
            edge
        };
        x >= left && x <= self.width && y >= top && y < top + length
    }
    pub fn drag(self, y: f64, grab: f64, scale: f64) -> f64 {
        Scroller::from(self.bar).offset(y, grab, self.frame(false, scale).height)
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

pub use loom_runtime::controls::stretch::bounce_speed;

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

pub(crate) fn crossed(times: &[f64], offsets: &[f64], origin: f64, kinks: &[f64]) -> Option<GlideSamples> {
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
    let mut result = GlideSamples::default();
    result.times.reserve(count);
    result.offsets.reserve(count);
    for i in 0..count {
        let track = origin + offsets[i];
        if i > 0 && !sorted.is_empty() {
            let prev = origin + offsets[i - 1];
            let low = sorted.partition_point(|&v| v <= prev.min(track));
            let high = sorted.partition_point(|&v| v < prev.max(track));
            if high > low {
                if high - low + result.times.len() > 1_048_576 {
                    return None;
                }
                for at in low..high {
                    let kink = sorted[if prev < track {
                        at
                    } else {
                        low + (high - 1 - at)
                    }];
                    let p = (kink - prev) / (track - prev);
                    result
                        .times
                        .push(times[i - 1] + (times[i] - times[i - 1]) * p);
                    result.offsets.push(prev + (track - prev) * p);
                }
            }
        }
        result.times.push(times[i]);
        result.offsets.push(track);
    }
    Some(result)
}
pub fn follow(times: &[f64], offsets: &[f64], origin: f64, kinks: &[f64]) -> LoomBridgeAnswer {
    keep(
        |s: &GlideSamples| s.times.len(),
        || crossed(times, offsets, origin, kinks),
    )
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
        let result = crossed(&[1., 2., 3.], &[10., 0., 10.], 5., &[7., 13., 7., 5., 15.]).unwrap();
        assert_eq!(result.offsets, [15., 13., 7., 7., 5., 7., 7., 13., 15.]);
        assert_eq!(result.times, [1., 1.2, 1.8, 1.8, 2., 2.2, 2.2, 2.8, 3.]);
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
pub fn slide_delta(
    current: f64,
    offset_x: f64,
    offset_y: f64,
    horizontal: bool,
    anchor: f64,
    top: f64,
    leading: f64,
) -> f64 {
    if anchor.is_finite() {
        anchor - (top + leading - current)
    } else {
        current - if horizontal { offset_x } else { offset_y }
    }
}
pub fn slide_request(distance: f64, bounce: f64) -> f64 {
    let by = distance - bounce;
    if by.abs() > 0.01 { by } else { 0. }
}
pub fn slide_adopt(offset: f64, overscroll: f64, vertical: bool) -> f64 {
    let includes_pull = cfg!(any(target_os = "linux", target_os = "windows"));
    if vertical && !includes_pull { offset + overscroll } else { offset }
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
        assert_eq!(slide_delta(80., 3., 4., false, 27., 75., 2.), 30.);
        assert_eq!(slide_delta(80., 3., 4., true, f64::NAN, 0., 0.), 77.);
        assert_eq!(slide_request(3., 3.005), 0.);
    }

    #[test]
    fn a_pull_is_adopted_once_where_the_page_holds_it() {
        let pulled = [0., -40., -60., -20., 0., 30.];
        let adopted: Vec<f64> = pulled
            .iter()
            .scan(0_f64, |place, &offset| {
                *place = slide_adopt(offset, place.min(0.), true);
                Some(*place)
            })
            .collect();
        if cfg!(any(target_os = "linux", target_os = "windows")) {
            assert_eq!(adopted, pulled);
        } else {
            assert_eq!(slide_adopt(10., -4., true), 6.);
        }
        assert_eq!(slide_adopt(10., -4., false), 10.);
    }
}

#[repr(C)]
#[derive(Default)]
pub struct KnobPress {
    grab: f64,
    offset: f64,
    holds: bool,
    scroll: bool,
    animate: bool,
}
impl Knob {
    pub fn down(self, point: f64, top: f64, scale: f64, jumps: bool, page: f64) -> KnobPress {
        let scale = scale.max(1.);
        let knob = self.frame(true, scale);
        let result = press(point, knob.y + top, knob.height, jumps, page);
        let offset = if !result.holds {
            self.offset + result.amount
        } else if result.moves {
            self.drag(point - top, result.amount, scale)
        } else {
            self.offset
        };
        KnobPress {
            grab: result.amount,
            offset,
            holds: result.holds,
            scroll: result.moves || !result.holds,
            animate: !result.holds,
        }
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;
    #[test]
    fn the_skin_chooses_the_knob_inset() {
        let plain = IndicatorStyle {
            width: f64::NAN,
            expanded: f64::NAN,
            inset: f64::NAN,
            radius: f64::NAN,
            top: f64::NAN,
            bottom: f64::NAN,
            styled: false,
        };
        assert_eq!(plain.inset(), 2.);
        let styled = IndicatorStyle {
            width: 8.,
            expanded: 11.,
            inset: 4.,
            radius: 2.,
            top: 6.,
            bottom: 7.,
            styled: true,
        };
        assert_eq!(styled.inset(), 4.);
    }
    #[test]
    fn skin_gaps_respect_both_scroller_and_chrome_insets() {
        let plain = IndicatorStyle {
            width: f64::NAN,
            expanded: f64::NAN,
            inset: f64::NAN,
            radius: f64::NAN,
            top: f64::NAN,
            bottom: f64::NAN,
            styled: false,
        };
        let styled = IndicatorStyle {
            width: 8.,
            expanded: 11.,
            inset: 4.,
            radius: 2.,
            top: 6.,
            bottom: 7.,
            styled: true,
        };
        for (style, expected) in [
            (plain, [10., 40.]),
            (styled, [36., 47.]),
            (
                IndicatorStyle {
                    top: f64::NAN,
                    ..styled
                },
                [10., 47.],
            ),
        ] {
            let insets = style.insets(10., 40., 30., 20.);
            assert_eq!([insets.x, insets.y], expected);
        }
    }
    #[test]
    fn grabbing_paging_and_jumping_use_the_displayed_knob() {
        let knob = Knob {
            bar: ScrollBar {
                start: 0.,
                track: 200.,
                visible: 200.,
                content: 800.,
            },
            style: IndicatorStyle {
                width: 3.,
                expanded: 8.,
                inset: 0.,
                radius: 2.,
                top: 0.,
                bottom: 0.,
                styled: true,
            },
            width: 500.,
            normal: 3.,
            hover: 8.,
            offset: 200.,
        };
        let frame = knob.frame(true, 2.);
        let grab = knob.down(frame.y + 10. + frame.height * 0.5, 10., 2., false, 180.);
        assert!(grab.holds && !grab.scroll && (grab.grab - 0.5).abs() < 1e-7);
        let page = knob.down(200., 10., 2., false, 180.);
        assert!(page.scroll && page.animate && !page.holds);
        assert_eq!(page.offset, 380.);
        let jump = knob.down(200., 10., 2., true, 180.);
        assert!(jump.holds && jump.scroll && !jump.animate);
        assert_eq!(jump.offset, knob.drag(190., jump.grab, 2.));
    }
}

#[repr(C)]
#[derive(Default)]
pub struct LiveFlight {
    value: f64,
    pub(crate) remaining: f64,
    active: bool,
}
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
                let order = crate::page::navigation::Order {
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
    Some(request::ScrollRequest {
        id: id.to_owned(),
        aim,
        animated,
    })
}
#[cfg(test)]
mod action_tests {
    use super::*;
    #[test]
    fn direct_actions_keep_the_same_defaults_as_document_effects() {
        let aim = |kind, value| request("entry", kind, "end", value, true).map(|r| r.aim);
        assert_eq!(
            aim(0, f64::NAN),
            Some(request::Aim::Anchor(Anchor::End, 0.))
        );
        assert_eq!(aim(1, 10.), Some(request::Aim::Reveal(10.)));
        assert_eq!(aim(2, 25.), Some(request::Aim::Offset(25.)));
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

pub fn path_at(stops: &[f64], at: f64) -> Option<PathFrame> {
    let [x, y, scale, opacity] =
        loom_runtime::display::ScrollPath::from_samples(0., stops)?.sample(at);
    Some(PathFrame {
        time: 0.,
        x,
        y,
        scale,
        opacity,
    })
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
    assert!(path_at(&stops[..9], 5.).is_none());
    assert!(path_at(&[0.; 10], 5.).is_none());
}

pub fn live_event(
    phase: u8,
    vertical: bool,
    follows: bool,
    current: bool,
    offset: f64,
    previous: f64,
) -> u8 {
    if !vertical {
        return 0;
    }
    match phase {
        1 if follows => 1,
        2 if follows && current && previous != offset => 2,
        3 if current => 3,
        _ => 0,
    }
}

#[test]
fn live_events_follow_only_the_claimed_vertical_list() {
    let event = |phase, current, offset| live_event(phase, true, true, current, offset, 20.);
    assert_eq!(event(1, false, 20.), 1);
    assert_eq!(event(2, true, 20.), 0);
    assert_eq!(event(2, true, 21.), 2);
    assert_eq!(event(2, false, 21.), 0);
    assert_eq!(event(3, false, 21.), 0);
    assert_eq!(event(3, true, 21.), 3);
    assert_eq!(live_event(1, false, true, true, 0., 0.), 0);
    assert_eq!(live_event(1, true, false, true, 0., 0.), 0);
}

#[test]
fn the_current_scroll_ends_even_after_the_last_observer_leaves() {
    let removed = |phase, current| live_event(phase, true, false, current, 21., 20.);
    assert_eq!(removed(1, false), 0);
    assert_eq!(removed(2, true), 0);
    assert_eq!(removed(3, false), 0);
    assert_eq!(removed(3, true), 3);
    assert_eq!(live_event(3, false, false, true, 21., 20.), 0);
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
    target: bool,
    keep: bool,
    clear: bool,
    hold: bool,
    release: bool,
    reset: bool,
}

const LATCHED: InstanceId = InstanceId(1);

pub fn router() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(stretch::StripWheel::default())))
}

pub fn lookup(id: u64, phase: u64, momentum: u64) -> Option<bool> {
    let handle = find::<Mutex<stretch::StripWheel>>(id)?;
    let state = handle.lock().ok()?;
    Some(state.needs_target(EventPhase(phase), EventPhase(momentum)))
}

pub fn turn(id: u64, t: TurnInput) -> Option<TurnStep> {
    let handle = find::<Mutex<stretch::StripWheel>>(id)?;
    let mut s = handle.lock().ok()?;
    let mut out = TurnStep::default();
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
    Some(out)
}

#[test]
fn undecided_horizontal_routes_release_the_native_events_on_a_vertical_move() {
    let id = router().id;
    let phase = EventPhase::BEGAN.0;
    assert_eq!(lookup(id, phase, 0), Some(true));
    let send = |phase, y| {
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
    let start = send(phase, 0.);
    assert!(start.target && start.hold && start.clear && start.keep);
    assert_eq!(lookup(id, 4, 0), Some(false));
    assert!(!send(4, 0.).clear);
    let end = send(4, 9.);
    assert!(end.release && end.clear && !end.hold && !end.target);
    assert!(crate::free(id));
}

#[test]
fn segment_wheel_replay_does_not_buffer_the_trackpad_again_in_a_strip() {
    let id = router().id;
    let send = |phase, y, replayed| {
        turn(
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
        .unwrap()
    };
    for (phase, y, replayed) in [(1, 0., true), (4, -1., true), (4, -4., false)] {
        let step = send(phase, y, replayed);
        assert!(step.clear && !step.hold && !step.target && !step.release && !step.keep);
    }
    assert!(send(1, 0., false).hold);
    assert!(crate::free(id));
}

use loom_motion::{SwipeMotion, SwipeState};
#[cfg(test)]
use loom_motion::SwipeParameters;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct SwipeConfig {
    width: f64,
    button_width: f64,
    spacing: f64,
    edge: f64,
    side: f64,
    count: usize,
    destructive: bool,
    scale: f64,
}

#[repr(C)]
#[derive(Default)]
pub struct SwipeInfo {
    state: u8,
    armed: bool,
    rest: bool,
    open: bool,
    expanded: bool,
    count: usize,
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

pub(crate) struct SwipeMotionObject {
    pub motion: Mutex<SwipeMotion>,
    pub sides: Option<Arc<[Vec<Item>; 2]>>,
}

impl SwipeMotionObject {
    pub(crate) fn keep(motion: SwipeMotion, sides: Option<Arc<[Vec<Item>; 2]>>) -> LoomBridgeAnswer {
        keep(|_| 0, || Some(Self { motion: Mutex::new(motion), sides }))
    }
}

pub fn swipe_open(id: u64) -> LoomBridgeAnswer {
    if id == 0 {
        return SwipeMotionObject::keep(SwipeMotion::default(), None);
    }
    let Some(object) = find::<SwipeMotionObject>(id) else {
        return REFUSED_ANSWER;
    };
    let Ok(motion) = object.motion.lock() else {
        return REFUSED_ANSWER;
    };
    SwipeMotionObject::keep(motion.clone(), object.sides.clone())
}

fn swipe_apply<T>(id: u64, apply: impl FnOnce(&mut SwipeMotion) -> T) -> Option<T> {
    let object = find::<SwipeMotionObject>(id)?;
    let mut motion = object.motion.lock().ok()?;
    Some(apply(&mut motion))
}

pub fn paging_open(id: u64) -> LoomBridgeAnswer {
    motion_open::<Paging>(id)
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

#[repr(C)]
pub struct PagingTravel {
    offset: f64,
    neighbor: i64,
}

impl PagingTravel {
    pub fn rest(offset: f64) -> Self {
        Self {
            offset,
            neighbor: -1,
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct PagingStep {
    delta: f64,
    target: i64,
    kind: u8,
    consumed: bool,
    active: bool,
}

pub fn paging_handle(
    id: u64,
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
    motion_apply(id, |state: &mut Paging| {
        let (consumed, step) = state.handle(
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
                state.selected_at_start = Some(frame.selected);
                (1, x)
            }
            Step::Track(x) => (2, x),
            Step::Cancel => {
                state.selected_at_start = None;
                (3, 0.)
            }
            Step::Release(x) => {
                target = frame.release(state, if frame.rtl { -x } else { x });
                (4, x)
            }
            Step::Offer(x) => (5, x),
        };
        PagingStep {
            delta,
            target,
            kind,
            consumed,
            active: state.is_paging(),
        }
    })
    .unwrap_or_default()
}

pub fn paging_record(id: u64, now: f64, selected: i64, previous: f64, offset: f64) -> i64 {
    motion_apply(id, |state: &mut Paging| {
        state.selected_at_start.get_or_insert(selected);
        state.record(now, offset - previous);
        paging::neighbor(selected, offset).unwrap_or(-1)
    })
    .unwrap_or(-1)
}

pub fn paging_release(id: u64, now: f64, frame: PagingFrame) -> i64 {
    motion_apply(id, |state: &mut Paging| {
        let speed = state.velocity(now);
        frame.release(state, speed)
    })
    .unwrap_or(frame.selected)
}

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
    let id = paging_open(0).id;
    let frame = PagingFrame::default();
    assert!(!motion_apply(id, |state: &mut Paging| state.is_paging()).unwrap());
    let began = paging_handle(id, EventPhase::BEGAN.0, 0, 0., 0., 1., false, 0, frame);
    assert_eq!((began.consumed, began.kind), (false, 0));

    let first_move = |answer| {
        paging_handle(
            id,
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
    assert_eq!((offer.consumed, offer.kind, offer.delta), (false, 5, 20.));
    assert!(!offer.active);
    let begin = first_move(if offer.delta > 0. { 1 } else { 2 });
    assert_eq!((begin.consumed, begin.kind, begin.delta), (true, 1, 20.));
    assert!(begin.active);

    let track = paging_handle(
        id,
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
    let release = paging_handle(id, EventPhase::ENDED.0, 0, 0., 0., 1.06, false, 0, frame);
    assert_eq!((release.consumed, release.kind), (false, 4));
    assert!((release.delta - 750.).abs() < 1e-6);
    assert!(!release.active);

    for (momentum, time, consumed) in [
        (EventPhase::CHANGED, 1.08, true),
        (EventPhase::ENDED, 1.1, true),
        (EventPhase::CHANGED, 1.12, false),
    ] {
        let step = paging_handle(id, 0, momentum.0, 0., 0., time, false, 0, frame);
        assert_eq!((step.consumed, step.kind), (consumed, 0));
    }
    assert!(crate::free(id));
}

#[test]
fn a_vertical_gesture_passes_and_an_inverted_horizontal_gesture_can_cancel() {
    let id = paging_open(0).id;
    let frame = PagingFrame::default();
    let vertical = paging_handle(id, EventPhase::BEGAN.0, 0, 2., 15., 2., true, 0, frame);
    assert_eq!((vertical.consumed, vertical.kind), (false, 0));
    assert!(!vertical.active);
    let ignored = paging_handle(id, EventPhase::CHANGED.0, 0, 30., 0., 2.02, true, 0, frame);
    assert_eq!((ignored.consumed, ignored.kind), (false, 0));

    let first_move =
        |answer| paging_handle(id, EventPhase::BEGAN.0, 0, 15., 1., 3., true, answer, frame);
    let offer = first_move(0);
    assert_eq!((offer.consumed, offer.kind, offer.delta), (false, 5, 15.));
    let begin = first_move(1);
    assert_eq!((begin.consumed, begin.kind, begin.delta), (true, 1, 15.));
    let cancel = paging_handle(id, EventPhase::CANCELLED.0, 0, 0., 0., 3.05, true, 0, frame);
    assert_eq!((cancel.consumed, cancel.kind), (true, 3));
    assert!(!cancel.active);
    assert!(crate::free(id));
}

#[test]
fn copied_paging_gestures_can_accept_the_same_move_independently() {
    let frame = PagingFrame::default();
    let first = paging_open(0).id;
    let began = paging_handle(first, EventPhase::BEGAN.0, 0, 0., 0., 1., true, 0, frame);
    assert_eq!(began.kind, 0);
    let second = paging_open(first).id;
    let movement =
        |id, x, answer| paging_handle(id, EventPhase::CHANGED.0, 0, x, 0., 1., true, answer, frame);
    let begin = movement(first, 12., 1);
    assert_eq!((begin.kind, begin.delta, begin.active), (1, 12., true));
    let declined = movement(second, 12., 2);
    assert_eq!((declined.kind, declined.active), (0, false));
    let track = movement(first, 3., 2);
    assert_eq!((track.kind, track.delta, track.active), (2, 3., true));
    assert!(crate::free(first));
    assert!(crate::free(second));
}

#[test]
fn paging_release_checks_the_selection_and_the_remaining_pages() {
    let release = |start, count, disabled| {
        let id = paging_open(0).id;
        if start >= 0 {
            assert_eq!(paging_record(id, 1., start, 0., -80.), start + 1);
        }
        let frame = PagingFrame {
            selected: 1,
            count,
            disabled,
            offset: -80.,
            width: 200.,
            rtl: false,
        };
        let target = paging_release(id, 2., frame);
        assert_eq!(paging_release(id, 2., frame), 1);
        assert!(crate::free(id));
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
        let id = paging_open(0).id;
        let mut frame = PagingFrame {
            selected: 1,
            count: 3,
            width: 200.,
            rtl,
            ..Default::default()
        };
        let start = paging_handle(id, EventPhase::BEGAN.0, 0, -10., 0., 1., false, 1, frame);
        assert!(start.active && start.consumed);
        frame.offset = if rtl { -10. } else { 10. };
        frame.selected = selected;
        let end = paging_handle(id, EventPhase::ENDED.0, 0, 0., 0., 1.02, false, 0, frame);
        assert_eq!((end.kind, end.active, end.target), (4, false, expected));
        assert!(crate::free(id));
    }
}

#[test]
fn paging_record_samples_logical_offsets_and_keeps_the_first_selection() {
    for (selected, expected) in [(1, 2), (0, 0)] {
        let id = paging_open(0).id;
        assert_eq!(paging_record(id, 1., 1, 0., -8.), 2);
        assert_eq!(paging_record(id, 1.01, selected, -8., -12.), selected + 1);
        let frame = PagingFrame {
            selected,
            count: 3,
            offset: -12.,
            width: 200.,
            disabled: false,
            rtl: true,
        };
        assert_eq!(paging_release(id, 1.04, frame), expected);
        assert!(crate::free(id));
    }
}

pub fn swipe_info(id: u64) -> SwipeInfo {
    swipe_apply(id, |motion| SwipeInfo {
        state: match motion.state() {
            SwipeState::Closed => 0,
            SwipeState::Dragging => 1,
            SwipeState::Settling { open: false } => 2,
            SwipeState::Settling { open: true } => 3,
            SwipeState::Open => 4,
            SwipeState::Filling => 5,
        },
        armed: motion.is_armed(),
        rest: motion.is_at_rest(),
        open: motion.wants_open(),
        expanded: motion.is_expanded(),
        count: motion.buttons().len(),
    })
    .unwrap_or_default()
}

#[test]
fn simulated_swipe_frames_do_not_mutate_the_current_drag() {
    let id = swipe_open(0).id;
    swipe_apply(id, |motion| {
        motion.configure(SwipeParameters { width: 320., count: 3, ..Default::default() });
        motion.begin(0.);
        motion.change(120., 50., 400., false);
    }).unwrap();
    let position = |id| swipe_apply(id, |m| m.body().value).unwrap();
    let before = position(id);
    let simulation = swipe_open(id).id;
    assert_eq!(swipe_info(simulation).count, 3);
    assert_eq!(position(simulation), before);
    swipe_apply(simulation, |m| m.settle(0., 0., false, false)).unwrap();
    assert_eq!(position(simulation), 0.);
    assert_eq!(swipe_info(id).state, 1);
    assert_eq!(position(id), before);
    assert!(crate::free(simulation) && crate::free(id));
}

pub fn swipe_parameters(id: u64) -> SwipeConfig {
    swipe_apply(id, |motion| {
        let p = motion.parameters();
        SwipeConfig {
            width: p.width,
            button_width: p.button_width,
            spacing: p.spacing,
            edge: p.edge_inset,
            side: p.side_inset,
            count: p.count,
            destructive: p.is_destructive,
            scale: p.display_scale,
        }
    })
    .unwrap_or_default()
}

use loom_motion::{ButtonLabel, Size as SwipeSize, SwipeIcon, SwipeLayout, SwipeMetrics};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct SwipeLabel {
    title_w: f64,
    title_h: f64,
    icon_w: f64,
    icon_h: f64,
    offset: f64,
    icon: u8,
    fits: u8,
}

#[derive(Default)]
#[repr(C)]
pub struct SwipePlacement {
    scale: f64,
    shape_w: f64,
    shape_h: f64,
    slot: f64,
    title: f64,
    icon: f64,
    radius: f64,
    expansion: f64,
    spacing: f64,
    edge: f64,
    direction: f64,
    width: f64,
    height: f64,
    pixels: f64,
}

#[derive(Default)]
#[repr(C)]
pub struct SwipeHeader {
    offset: f64,
    strip: ControlRect,
    distance: f64,
    opacity: f64,
}

#[derive(Default)]
#[repr(C)]
pub struct SwipeButtonFrame {
    slot: ControlRect,
    opacity: f64,
    scale: f64,
    background: ControlRect,
    radius: f64,
    icon: ControlRect,
    title: ControlRect,
    title_opacity: f64,
}

pub fn swipe_layout(p: SwipePlacement, labels: &[SwipeLabel]) -> LoomBridgeAnswer {
    keep(
        |_| 0,
        || {
            if labels.len() > 16384 || !p.pixels.is_finite() || p.pixels <= 0. {
                return None;
            }
            let metrics = SwipeMetrics {
                scale: p.scale,
                shape: SwipeSize {
                    width: p.shape_w,
                    height: p.shape_h,
                },
                slot_width: p.slot,
                title_width: p.title,
                icon_side: p.icon,
                corner_radius: p.radius,
                expanded_icon_inset: p.expansion,
                spacing: p.spacing,
                edge_inset: p.edge,
            };
            let buttons = labels
                .iter()
                .map(|b| ButtonLabel {
                    title: SwipeSize {
                        width: b.title_w,
                        height: b.title_h,
                    },
                    icon: (b.icon != 0).then_some(SwipeIcon {
                        size: SwipeSize {
                            width: b.icon_w,
                            height: b.icon_h,
                        },
                        offset: b.offset,
                        fits: b.fits != 0,
                    }),
                })
                .collect();
            Some(SwipeLayout {
                metrics,
                buttons,
                direction: p.direction,
                size: SwipeSize {
                    width: p.width,
                    height: p.height,
                },
                scale: p.pixels,
            })
        },
    )
}

pub fn swipe_header(layout: u64, motion: u64) -> Option<SwipeHeader> {
    let layout = find::<SwipeLayout>(layout)?;
    swipe_apply(motion, |m| {
        let h = layout.header(m);
        SwipeHeader {
            offset: h.offset,
            strip: h.strip.into(),
            distance: h.distance,
            opacity: h.surface_opacity,
        }
    })
}

pub fn swipe_button(
    layout: u64,
    motion: u64,
    index: usize,
    distance: f64,
) -> Option<SwipeButtonFrame> {
    let layout = find::<SwipeLayout>(layout)?;
    if index >= layout.buttons.len() {
        return None;
    }
    swipe_apply(motion, |m| {
        let b = layout.button_frame(m, index, distance);
        SwipeButtonFrame {
            slot: b.slot.into(),
            opacity: b.opacity,
            scale: b.scale,
            background: b.background.into(),
            radius: b.radius,
            icon: b.icon.into(),
            title: b.title.into(),
            title_opacity: b.title_opacity,
        }
    })
}

pub fn swipe_icon(layout: u64, motion: u64, index: usize, playing: bool) -> Option<bool> {
    let layout = find::<SwipeLayout>(layout)?;
    swipe_apply(motion, |m| {
        loom_motion::icon_plays_in(m, index, &layout, playing)
    })
}

#[test]
fn a_refused_swipe_layout_neither_places_buttons_nor_plays_icons_during_a_drag() {
    let labels = [SwipeLabel { title_w: 30., title_h: 13., icon_w: 64., icon_h: 32., icon: 1, fits: 1, offset: 0. }; 2];
    let metrics = SwipeMetrics::fit_titles(70., [(30., true); 2].into_iter(), false, 14.);
    let motion = swipe_open(0).id;
    swipe_apply(motion, |m| {
        m.configure(SwipeParameters {
            width: 400., button_width: metrics.shape.width, spacing: metrics.spacing,
            edge_inset: metrics.edge_inset, count: 2, ..Default::default()
        });
        m.begin(0.);
        m.change(104., 0., f64::MAX, false);
    }).unwrap();
    for pixels in [0., -1., f64::NAN, f64::INFINITY] {
        let placement = SwipePlacement {
            scale: metrics.scale, shape_w: metrics.shape.width, shape_h: metrics.shape.height,
            slot: metrics.slot_width, title: metrics.title_width, icon: metrics.icon_side,
            radius: metrics.corner_radius, expansion: metrics.expanded_icon_inset,
            spacing: metrics.spacing, edge: metrics.edge_inset, direction: -1., width: 400., height: 70., pixels,
        };
        let answer = swipe_layout(placement, &labels);
        assert_eq!(answer, crate::REFUSED_ANSWER);
        assert!(swipe_header(answer.id, motion).is_none());
        for i in 0..2 {
            assert!(swipe_button(answer.id, motion, i, 0.).is_none());
        }
        assert!(swipe_icon(answer.id, motion, 0, true).is_none());
    }
    assert!(crate::free(motion));
}

#[test]
fn right_edge_swipe_places_the_strip_and_buttons_on_the_motion_grid() {
    let motion = swipe_open(0).id;
    let layout = swipe_layout(
        SwipePlacement {
            scale: 1.,
            shape_w: 50.,
            shape_h: 40.,
            slot: 50.,
            title: 50.,
            icon: 32.,
            radius: 12.,
            expansion: 4.,
            spacing: 10.,
            edge: 10.,
            direction: -1.,
            width: 300.,
            height: 68.,
            pixels: 2.,
        },
        &[SwipeLabel {
            title_w: 35.,
            title_h: 12.,
            ..Default::default()
        }; 2],
    )
    .id;
    swipe_apply(motion, |m| {
        m.configure(SwipeParameters { width: 300., count: 2, ..Default::default() });
        m.settle(130., 0., false, false);
    }).unwrap();
    let h = swipe_header(layout, motion).unwrap();
    assert_eq!((h.strip.x, h.strip.width, h.offset), (170., 130., -130.));
    let a = swipe_button(layout, motion, 0, h.distance).unwrap();
    let b = swipe_button(layout, motion, 1, h.distance).unwrap();
    assert!(a.slot.x < b.slot.x);
    assert!(swipe_button(layout, motion, 2, h.distance).is_none());
    assert!(crate::free(layout) && crate::free(motion));
}

pub fn autoscroll(rendered: bool, limit: f64, y: f64, top: f64, height: f64) -> f64 {
    if !rendered || !(limit > 0.) || !y.is_finite() {
        return 0.;
    }
    loom_runtime::controls::reorder::Mode::default().autoscroll(
        Point { x: 0., y },
        loom_runtime::model::Frame {
            x: 0.,
            y: top,
            width: 0.,
            height,
        },
    )
}

#[test]
fn autoscroll_requires_a_visible_surface_with_room() {
    let step = |visible, limit, y| autoscroll(visible, limit, y, 20., 40.);
    assert_eq!(step(true, 10., 2.), -18.);
    assert_eq!(step(true, 10., 64.), 4.);
    assert_eq!(step(true, 10., 60.), 0.);
    assert_eq!(step(false, 10., 64.), 0.);
    assert_eq!(step(true, 0., 2.), 0.);
}

pub fn wake_offset(current: f64, limit: f64, distance: f64, shown: f64) -> f64 {
    let next = loom_motion::clamped(current - distance + shown, limit);
    if (current - next).abs() > 0.01 {
        next
    } else {
        f64::NAN
    }
}

#[test]
fn waking_a_host_keeps_the_shown_offset_inside_the_new_bounds() {
    assert_eq!(wake_offset(83., 120., 17., -6.), 60.);
    assert_eq!(wake_offset(83., 40., 17., 0.), 40.);
    assert_eq!(wake_offset(0., 10., 0., 8.), 8.);
    assert!(wake_offset(4., 10., 0.001, 0.).is_nan());
}

#[repr(C)]
#[derive(Default)]
pub struct ViewSwipe {
    distance: f64,
    direction: i32,
    probe: bool,
    keep: bool,
    consumed: bool,
}

pub fn view_swipe(
    phase: u64,
    dx: f64,
    dy: f64,
    distance: f64,
    active: bool,
    enabled: bool,
    rtl: bool,
) -> ViewSwipe {
    let mut step = ViewSwipe {
        distance,
        keep: active,
        ..Default::default()
    };
    match phase {
        1 => {
            step.distance = 0.;
            step.probe = !(dy.abs() > dx.abs());
            step.keep = false;
            step.consumed = dy == 0.;
        }
        4 if active => {
            step.keep = distance != 0. || !(dy.abs() > dx.abs());
            if step.keep {
                step.distance += dx;
                step.consumed = step.distance != 0.;
            }
        }
        8 if active => {
            step.direction =
                loom_runtime::controls::swipe::view_direction(distance, enabled, rtl).unwrap_or(0);
            step.distance = 0.;
            step.keep = false;
            step.consumed = true;
        }
        16 => return ViewSwipe::default(),
        _ => {}
    }
    step
}

#[test]
fn view_swipe_waits_for_changes_and_rechecks_the_target_on_lift() {
    let step = |phase, x, y, distance| view_swipe(phase, x, y, distance, true, true, false);
    assert!(!step(1, 0., 1., 0.).probe);
    assert!(step(1, 0., 0., 0.).probe);
    assert!(!step(4, 1., 2., 0.).keep);
    assert_eq!(step(4, 1., 2., 50.).distance, 51.);
    assert_eq!(step(8, 0., 0., 50.).direction, 0);
    assert_eq!(step(8, 0., 0., 51.).direction, -1);
    assert_eq!(view_swipe(8, 0., 0., 51., true, true, true).direction, 1);
    assert_eq!(view_swipe(8, 0., 0., 51., true, false, true).direction, 0);
    assert!(!step(16, 0., 0., 51.).consumed);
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
