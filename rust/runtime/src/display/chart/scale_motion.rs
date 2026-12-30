use super::{ChartKind, Charts, ChartSource, ChartStage, Values};
use crate::{
    display::Stage, hashing::Map, layout::tree::Tree, session::EvaluatedProperty, values::Result,
};
use loom_charts::{ChartData, Span, VerticalScale, align_scales, vertical_scale};

pub(super) struct Axes {
    stands: bool,
    kind: ChartKind,
    data: ChartData,
    day: Option<usize>,
    range: Span,
    weights: Vec<f64>,
    left: Span,
    right: Option<Span>,
    visible: [bool; 2],
    header: bool,
    percent: bool,
    animated: bool,
}

impl ChartSource<'_> {
    fn target(&self) -> Result<Axes> {
        let data = self.data(1 << 20)?;
        let selection = self.selection(&data)?;
        let (left, right) = selection
            .y_range(&data, self.kind, None)
            .map_err(|_| crate::values::Error::InvalidReference)?;
        let visible = std::array::from_fn(|i| selection.visible.get(i).copied().unwrap_or(true));
        let animated = self
            .option_value("animated")?
            .map(|v| self.values.truth(v))
            .transpose()?
            .unwrap_or(true);
        let (data, day) = self.pie_day(data);
        Ok(Axes {
            stands: selection.stage == ChartStage::Plot,
            kind: self.shown_kind(),
            data,
            day,
            range: selection.range,
            weights: selection.visible.iter().copied().map(f64::from).collect(),
            left,
            right,
            visible,
            header: selection.header,
            percent: self.kind == ChartKind::Percent,
            animated,
        })
    }
}

