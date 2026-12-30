use super::{Scene, Shape, Stage, cycle, group, stage, staged_at, text};
use gpui::{App, Bounds, EffectContents, EffectFormat, EffectImage, EffectTexture, ScaledPixels, Window};
use loom_bridge::FiniteTrack;
use loom_render::{presentation::{Motion, Sample}, runtime::PageLayout};
use safer_ffi::prelude::*;
use std::{collections::VecDeque, ops::Range, rc::Rc, sync::Arc};

const LIMIT: u64 = 48 << 20;
const MAX_TRACKS: usize = 16;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomPageTrack {
    pub clock: u64,
    pub layer: u64,
    pub view: u64,
    pub time: f64,
    pub target: f64,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub first: usize,
    pub end: usize,
    pub views: usize,
    pub tracks: usize,
    pub fades: bool,
}

#[derive(Clone, Copy)]
struct Track {
    spec: LoomPageTrack,
    clock: FiniteTrack,
    anchor: f64,
    continuation: Option<Motion>,
}

impl Track {
    fn end(&self) -> f64 { self.anchor + (self.clock.end - self.spec.time) }

    fn position(&self, time: f64) -> f64 {
        match self.continuation {
            Some(motion) => motion.sample(time).position,
            None => self.clock.value(self.spec.time + (time - self.anchor)) + self.spec.target,
        }
    }

    fn sample(&self, time: f64) -> Sample {
        if let Some(motion) = self.continuation { return motion.sample(time); }
        let t = self.spec.time + (time - self.anchor);
        let value = |at| self.clock.value(at) + self.spec.target;
        let finished = time >= self.end();
        let velocity = if finished { 0. } else { (value(t + 0.00001) - value(t - 0.00001)) / 0.00002 };
        Sample { position: value(t), velocity, finished }
    }

    fn follow(&mut self, old: &Self) {
        if old.spec.layer == self.spec.layer && old.clock.start == self.clock.start && old.spec.target == self.spec.target {
            self.continuation = old.continuation;
        } else {
            let sample = old.sample(self.anchor);
            self.continuation = Motion::to(self.anchor, sample.position, sample.velocity, self.spec.target + self.clock.to, self.end() - self.anchor);
        }
    }
}

#[derive(Default)]
pub(super) struct Draft {
    tracks: Vec<Track>,
    pub(super) marks: Vec<(usize, u16)>,
    size: [u32; 2],
    pub(super) rejected: bool,
}

fn bytes([w, h]: [u32; 2], count: usize) -> Option<u64> {
    let cost = u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)?.checked_mul(count as u64)?;
    (cost > 0 && cost <= LIMIT).then_some(cost)
}

pub(in crate::desktop) fn reject() {
    stage(|s| s.navigation.rejected = true);
}

pub(crate) fn offer(spec: LoomPageTrack) -> bool {
    let Some(clock) = loom_bridge::window_track(spec.clock, spec.layer, spec.fades, spec.tracks) else {
        stage(|s| s.navigation.tracks.clear());
        return false;
    };
    stage(|s| s.offer(spec, clock))
}

impl Stage {
    pub(in crate::desktop) fn offer(&mut self, spec: LoomPageTrack, clock: FiniteTrack) -> bool {
        let draft = &mut self.navigation;
        let size = [self.frame.viewport.size.width, self.frame.viewport.size.height].map(|side| (f32::from(side) * self.scale).ceil() as u32);
        if !self.is_painting || draft.rejected || !super::loom_glass_supported() || super::SHOWS_DAMAGE.get()
            || ![spec.time, spec.target, spec.width, spec.height, spec.left, spec.top, clock.end].into_iter().all(f64::is_finite)
            || spec.width <= 0. || spec.height <= 0. || clock.end <= spec.time
            || !(1..=MAX_TRACKS).contains(&spec.tracks) || spec.first >= spec.end || spec.end > spec.views
            || draft.tracks.len() >= spec.tracks || bytes(size, spec.tracks).is_none()
        {
            draft.tracks.clear();
            return false;
        }
        draft.size = size;
        draft.tracks.push(Track { spec, clock, anchor: staged_at(), continuation: None });
        true
    }
}

impl Draft {
    fn mask(&self, index: usize) -> u16 {
        self.tracks.iter().enumerate().fold(0, |mask, (i, track)| {
            if (track.spec.first..track.spec.end).contains(&index) { mask | (1 << i) } else { mask }
        })
    }

