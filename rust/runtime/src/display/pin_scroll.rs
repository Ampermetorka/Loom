mod travel;

use crate::identity::InstanceId;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinPosition {
    Viewport(f64),
    Content(f64),
}

impl PinPosition {
    pub fn screen(self, offset: f64) -> f64 {
        match self { Self::Viewport(y) => y, Self::Content(y) => y - offset }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PinBounds {
    pub start: f64,
    pub end: f64,
    pub height: f64,
    pub line: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct PinLayer {
    pub bounds: PinBounds,
    pub level: isize,
    pub edge: u8,
}

impl PinLayer {
    pub fn moved(from: f64, old_end: f64, offset: f64, end: f64, handler: bool) -> bool {
        handler && from != offset && (old_end - from - end + offset).abs() > 0.01
    }

    pub fn keeps(origin: f64, at: f64, old: f64, previous: f64, distance: f64) -> bool {
        (origin + at - old - previous - distance).abs() < 0.01
    }

    #[inline]
    pub fn resolve(
        start_y: f64, end_y: f64, last_height: f64, origin: f64, viewport: f64,
        first: isize, target: isize, before: bool, lower: bool,
        level: isize, rule: PinBounds,
    ) -> Option<Self> {
        let start = usize::try_from(first).ok()?;
        let last = usize::try_from(target).ok()?;
        if last < start || last == start && before {
            return None;
        }
        let mut end = end_y;
        if !before {
            end += last_height;
        }
        let bounds = PinBounds {
            start: origin + start_y + rule.start,
            end: origin + end - rule.end,
            height: rule.height,
            line: if lower { viewport - rule.line - rule.height } else { rule.line },
        };
        Some(Self { bounds, level, edge: if lower { 2 } else { 1 } })
    }

    pub fn follows(&self, layer: &Self) -> bool {
        self.edge != 0 && self.level != 0 && layer.edge == self.edge && layer.level < self.level
    }

    pub fn leaders(&self, layers: &[Self], out: &mut [usize]) -> usize {
        if self.edge == 0 || self.level == 0 || out.len() < layers.len() {
            return 0;
        }
        let mut count = 0;
        for (index, layer) in layers.iter().enumerate() {
            if self.follows(layer) {
                out[count] = index;
                count += 1;
            }
        }
        count
    }
}

impl PinBounds {
    fn snapped(self, top: Edge, offset: f64, scale: f64) -> f64 {
        let snap = |p: f64| (p * scale).round() / scale;
        if (top.y - self.start).abs() < 0.01 { snap(top.y) + snap(-offset) } else { snap(top.line.unwrap_or(top.y - offset)) }
    }

    pub fn shift(self, offset: f64, scale: f64) -> f64 {
        self.snapped(self.top(offset, &mut Interval::default()), offset, scale.max(1.))
    }

    fn top(self, offset: f64, interval: &mut Interval) -> Edge {
        let first = interval.max(Edge::content(self.start), Edge::fixed(offset, self.line));
        interval.min(first, Edge::content(self.end - self.height))
    }

    fn place(self, offset: f64, viewport: f64, leading: impl Iterator<Item = Self>, interval: &mut Interval) -> (Edge, Option<usize>) {
        let mut y = self.top(offset, interval);
        let mut limit = self.end;
        let mut shown = Vec::new();
        for (index, leader) in leading.enumerate() {
            if !interval.less(Edge::content(leader.start), Edge::fixed(offset, viewport))
                || !interval.less(Edge::fixed(offset, 0.), Edge::content(leader.end)) { continue; }
            if limit == self.end && leader.start > self.start && leader.start < limit && (leader.start + leader.height - limit).abs() < 1. {
                limit = leader.start;
            }
            let top = leader.top(offset, interval);
            shown.push((index, top, top.plus(leader.height)));
        }
        let last = Edge::content(limit - self.height);
        y = interval.min(y, last);
        let mut leader = None;
        for _ in 0..2 {
            let mut lowest = None;
            for &(index, top, bottom) in &shown {
                if interval.less(top, y.plus(self.height)) && interval.less(y, bottom)
                    && lowest.is_none_or(|(_, previous)| interval.less(previous, bottom)) {
                    lowest = Some((index, bottom));
                }
            }
            let Some((index, bottom)) = lowest else { break };
            let pushed = interval.max(y, bottom);
            y = interval.min(last, pushed);
            leader = Some(index);
        }
        (y, leader)
    }

    pub fn native_track(self, viewport: f64, scale: f64, leaders: &[Self], mut bind: impl FnMut(f64, f64, bool, bool)) {
        let mut fixed = vec![self.line];
        let mut moving = vec![self.start, self.end - self.height];
        let mut turns = Vec::new();
        for leader in leaders {
            fixed.push(leader.line + leader.height);
            moving.extend([leader.start - self.height, leader.start + leader.height, leader.end]);
            turns.extend([leader.start - viewport, leader.end, leader.start - leader.line, leader.end - leader.height - leader.line]);
        }
        fixed.sort_unstable_by(f64::total_cmp);
        fixed.dedup();
        for &line in &fixed {
            let at = self.start - line;
            if (self.start * scale).fract() != 0. || (line * scale).fract() != 0. {
                turns.extend([at - 0.01, at + 0.01]);
                for y in [self.start, at] {
                    let half = ((y * scale).floor() + 0.5) / scale;
                    if (half - y).abs() < 0.01 { turns.push(at + (half - y)); }
                }
            }
            turns.extend(moving.iter().map(|y| y - line));
            for leader in leaders {
                turns.extend([leader.start - self.height - line, leader.end - leader.height - self.height - line]);
            }
        }
        for leader in leaders {
            turns.extend(moving.iter().map(|y| y + self.height - leader.line));
        }
        turns.retain(|v| v.is_finite());
        turns.sort_unstable_by(f64::total_cmp);
        turns.dedup();
        let mut previous = None;
        let mut sample = |start, offset| {
            let pin = self.placement(offset, scale, viewport, leaders.iter().copied());
            let value = if pin.span.snap_difference { pin.top }
                else if pin.span.content { (pin.top * scale).round() / scale }
                else { pin.shift };
            let stop = (value, !pin.span.content, pin.span.snap_difference);
            if previous != Some(stop) {
                bind(start, stop.0, stop.1, stop.2);
                previous = Some(stop);
            }
        };
        sample(f64::MIN, turns.first().copied().unwrap_or(0.) - 1.);
        for (i, &at) in turns.iter().enumerate() {
            sample(at, at);
            let next = turns.get(i + 1).map_or(at + 1., |&end| at * 0.5 + end * 0.5);
            if next > at { sample(at.next_up(), next); }
        }
    }

    pub fn placement(self, offset: f64, scale: f64, viewport: f64, leading: impl Iterator<Item = Self>) -> PinPlacement {
        let mut interval = Interval::default();
        let (top, leader) = self.place(offset, viewport, leading, &mut interval);
        let distance = (top.y - self.start).abs();
        let screen = top.line.unwrap_or(top.y - offset);
        let scale = scale.max(1.);
        let shift = self.snapped(top, offset, scale);
        if top.line.is_none() {
            interval.split(screen + self.height);
        } else {
            for threshold in [0.01, 0.5, self.height / 2.] {
                interval.split(self.start - top.y - threshold);
                interval.split(self.start - top.y + threshold);
            }
        }
        let snap_difference = top.line.is_none() && distance >= 0.01;
        PinPlacement {
            top: top.y, shift, leader: leader.map_or(-1, |i| i as isize),
            held: distance > 0.5 && top.y + self.height > offset, away: distance >= self.height / 2.,
            span: PinSpan {
                before: interval.before, after: interval.after, content: top.line.is_none(),
                snap_difference, fractional: snap_difference && (top.y * scale).fract().abs() > 1e-8,
            },
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PinPlacement {
    pub top: f64,
    pub shift: f64,
    pub leader: isize,
    pub held: bool,
    pub away: bool,
    pub span: PinSpan,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PinSpan {
    pub before: f64,
    pub after: f64,
    pub content: bool,
    pub snap_difference: bool,
    pub fractional: bool,
}

#[derive(Clone, Copy)]
struct Edge {
    y: f64,
    line: Option<f64>,
}

impl Edge {
    fn content(y: f64) -> Self { Self { y, line: None } }
    fn fixed(offset: f64, line: f64) -> Self { Self { y: offset + line, line: Some(line) } }
    fn plus(self, height: f64) -> Self { Self { y: self.y + height, line: self.line.map(|v| v + height) } }
}

struct Interval {
    before: f64,
    after: f64,
}

impl Default for Interval {
    fn default() -> Self {
        Self { before: f64::MIN, after: f64::MAX }
    }
}

impl Interval {
    fn split(&mut self, delta: f64) {
        if delta <= 0. { self.before = self.before.max(delta); }
        if delta >= 0. { self.after = self.after.min(delta); }
    }

    fn less(&mut self, a: Edge, b: Edge) -> bool {
        if a.line.is_some() != b.line.is_some() {
            self.split(if a.line.is_none() { a.y - b.y } else { b.y - a.y });
        }
        a.y < b.y
    }

    fn min(&mut self, a: Edge, b: Edge) -> Edge {
        if self.less(a, b) || a.y == b.y && a.line.is_none() { a } else { b }
    }

    fn max(&mut self, a: Edge, b: Edge) -> Edge {
        if self.less(b, a) || a.y == b.y && a.line.is_none() { a } else { b }
    }
}

#[derive(Default)]
pub struct PinScroll {
    pub offset: f64,
    pub local: HashMap<InstanceId, f64>,
    pub(crate) tracks: HashMap<InstanceId, (bool, Option<(PinBounds, f64)>)>,
    pub fixed_count: usize,
    pub(crate) shape: [u64; 3],
    anchor: f64,
    interval: Interval,
    scale: f64,
    fractional_anchor: bool,
    snapped_difference: bool,
}

impl PinScroll {
    pub fn fixed(&self, id: InstanceId) -> bool {
        self.tracks.get(&id).is_some_and(|track| track.0)
    }

    pub fn plan(spans: &[(InstanceId, f64, PinSpan, Option<(PinBounds, f64)>)], offset: f64, scale: f64) -> Option<Self> {
        if !offset.is_finite() || !scale.is_finite() || scale < 1. || spans.len() > crate::values::COLLECTION_LIMIT { return None; }
        let snapped = (offset * scale).round() / scale;
        if !snapped.is_finite() { return None; }
        let mut pins = Self { offset: snapped, anchor: offset, scale, ..Self::default() };
        for &(id, shift, span, bounds) in spans {
            let local = if span.content { shift + snapped } else { shift };
            if !local.is_finite() || !span.before.is_finite() || !span.after.is_finite() || pins.local.insert(id, local).is_some() { return None; }
            let motion = bounds.map(|(pin, y)| (pin, if span.content { y + snapped } else { y }));
            pins.tracks.insert(id, (!span.content, motion));
            pins.fixed_count += usize::from(!span.content);
            pins.interval.before = pins.interval.before.max(span.before);
            pins.interval.after = pins.interval.after.min(span.after);
            pins.snapped_difference |= span.snap_difference;
            pins.fractional_anchor |= span.fractional;
        }
        Some(pins)
    }

    pub fn slide(&mut self, offset: f64) -> bool {
        let delta = offset - self.anchor;
        if !(self.interval.before < delta && delta < self.interval.after) { return false; }
        if delta != 0. && self.snapped_difference {
            let half_pixel = |x: f64| ((x * self.scale).fract().abs() - 0.5).abs() < 1e-8;
            if half_pixel(offset) || half_pixel(self.anchor) || self.fractional_anchor && (delta * self.scale).fract().abs() > 1e-8 { return false; }
        }
        let snapped = (offset * self.scale).round() / self.scale;
        if !snapped.is_finite() { return false; }
        self.offset = snapped;
        true
    }

    pub fn updates<'a>(&'a self, previous: Option<&'a Self>) -> impl Iterator<Item = (InstanceId, f64, bool)> + 'a {
        let previous = previous.filter(|old| old.shape == self.shape);
        self.local.iter().filter_map(move |(&id, &shift)| {
            let fixed = self.fixed(id);
            if previous.is_some_and(|old| old.local.get(&id) == Some(&shift) && old.fixed(id) == fixed) { return None; }
            Some((id, shift, fixed))
        })
    }

    pub fn positions(&self) -> impl Iterator<Item = (InstanceId, PinPosition)> + '_ {
        self.local.iter().map(|(&id, &y)| (id, if self.fixed(id) { PinPosition::Viewport(y) } else { PinPosition::Content(y) }))
    }

    pub fn screen(&self) -> HashMap<InstanceId, f64> {
        self.positions().map(|(id, position)| (id, position.screen(self.offset))).collect()
    }
}

#[cfg(test)]
#[path = "pin_scroll/tests.rs"]
mod tests;