pub(super) fn scales(
    left: Span,
    right: Option<Span>,
    height: f64,
    visible: [bool; 2],
    percent: bool,
) -> (VerticalScale, Option<VerticalScale>) {
    let left = vertical_scale(left, height, percent);
    if let Some(right) = right {
        let (a, b) = align_scales(
            left,
            vertical_scale(right, height, false),
            visible[0],
            visible[1],
        );
        (a, Some(b))
    } else {
        (left, None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shown {
    pub left: Span,
    pub right: Option<Span>,
}

impl Shown {
    fn advance(&mut self, target: Self, elapsed: f64) {
        let factor = 1. - (-18. * elapsed.clamp(0.001, 0.05)).exp();
        let mix = |from: Span, to: Span| {
            let lower = from.lower + (to.lower - from.lower) * factor;
            let upper = (from.upper + (to.upper - from.upper) * factor).max(lower + 1e-9);
            Span::new(lower, upper)
        };
        self.left = mix(self.left, target.left);
        self.right = target.right.map(|to| mix(self.right.unwrap_or(to), to));
    }

    fn settle(&mut self, target: Self, moving: bool) -> bool {
        let far = |from: Span, to: Span| {
            (from.lower - to.lower).abs().max((from.upper - to.upper).abs())
                > (to.upper - to.lower).max(1e-6) * 0.002
        };
        let active = moving || far(self.left, target.left)
            || self.right.zip(target.right).is_some_and(|(from, to)| far(from, to));
        if !active {
            *self = target
        }
        active
    }
}

pub struct ChartMotion {
    pub range: Span,
    pub tooltip: std::sync::OnceLock<crate::model::Frame>,
    pub weights: Vec<f64>,
    pub pops: Vec<f64>,
}

impl ChartMotion {
    fn new(axes: &Axes) -> Self {
        Self { tooltip: Default::default(), range: axes.range, weights: axes.weights.clone(), pops: vec![0.; axes.weights.len()] }
    }

    fn follow(&mut self, axes: &Axes, picked: Option<usize>, factor: f64) -> bool {
        let mut moving = false;
        let mut follow = |value: &mut f64, to: f64, tolerance| {
            *value += (to - *value) * factor;
            moving |= (*value - to).abs() > tolerance;
        };
        follow(&mut self.range.lower, axes.range.lower, 0.0001);
        follow(&mut self.range.upper, axes.range.upper, 0.0001);
        for (weight, &to) in self.weights.iter_mut().zip(&axes.weights) {
            follow(weight, to, 0.002);
        }
        for (index, pop) in self.pops.iter_mut().enumerate() {
            follow(pop, f64::from(Some(index) == picked), 0.005);
        }
        moving
    }
}

struct Track {
    axes: Axes,
    view: ChartMotion,
    last: Option<(f64, f64, Shown)>,
    moving: bool,
    waiting: bool,
    labelled: Option<(u64, Span, Option<[f64; 2]>, f64)>,
}

use crate::{controls::charts::PieZoom, layout::{legend::Legend, shapes}};
use loom_motion::{Preset, TimingCurve};

#[derive(Clone)]
struct Face {
    zoom: Option<PieZoom>,
    placeholder: Option<Legend>,
}

struct Transition {
    current: Face,
    leaving: Option<Face>,
    opening: bool,
    start: Option<f64>,
    progress: f64,
    animated: bool,
}

impl Transition {
    fn update(&mut self, face: Face, animated: bool) {
        let reveal = self.current.placeholder.is_some() && face.placeholder.is_none();
        let zoom = self.current.zoom.is_some() != face.zoom.is_some();
        let previous = std::mem::replace(&mut self.current, face);
        self.animated = animated;
        if !animated || self.current.placeholder.is_some() {
            self.leaving = None;
        } else if zoom || reveal {
            self.opening = zoom && !reveal;
            self.leaving = Some(previous);
            self.start = None;
            self.progress = 0.;
        }
    }

    fn advance(&mut self, stage: Stage) -> bool {
        if self.leaving.is_none() { return false; }
        if std::mem::take(&mut self.opening) && !stage.reduces_motion { return true; }
        let time = stage.time - *self.start.get_or_insert(stage.time);
        if stage.reduces_motion || !self.animated || !time.is_finite() || time >= 0.22 {
            self.leaving = None;
        } else {
            self.progress = TimingCurve::new(Preset::EaseOut.control_points()).value(time.max(0.) / 0.22);
        }
        true
    }
}

#[derive(Default)]
pub(crate) struct StepScales {
    transitions: Map<u32, Transition>,
    pub(crate) reduces_motion: bool,
    tracks: Map<u32, Track>,
    pub(super) labels: super::dates::Labels,
    pub moving: bool,
}

impl StepScales {
    pub(crate) fn forget(&mut self, element: u32) {
        self.tracks.remove(&element);
        self.transitions.remove(&element);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub(super) fn needs_labels(
        &mut self,
        element: u32,
        pointed: Option<[f64; 2]>,
        width: f64,
    ) -> bool {
        let Some(track) = self.tracks.get_mut(&element) else {
            return false;
        };
        let shown = Some((self.labels.turn, track.view.range, pointed, width));
        std::mem::replace(&mut track.labelled, shown) != shown
    }

    pub(crate) fn leaving_placeholder(&self, element: u32) -> Option<(&Legend, f64)> {
        let transition = self.transitions.get(&element)?;
        Some((transition.leaving.as_ref()?.placeholder.as_ref()?, transition.progress))
    }

    pub(super) fn previous(&self, element: u32) -> Option<(Option<&PieZoom>, f64)> {
        let transition = self.transitions.get(&element)?;
        let face = transition.leaving.as_ref()?;
        face.placeholder.is_none().then_some((face.zoom.as_ref(), transition.progress))
    }

    pub(super) fn loading(&self, element: u32) -> bool {
        self.transitions.get(&element).is_some_and(|t| t.current.placeholder.is_some())
    }

    pub(crate) fn update(&mut self, element: u32, values: Values<'_>, props: &[EvaluatedProperty], charts: &Charts) {
        let axes = ChartSource::read(values, props).and_then(|mut s| {
            s.choose(charts, element);
            let (legend, loading) = shapes::placeholder(values, s.options)?;
            let animated = s.option_value("animated")?.map(|v| values.truth(v)).transpose()?.unwrap_or(true);
            let current = Face { zoom: charts.pie_zoom(element).cloned(), placeholder: legend.filter(|_| loading.is_some()) };
            if let Some(t) = self.transitions.get_mut(&element) {
                t.update(current, animated && s.error_message()?.is_none());
            } else {
                self.transitions.insert(element, Transition { current, leaving: None, opening: false, start: None, progress: 0., animated });
            }
            s.target()
        });
        if let Ok(axes) = axes {
            if let Some(track) = self.tracks.get_mut(&element)
                && track.last.is_some()
            {
                if track.axes.kind != axes.kind || track.axes.data != axes.data {
                    track.view.range = axes.range;
                }
                if axes.stands && track.view.weights.len() != axes.weights.len() {
                    track.view.weights.clone_from(&axes.weights);
                }
                track.axes = axes;
                track.labelled = None;
            } else if axes.stands {
                self.tracks.insert(
                    element,
                    Track {
                        view: ChartMotion::new(&axes),
                        axes,
                        last: None,
                        moving: false,
                        waiting: false,
                        labelled: None,
                    },
                );
            } else {
                self.tracks.remove(&element);
            }
        } else {
            self.tracks.remove(&element);
        }
    }

    fn track(&self, element: u32) -> Option<&Track> {
        self.tracks.get(&element).filter(|track| track.axes.stands)
    }

    pub(super) fn shown(&self, element: u32) -> Option<Shown> {
        self.track(element)?.last.map(|(_, _, axes)| axes)
    }

    pub(crate) fn moving(&self, element: u32) -> bool {
        self.track(element).is_some_and(|track| track.moving)
            || self.transitions.get(&element).is_some_and(|t| t.leaving.is_some())
    }

    pub(crate) fn view(&self, element: u32) -> Option<&ChartMotion> {
        Some(&self.track(element)?.view)
    }

    pub(crate) fn snap(&mut self, element: u32) {
        if let Some(track) = self.tracks.get_mut(&element) { track.last = None; }
    }

    pub(crate) fn jump(&mut self, element: u32) {
        if let Some(track) = self.tracks.get_mut(&element) {
            track.view.range = track.axes.range;
        }
    }

    pub(crate) fn tick(&mut self, tree: &Tree, stage: Stage, charts: &Charts) -> bool {
        let mut changed = false;
        self.moving = false;
        self.reduces_motion = stage.reduces_motion;
        for transition in self.transitions.values_mut() {
            changed |= transition.advance(stage);
            self.moving |= transition.leaving.is_some();
        }
        for (&element, track) in self
            .tracks
            .iter_mut()
            .filter(|(_, track)| track.axes.stands)
        {
            let axes = &track.axes;
            track.view.tooltip.take();
            let height =
                (tree.n(element).frame.height - if axes.header { 75. } else { 47. }).max(1.);
            let (left, right) = scales(axes.left, axes.right, height, axes.visible, axes.percent);
            let target = Shown {
                left: left.range(),
                right: right.map(|r| r.range()),
            };
            let frame = tree.n(element).frame;
            let picked = charts.hovered(element).and_then(|[x, y]| {
                if axes.kind != ChartKind::Pie {
                    return None;
                }
                let width = (frame.width - 32.).max(1.);
                let point = loom_charts::Point {
                    x: x - 16.,
                    y: y - if axes.header { 40. } else { 12. },
                };
                let center = loom_charts::Point {
                    x: width * 0.5,
                    y: height * 0.5,
                };
                let slices = loom_charts::pie_slices(
                    &axes.data,
                    &[],
                    Some(&track.view.weights),
                    track.view.range,
                    axes.day,
                );
                let index = loom_charts::hit_pie(point, center, width.min(height) * 0.5, &slices)?;
                Some(slices[index].series)
            });
            if track.view.pops.len() != axes.weights.len() {
                let slices = 0..axes.weights.len();
                track.view.pops = slices
                    .map(|index| f64::from(Some(index) == picked))
                    .collect();
            }
            let mut next = target;
            let moved = std::mem::take(&mut track.moving);
            if let Some((h, time, mut shown)) = track.last {
                if axes.animated
                    && !stage.reduces_motion
                    && height == h
                    && stage.time.is_finite()
                    && time.is_finite()
                {
                    let advance = moved && !track.waiting && stage.time > time;
                    track.waiting = (!moved || track.waiting) && stage.time == time;
                    let factor = if advance { 1. - (-18. * (stage.time - time).clamp(0.001, 0.05)).exp() } else { 0. };
                    if advance {
                        shown.advance(target, stage.time - time);
                    }
                    let moving = track.view.follow(axes, picked, factor);
                    track.moving = shown.settle(target, moving);
                    next = shown;
                }
                changed |= Some(next) != track.last.map(|(_, _, v)| v);
            }
            if !track.moving {
                track.waiting = false;
                track.view.range = axes.range;
                track.view.weights.copy_from_slice(&axes.weights);
                for (index, pop) in track.view.pops.iter_mut().enumerate() {
                    *pop = f64::from(Some(index) == picked);
                }
            }
            self.moving |= track.moving;
            changed |= moved || track.moving;
            track.last = Some((height, stage.time, next));
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_goes_the_same_part_of_its_way() {
        let axes = |upper: f64, second: f64| Axes {
            stands: true,
            kind: ChartKind::Line,
            data: ChartData::new(Vec::new(), Vec::new()),
            day: None,
            range: Span::new(0., upper),
            weights: vec![1., second],
            left: Span::new(0., 1.),
            right: None,
            visible: [true; 2],
            header: true,
            percent: false,
            animated: true,
        };
        let part = 1. - (-0.36f64).exp();
        let mut view = ChartMotion::new(&axes(0.5, 1.));
        assert!(!view.follow(&axes(0.5, 1.), None, part));
        assert_eq!(
            (view.range, &view.weights[..]),
            (Span::new(0., 0.5), &[1., 1.][..])
        );
        assert!(view.follow(&axes(1., 0.), None, part));
        assert!((view.range.upper - (0.5 + 0.5 * part)).abs() < 1e-12);
        assert_eq!((view.range.lower, view.weights[0]), (0., 1.));
        assert!((view.weights[1] - (1. - part)).abs() < 1e-12);
        let mut shown = scale([0., 10.], None);
        shown.advance(scale([0., 20.], None), 0.02);
        assert!((shown.left.upper - (10. + 10. * part)).abs() < 1e-12);
        assert!(shown.settle(scale([0., 20.], None), false));
    }

    fn scale(left: [f64; 2], right: Option<[f64; 2]>) -> Shown {
        let span = |[lower, upper]: [f64; 2]| Span::new(lower, upper);
        Shown {
            left: span(left),
            right: right.map(span),
        }
    }

    #[test]
    fn a_long_pause_and_a_clock_that_runs_back_have_a_step_of_their_own() {
        let after = |elapsed| {
            let mut shown = scale([0., 10.], None);
            shown.advance(scale([0., 20.], None), elapsed);
            shown.left
        };
        assert_eq!(after(3.), after(0.05));
        assert_eq!(after(-1.), after(0.001));
        assert!(after(-1.).upper > 10. && after(3.).upper > after(0.02).upper);
    }

    #[test]
    fn two_scales_stand_and_reach_their_ends_exactly() {
        let mut shown = scale([0., 10.], Some([0., 5.]));
        shown.advance(shown, 0.02);
        assert!(!shown.settle(scale([0., 10.], Some([0., 5.])), false));
        assert_eq!(shown, scale([0., 10.], Some([0., 5.])));
        let target = scale([-3., 7.], Some([2., 9.]));
        let mut frames = 0;
        loop {
            shown.advance(target, 1. / 60.);
            frames += 1;
            if !shown.settle(target, false) {
                break;
            }
            assert!(frames < 60 && shown != target);
        }
        assert!(frames > 1);
        assert_eq!(shown, target);
    }

    #[test]
    fn a_right_scale_appears_in_place_and_leaves_at_once() {
        let mut shown = scale([0., 10.], None);
        shown.advance(scale([0., 20.], Some([1., 3.])), 0.016);
        assert_eq!(shown.right, Some(Span::new(1., 3.)));
        assert!(shown.left.upper > 10. && shown.left.upper < 20.);
        shown.advance(scale([0., 40.], None), 0.016);
        assert_eq!(shown.right, None);
    }

    #[test]
    fn scales_sample_bounded_elapsed_time_and_stop_exactly() {
        let mut shown = Shown {
            left: Span::new(0., 10.),
            right: None,
        };
        let target = Shown {
            left: Span::new(30., 31.),
            right: Some(Span::new(0., 60.)),
        };
        shown.advance(target, 1.);
        assert!(shown.settle(target, false));
        assert_eq!(shown.left.lower, 30. * (1. - (-0.9f64).exp()));
        assert_eq!(shown.right, target.right);
        for _ in 0..60 {
            shown.advance(target, 1. / 60.);
            if !shown.settle(target, false) {
                break;
            }
        }
        assert_eq!(shown, target);
        shown.advance(target, 0.);
        assert!(!shown.settle(target, false));
    }

    #[test]
    fn a_scale_without_a_span_keeps_a_small_one_on_its_way() {
        let flat = |value| Shown {
            left: Span::new(value, value),
            right: None,
        };
        let mut shown = flat(4.);
        shown.advance(flat(5.), 0.01);
        assert!(shown.left.upper > shown.left.lower);
    }

    fn face(loads: bool) -> Face {
        Face {
            zoom: None,
            placeholder: loads.then(Legend::default),
        }
    }

    fn revealed(animated: bool) -> Transition {
        let mut fade = Transition {
            current: face(true),
            leaving: None,
            opening: false,
            start: None,
            progress: 0.,
            animated,
        };
        fade.update(face(false), animated);
        fade
    }

    fn progress(fade: &mut Transition, time: f64) -> Option<f64> {
        fade.advance(Stage::at(time));
        fade.leaving.is_some().then_some(fade.progress)
    }

    #[test]
    fn a_fade_starts_with_its_first_frame_and_ends_once() {
        let mut fade = revealed(true);
        assert_eq!(progress(&mut fade, 40.), Some(0.));
        let early = progress(&mut fade, 40.05).unwrap();
        let late = progress(&mut fade, 40.11).unwrap();
        assert!(early > 0.05 / 0.22 && late > early && late < 1.);
        assert_eq!(progress(&mut fade, 40.23), None);
        assert_eq!(progress(&mut fade, 41.), None);
    }

    #[test]
    fn a_clock_that_runs_back_keeps_the_first_picture() {
        let mut fade = revealed(true);
        progress(&mut fade, 10.);
        assert_eq!(progress(&mut fade, 9.), Some(0.));
    }

    #[test]
    fn a_still_chart_and_reduced_motion_do_not_fade() {
        assert_eq!(progress(&mut revealed(false), 0.), None);
        let mut fade = revealed(true);
        fade.advance(Stage {
            reduces_motion: true,
            ..Stage::at(0.)
        });
        assert!(fade.leaving.is_none());
    }
}