    fn boundaries(&self, layout: &PageLayout, elements: impl Iterator<Item=u32>) -> Option<VecDeque<(usize, u16)>> {
        let spec = self.tracks.first()?.spec;
        let tree = &layout.layout.tree;
        let mut root = layout.root();
        for _ in 0..128 {
            if spec.views <= 1 { break; }
            let &[only] = tree.children(root) else { break };
            root = only;
        }
        let children = tree.children(root);
        if children.len() != spec.views || self.tracks.len() != spec.tracks { return None; }
        let mut masks = vec![0; tree.nodes.len()];
        for (index, &child) in children.iter().enumerate() {
            masks[child as usize] = self.mask(index);
        }
        let mut previous = 0;
        let mut cuts = VecDeque::new();
        for (at, mut e) in elements.enumerate() {
            for _ in 0..128 {
                if e == root || e == layout.root() { break; }
                let parent = tree.nodes.get(e as usize)?.parent;
                if parent == root { break; }
                e = parent;
            }
            let mask = *masks.get(e as usize)?;
            if mask != previous {
                cuts.push_back((at, mask));
                previous = mask;
            }
        }
        Some(cuts)
    }

    pub(super) fn active(&self) -> bool { !self.tracks.is_empty() }
}

pub(in crate::desktop) fn boundaries(layout: Option<&PageLayout>, elements: impl Iterator<Item=u32>) -> VecDeque<(usize, u16)> {
    stage(|s| layout.and_then(|layout| s.navigation.boundaries(layout, elements)).unwrap_or_default())
}

pub(in crate::desktop) fn mark(mask: u16) {
    stage(|s| s.navigation.marks.push((s.frame.items.len(), mask)));
}

#[derive(Clone)]
struct Span {
    items: Range<usize>,
    tracks: u16,
    fixed: Vec<(gpui::ContentMask<gpui::Pixels>, gpui::CornerCurve, gpui::PaintQuad)>,
}

struct Plan {
    tracks: Vec<Track>,
    spans: Vec<Span>,
    size: [u32; 2],
    scale: f32,
    end: f64,
}

impl Plan {
    fn sample(&self, mask: u16, time: f64) -> ([f32; 2], f32, Bounds<ScaledPixels>) {
        let mut x = 0.;
        let mut opacity = 1.;
        let scale = f64::from(self.scale);
        let mut clip = [0., 0., f64::from(self.size[0]), f64::from(self.size[1])];
        for (i, track) in self.tracks.iter().enumerate().rev() {
            if mask & (1 << i) == 0 { continue; }
            let spec = track.spec;
            let value = track.position(time);
            clip[0] = clip[0].max((spec.left + x) * scale);
            clip[1] = clip[1].max(spec.top * scale);
            clip[2] = clip[2].min((spec.left + spec.width + x) * scale);
            clip[3] = clip[3].min((spec.top + spec.height) * scale);
            if spec.fades { opacity *= value.clamp(0., 1.); } else { x += value; }
        }
        let [l, t, r, b] = clip.map(|v| ScaledPixels::from(v.round() as f32));
        ([(x * scale).round() as f32, 0.], opacity as f32, Bounds::from_corners(gpui::point(l, t), gpui::point(r, b)))
    }
}

fn texture(size: [u32; 2]) -> Rc<EffectImage> {
    Rc::new(EffectImage {
        texture: EffectTexture { size, format: EffectFormat::Rgba8Unorm, mip_levels: 1 },
        contents: EffectContents::Kept,
    })
}

#[derive(Clone)]
enum Layer {
    Fixed,
    Texture(Rc<EffectImage>),
    Blur(gpui::Bounds<gpui::Pixels>, Box<crate::desktop::backdrop::Backdrop>),
    Glass(Rc<gpui::BackdropEffect>),
}

impl Layer {
    fn is_texture(&self) -> bool { matches!(self, Self::Texture(_)) }
}

pub(super) struct Navigation {
    plan: Arc<Plan>,
    layers: Vec<Layer>,
    changed: Vec<usize>,
}

impl Scene {
    pub(in crate::desktop) fn finish_navigation(&mut self) { self.navigation = None; }

    pub(in crate::desktop) fn handing_over(&self) -> bool { self.navigation.is_some() }

    pub(in crate::desktop) fn hand_over(&mut self, previous: Option<&Self>, scale: f32) -> bool {
        let mut draft = stage(|s| std::mem::take(&mut s.navigation));
        if !draft.active() { return true; }
        if self.scroll.is_some() || self.next_thumb().is_some() || !self.arcs().is_empty()
            || draft.marks.is_empty() || draft.tracks.len() != draft.tracks[0].spec.tracks { return false; }
        let mut spans = Vec::new();
        let (mut first, mut tracks) = (0, 0);
        for (end, next) in draft.marks.into_iter().chain([(self.items().len(), 0)]) {
            if first != end {
                let Some(items) = self.items().get(first..end) else { return false };
                if cycle::depth_after(items, 0) != 0 { return false; }
                let mut fixed = Vec::new();
                if tracks == 0 {
                    for item in items {
                        let Shape::Quad(bounds, radii, super::Fill::Solid(color), edges, border) = &item.shape else { return false };
                        let bounds = super::settled(super::keep_thin(*bounds, scale), scale);
                        fixed.push((gpui::ContentMask { bounds: item.clip }, item.curve,
                            gpui::quad(bounds, radii.clamp_radii_for_quad_size(bounds.size), *color, *edges, *border, gpui::BorderStyle::Solid)));
                    }
                }
                if tracks != 0 {
                    let mut depth = 0;
                    for (at, item) in (first..end).zip(items) {
                        depth = cycle::depth_after(std::slice::from_ref(item), depth);
                        if depth == 0 && matches!(item.shape, Shape::Backdrop(_) | Shape::Glass(_)) {
                            if first < at { spans.push(Span { items: first..at, tracks, fixed: Vec::new() }); }
                            spans.push(Span { items: at..at+1, tracks, fixed: Vec::new() });
                            first = at + 1;
                        }
                    }
                }
                if first < end { spans.push(Span { items: first..end, tracks, fixed }); }
            }
            (first, tracks) = (end, next);
        }
        if self.parts.iter().any(|part| !spans.iter().any(|s| s.tracks != 0 && s.items.start <= part.items.start && s.items.end >= part.items.end)) { return false; }
        let old = previous.and_then(|scene| scene.navigation.as_deref().map(|n| (n, scene)))
            .filter(|(n, _)| n.plan.size == draft.size && n.plan.scale == scale);
        if let Some((n, _)) = old {
            for track in &mut draft.tracks {
                if let Some(before) = n.plan.tracks.iter().find(|t| t.spec.view == track.spec.view && t.spec.fades == track.spec.fades) {
                    track.follow(before);
                }
            }
        }
        let end = draft.tracks.iter().map(Track::end).fold(self.time, f64::max);
        let plan = Plan { tracks: draft.tracks, spans, size: draft.size, scale, end };
        let mut layers = Vec::new();
        let mut textures = 0;
        let mut changed = Vec::new();
        for (i, span) in plan.spans.iter().enumerate() {
            if span.tracks == 0 {
                layers.push(Layer::Fixed);
                continue;
            }
            let item = &self.items()[span.items.start];
            match &item.shape {
                Shape::Backdrop(blur) => {
                    layers.push(Layer::Blur(item.clip, blur.clone()));
                    continue;
                }
                Shape::Glass(glass) => {
                    if plan.tracks.iter().enumerate().any(|(i,t)| t.spec.fades && span.tracks & (1 << i) != 0) { return false; }
                    layers.push(Layer::Glass(glass.effect.clone()));
                    continue;
                }
                _ => {}
            }
            textures += 1;
            if bytes(plan.size, textures).is_none() { return false; }
            let reused = old.and_then(|(n, scene)| {
                let before = n.plan.spans.get(i)?;
                if n.changed.contains(&i) { return None; }
                if scene.has_animation_in(&before.items) || self.has_animation_in(&span.items)
                    || scene.items()[before.items.clone()] != self.items()[span.items.clone()] || scene.stops() != self.stops() { return None; }
                n.layers[i].is_texture().then(|| n.layers[i].clone())
            });
            layers.push(reused.unwrap_or_else(|| {
                changed.push(i);
                Layer::Texture(texture(plan.size))
            }));
        }
        if let Some(old) = previous.and_then(|scene| scene.navigation.as_ref()) {
            let fresh = changed.len() as u64 * u64::from(plan.size[0]) * u64::from(plan.size[1]) * 4;
            if old.bytes() + fresh > LIMIT { return false; }
        }
        for track in &plan.tracks {
            let spec = track.spec;
            if let Some(motion) = track.continuation {
                loom_bridge::continue_window_track(spec.clock, spec.layer, spec.fades, track.clock.start,
                    track.anchor - spec.time, spec.target, motion);
            }
        }
        self.navigation = Some(Rc::new(Navigation { plan: Arc::new(plan), layers, changed }));
        true
    }

    fn has_animation_in(&self, items: &Range<usize>) -> bool {
        !self.cycles_in(items).is_empty() || self.parts.iter().any(|part| items.contains(&part.items.start))
    }

    pub(in crate::desktop) fn advancing(&self) -> bool {
        self.navigation.as_ref().is_some_and(|n| self.time < n.plan.end)
    }

    pub(in crate::desktop) fn compose(&self, window: &mut Window, cx: &mut App) {
        let navigation = self.navigation.as_ref().unwrap();
        let plan = &navigation.plan;
        self.show_cursor(window);
        if !navigation.changed.is_empty() {
            let mut letters = text::Letters::default();
            group::begin_frame();
            group::erase(plan.size, window);
            for &i in &navigation.changed {
                self.paint_items(plan.spans[i].items.clone(), &mut letters, window, cx);
                if let Layer::Texture(image) = &navigation.layers[i] { group::capture(image.clone(), window); }
            }
        }
        navigation.present(self.time, window);
    }

    pub(super) fn reuse_layers(&mut self, before: f64) -> Option<()> {
        let Some(n) = &self.navigation else { return Some(()) };
        if n.changed.is_empty() && self.parts.is_empty() && self.visible_cycles().next().is_none() { return Some(()); }
        let mut changed = Vec::new();
        let mut layers = n.layers.clone();
        for (i, span) in n.plan.spans.iter().enumerate() {
            if self.parts.iter().any(|part| span.items.contains(&part.items.start) && part.due <= self.time)
                || self.cycles_in(&span.items).iter().any(|c| c.color(self.colors(), self.time) != c.color(self.colors(), before)) {
                changed.push(i);
                if !layers[i].is_texture() { return None; }
                layers[i] = Layer::Texture(texture(n.plan.size));
            }
        }
        bytes(n.plan.size, changed.len() + layers.iter().filter(|l| l.is_texture()).count())?;
        self.navigation = Some(Rc::new(Navigation { plan: n.plan.clone(), layers, changed }));
        Some(())
    }

    #[cfg(test)]
    pub(in crate::desktop) fn layer_stats(&self) -> (u64, usize) {
        self.navigation.as_ref().map_or((0, 0), |n| (n.bytes(), n.changed.len()))
    }
}

impl Navigation {
    fn bytes(&self) -> u64 {
        bytes(self.plan.size, self.layers.iter().filter(|l| l.is_texture()).count()).unwrap_or(0)
    }

    fn present(&self, time: f64, window: &mut Window) {
        for (span, layer) in self.plan.spans.iter().zip(&self.layers) {
            let (by, opacity, clip) = self.plan.sample(span.tracks, time);
            if clip.is_empty() || opacity <= 0. { continue; }
            match layer {
                Layer::Texture(image) => group::show(image.clone(), by, opacity, clip, window),
                Layer::Fixed => {
                    for (mask, curve, quad) in &span.fixed {
                        window.with_content_mask(Some(*mask), |window| window.with_corner_curve(*curve, |window| window.paint_quad(quad.clone())));
                    }
                }
                Layer::Blur(mask, blur) => {
                    let offset = gpui::point(gpui::px(by[0] / self.plan.scale), gpui::px(by[1] / self.plan.scale));
                    let bounds = (*mask + offset).intersect(&clip.map(|v| gpui::px(v.as_f32() / self.plan.scale)));
                    let mut live = blur.as_ref().clone();
                    live.place(live.bounds + offset, 1., opacity);
                    window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| live.paint(window));
                }
                Layer::Glass(effect) => {
                    let offset = gpui::point(ScaledPixels::from(by[0]), ScaledPixels::from(by[1]));
                    if let Some(placed) = super::replay::translate_glass(effect, offset) {
                        window.paint_backdrop_effect(Rc::new(placed));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(in crate::desktop) fn test_track(spec: LoomPageTrack, from: f64, to: f64, duration: f64) -> bool {
    use loom_animation_clock::{Change, Kind, LayerState, Output, Preset, Property, Timeline, Timing};
    let mut timeline = Timeline::new();
    let id = timeline.make_layer(LayerState { position_x: from, opacity: from, ..Default::default() });
    let property = if spec.fades { Property::Opacity } else { Property::PositionX };
    let timing = Timing::new(Kind::Timing(Preset::Linear), duration, 0.);
    timeline.commit(10., &[Change { layer: id, property, destination: to, timing: Some(timing), frames: None, token: None }], &mut Output::default());
    let Some(clock) = timeline.finite_track(id, property) else { return false };
    stage(|s| s.offer(spec, clock))
}

#[cfg(test)]
pub(in crate::desktop) fn test_glass(x: f32, dark: bool) {
    let program = if dark { include_bytes!("../../glass/fixtures/regular-pill-night-0.bin").as_slice() }
        else { include_bytes!("../../glass/fixtures/regular-pill-day-0.bin").as_slice() };
    let glass = crate::desktop::glass::Glass::with_content(program).unwrap();
    super::glass(super::replay::place_glass(&glass, gpui::point(gpui::px(x), gpui::px(-30.)), 2.).unwrap());
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    use loom_animation_clock::{Change, Kind, LayerState, Output, Preset, Property, Timeline, Timing};

    fn track(from: f64, target: f64, timing: Timing) -> Track {
        let mut clock = Timeline::new();
        let layer = clock.make_layer(LayerState { position_x: from, ..Default::default() });
        let property = Property::PositionX;
        let mut out = Output::default();
        clock.commit(5., &[Change { layer, property, destination: 0., timing: Some(timing), frames: None, token: None }], &mut out);
        let curve = clock.finite_track(layer, property).unwrap();
        let spec = LoomPageTrack { target, time: 5., width: 120., height: 90., ..Default::default() };
        let track = Track { clock: curve, spec, anchor: 10., continuation: None };
        for tick in 0..=90 {
            let time = f64::from(tick) / 90.;
            clock.advance(5. + time, &mut out);
            assert!((track.position(10. + time) - target - clock.presentation(layer, property).unwrap()).abs() < 1e-8);
        }
        track
    }

    #[test]
    fn a_reversal_and_a_second_target_keep_position_and_velocity() {
        for timing in [Timing::new(Kind::Timing(Preset::EaseInOut), 1., 0.), Timing::spring(1., 0.25, 0.)] {
            let mut page = track(120., 0., timing);
            for (at, target) in [(10.5, 120.), (10.6, -40.)] {
                let mut next = track(-120., target, timing);
                next.anchor = at;
                let before = page.sample(at);
                assert!(before.velocity.abs() > 0.01);
                next.follow(&page);
                let after = next.sample(at);
                assert_eq!(before.position, after.position);
                assert_eq!(before.velocity, after.velocity);
                assert_eq!(next.sample(next.end()).position, target);
                page = next;
            }
        }
    }

    #[test]
    fn a_parent_moves_the_clip_and_the_child_moves_inside_it() {
        fn shareable<T: Send + Sync>() {}
        shareable::<Plan>();
        let linear = Timing::new(Kind::Timing(Preset::Linear), 1., 0.);
        let parent = track(40., 0., linear);
        let mut child = track(-10., 0., linear);
        child.spec.left = 4.;
        child.spec.width = 30.;
        let mut fade = track(1., 0., linear);
        fade.spec.fades = true;
        let plan = Plan { tracks: vec![fade, child, parent], spans: Vec::new(), size: [240, 180], scale: 2., end: 11. };
        let (by, alpha, clip) = plan.sample(7, 10.5);
        assert_eq!(by, [30., 0.]);
        assert_eq!(alpha, 0.5);
        assert_eq!([clip.left().as_f32(), clip.right().as_f32()], [48., 108.]);
        assert_eq!(plan.sample(4, 10.5).0, [40., 0.]);
    }

    #[test]
    fn oversized_windows_decline_before_allocating() {
        assert_eq!(bytes([1080, 2400], 3), Some(31_104_000));
        assert_eq!(bytes([1080, 2400], 5), None);
        assert_eq!(bytes([u32::MAX; 2], 1), None);
        assert_eq!(bytes([0, 120], 2), None);
    }
}
