use super::{
    Point,
    segments::{Segments, Style, Touch},
    step_slider::{self, Geometry, Lens, StepSlider},
    widgets::SegmentSelection,
};
use crate::{
    display::{GlassTitles, ThumbLens, ThumbLook},
    identity::InstanceId,
    layout::{
        box_model::Size,
        page::{MARKERS, PageLayout, STEPS},
        style::flag,
        tree::Kind,
    },
    model::{Frame, Value},
    session::{EvaluatedProperty, Session},
    values::Result,
};
use loom_glass::lens::SegmentedLens;
use std::hash::{DefaultHasher, Hash, Hasher};

const APPLY_DELAY: f64 = 0.42;

#[derive(Clone, Debug)]
pub struct ChoiceInput {
    pub instance: u32,
    pub current: f64,
    shape: Shape,
}

#[derive(Clone, Debug)]
enum Shape {
    Titles {
        area: Frame,
        style: Style,
        widths: Vec<f64>,
        labels: u64,
        offset: f64,
        limit: Option<f64>,
        glass: Option<Box<GlassTitles>>,
    },
    Steps(Geometry),
}

pub(super) struct HeldTitles {
    pub state: Segments,
    glass: Option<(GlassTitles, SegmentedLens)>,
}

impl ChoiceInput {
    pub(super) fn read(
        session: &Session<'_>,
        page: &PageLayout,
        instance: u32,
        element: u32,
        props: &[EvaluatedProperty],
    ) -> Result<Option<Self>> {
        let tree = &page.layout.tree;
        let node = tree.n(element);
        let widths = page.segment_widths.get(&element);
        let shape = if node.kind == Kind::Segments {
            let Some(((titles, rtl), widths)) = page.segment_titles(element).zip(widths) else {
                return Ok(None);
            };
            if widths.len() != titles.labels.len() {
                return Ok(None);
            }
            let labels = if titles.glass.is_some() {
                titles.glass_key
            } else if titles.overlapping {
                let mut labels = DefaultHasher::new();
                titles.keys.hash(&mut labels);
                titles.labels.hash(&mut labels);
                labels.finish()
            } else {
                0
            };
            let area = page.segment_area(element);
            Shape::Titles {
                area,
                style: titles.style(area, rtl),
                widths: widths.clone(),
                labels,
                offset: 0.,
                limit: None,
                glass: None,
            }
        } else {
            let values = session.values();
            let read = |key| props.iter().rev().find(|p| p.key == key).map(|p| p.value);
            let markers = step_slider::markers(values, read(MARKERS).unwrap_or(Value::Null))?;
            let widths = widths.map_or(&[][..], Vec::as_slice);
            if markers.map_or(0, |m| m.len()) != widths.len() {
                return Ok(None);
            }
            let style = tree.style(element);
            Shape::Steps(Geometry::new(
                Size {
                    width: node.frame.width,
                    height: node.frame.height,
                },
                step_slider::options(values, read(STEPS).unwrap_or(Value::Null))?.len(),
                style.padding,
                style.has(flag::TITLED),
                widths,
                page.layout.scale,
            ))
        };
        Ok(Some(Self {
            instance,
            current: super::tracking::current(session, props),
            shape,
        }))
    }

    pub fn find(choices: &[Self], instance: u32) -> Option<&Self> {
        let index = choices
            .binary_search_by_key(&instance, |c| c.instance)
            .ok()?;
        choices.get(index)
    }

    pub(crate) fn scroll(&mut self, viewport: impl FnOnce(u32) -> Option<(f64, f64)>) {
        if let Shape::Titles { offset, limit, .. } = &mut self.shape {
            let shown = viewport(self.instance);
            *offset = shown.map_or(0., |(x, _)| x);
            *limit = shown.map(|(_, max)| max);
        }
    }

    pub(crate) fn show_glass<'a>(&mut self, shown: impl FnOnce(u32) -> Option<&'a GlassTitles>) {
        if let Shape::Titles { glass, .. } = &mut self.shape {
            *glass = shown(self.instance).cloned().map(Box::new);
        }
    }

    fn glass(&self) -> Option<&GlassTitles> {
        match &self.shape {
            Shape::Titles { glass, .. } => glass.as_deref(),
            Shape::Steps(_) => None,
        }
    }

    pub(super) fn on_titles(&self, point: Point) -> Point {
        match self.shape {
            Shape::Titles { area, .. } => Point { x: point.x - area.x, y: point.y - area.y },
            Shape::Steps(_) => point,
        }
    }

    pub(super) fn follow(&self, state: &mut Segments) {
        let Shape::Titles {
            style,
            widths,
            labels,
            ..
        } = &self.shape
        else {
            return;
        };
        let overlaps = style.overlapping;
        let index = SegmentSelection::index(self.current, widths.len(), overlaps);
        state.follow(Some(*labels), overlaps, index, widths.len());
        state.layout.set(*style, widths);
        let clears = SegmentSelection::allows_none(self.current, overlaps);
        state.apply(index, None, widths.len(), false, clears);
    }

    pub(super) fn hold(&self, point: Point, time: f64) -> Option<HeldTitles> {
        let state = self.press(point)?;
        let glass = self.glass().and_then(|titles| {
            let selected = SegmentSelection::nearest_index(self.current, titles.layout.count())?;
            let mut lens = SegmentedLens::new(titles.layout.clone(), selected);
            lens.mouse_down(point.x - titles.origin.x, point.y - titles.origin.y, time);
            Some((titles.clone(), lens))
        });
        Some(HeldTitles { state, glass })
    }

    fn press(&self, point: Point) -> Option<Segments> {
        let Shape::Titles { style, offset, .. } = self.shape else {
            return None;
        };
        let mut state = Segments::default();
        self.follow(&mut state);
        state.scroll_offset = offset;
        (style.contains(point, 0.) && state.press(point)).then_some(state)
    }

    pub(super) fn drag(&self, held: &mut HeldTitles, point: Point, time: f64) {
        self.follow(&mut held.state);
        held.state.touch(Touch::Drag(point));
        if let Some((titles, lens)) = &mut held.glass {
            lens.mouse_dragged(point.x - titles.origin.x, point.y - titles.origin.y, time);
        }
    }

    pub(super) fn release(&self, mut held: HeldTitles, point: Point, time: f64) -> Option<usize> {
        self.follow(&mut held.state);
        let Some((titles, mut lens)) = held.glass else {
            return held.state.release(point).0.map(|pick| pick.index);
        };
        let Shape::Titles { labels, .. } = self.shape else { return None };
        if !held.state.tracking() || labels != titles.key || self.glass().is_some_and(|shown| shown.layout != titles.layout) {
            return None;
        }
        lens.mouse_up(point.x - titles.origin.x, point.y - titles.origin.y, time);
        lens.released_selection()
    }

    pub(super) fn turns(&self, distance: f64) -> bool {
        let Shape::Titles { style, offset, .. } = self.shape else {
            return false;
        };
        let mut state = Segments::default();
        state.layout.style = style;
        state.layout.maximum = self.overflow();
        state.scroll_offset = offset;
        state.touch(Touch::Scroll(distance));
        state.scroll_offset != offset
    }

    pub(super) fn neighbour(&self, right: bool) -> Option<usize> {
        let Shape::Titles { style, widths, .. } = &self.shape else {
            return None;
        };
        let count = widths.len();
        let forward = right != style.rtl;
        match SegmentSelection::index(self.current, count, style.overlapping) {
            Some(i) if forward => (i + 1 < count).then_some(i + 1),
            Some(i) => i.checked_sub(1),
            None if forward => (count > 0).then_some(0),
            None => count.checked_sub(1),
        }
    }

    pub(super) fn overflow(&self) -> f64 {
        if let Shape::Titles { limit: Some(limit), .. } = self.shape {
            return limit;
        }
        let mut state = Segments::default();
        self.follow(&mut state);
        state.layout.maximum
    }

    pub(super) fn title(&self, point: Point) -> Option<usize> {
        let state = self.press(point)?;
        if let Some(titles) = self.glass() {
            return Some(titles.layout.segment_at(point.x - titles.origin.x));
        }
        let slots: Vec<_> = state.layout.slots(state.scroll_offset).collect();
        state.layout.hit(point.x, &slots)
    }

    fn glass_visible(&self, page: &PageLayout, tree: &super::hit::HitTree<'_>) -> bool {
        let mut transform = crate::display::Affine::moved(0., 0.);
        let mut alpha = 1.;
        let mut current = Some(self.instance);
        while let Some(id) = current {
            let node = &tree.nodes[id as usize];
            if let Some(element) = page.element(id as usize) {
                alpha *= page.paint(element).opacity;
            }
            if let Some(index) = node.pose {
                transform = transform.then(tree.poses[index as usize].flat());
            }
            current = node.parent;
        }
        alpha > 0.999
            && transform.a > 1e-3
            && (transform.a - transform.d).abs() < 1e-6
            && transform.b.abs() < 1e-6
            && transform.c.abs() < 1e-6
    }

    pub fn menu_segment_on(
        &self,
        page: &PageLayout,
        tree: &super::hit::HitTree<'_>,
        x: f64,
        mut advance: impl FnMut(&str, f32) -> Option<f64>,
    ) -> Option<usize> {
        use loom_glass::segments::{SegmentSize, SegmentedLayout};

        let element = page.element(self.instance as usize)?;
        let (titles, _) = page.segment_titles(element)?;
        let area = page.segment_area(element);
        let x = x - area.x;
        if let Some(size) = titles.glass.as_deref().and_then(SegmentSize::from_name)
            && self.glass_visible(page, tree)
            && let Some(widths) = titles
                .labels
                .iter()
                .map(|label| advance(label, SegmentedLayout::FONT_SIZE as f32))
                .collect::<Option<Vec<_>>>()
        {
            let layout = SegmentedLayout::new(&widths, size);
            let x = x - ((area.width - layout.control_size.width) / 2.).round();
            return layout
                .pill_frames
                .iter()
                .position(|f| x >= f.x && x < f.x + f.width);
        }
        self.menu_segment(x)
    }

    fn menu_segment(&self, x: f64) -> Option<usize> {
        let Shape::Titles { offset, .. } = self.shape else {
            return None;
        };
        let mut state = Segments::default();
        state.scroll_offset = offset;
        self.follow(&mut state);
        state.fit_viewport();
        state
            .layout
            .slots(state.scroll_offset)
            .position(|slot| x >= slot.x && x < slot.x + slot.width)
    }

    pub fn over_step(&self, point: Point) -> bool {
        let Shape::Steps(geometry) = &self.shape else {
            return false;
        };
        geometry.step_rects().any(|r| {
            point.x >= r.x && point.x < r.x + r.width && point.y >= r.y && point.y < r.y + r.height
        })
    }
}

struct Thumb {
    id: InstanceId,
    state: StepSlider,
    waiting: Option<(usize, f64)>,
    lens: ThumbLens,
}

impl Thumb {
    fn move_lens(&mut self, geometry: &Geometry, from: Option<f64>, effects: Effects, time: f64) {
        let is_installed = self.lens.is_installed();
        match self.state.lens(is_installed, effects.calm, || effects.glass) {
            Lens::Unchanged => {}
            Lens::Remove => self.lens = ThumbLens::default(),
            Lens::Update => {
                let pose = self.state.lens_pose(geometry, from.map(|at| geometry.thumb(at)));
                self.lens.aim(pose, from.is_some(), time);
            }
        }
    }

    fn moving(&self, time: f64) -> bool {
        self.waiting.is_some()
            || self.state.held_until().is_some()
            || self.state.settle(time).is_some()
            || self.lens.is_installed()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Effects {
    pub calm: bool,
    pub glass: bool,
}

#[derive(Default)]
pub(super) struct Steps(Vec<Thumb>);

impl Steps {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn thumb(&self, id: InstanceId) -> Option<&StepSlider> {
        self.0.iter().find(|t| t.id == id).map(|t| &t.state)
    }

    pub fn wake(&self, now: f64) -> Option<f64> {
        self.0.iter().filter_map(|t| {
            if t.state.settle(now).is_some() || t.lens.moves {
                Some(crate::display::FRAME)
            } else {
                t.waiting.map(|(_, due)| due).or(t.state.held_until()).map(|due| (due - now).max(0.))
            }
        }).min_by(f64::total_cmp)
    }

    pub fn looks(&mut self, time: f64) -> Vec<(InstanceId, ThumbLook)> {
        let look = |thumb: &mut Thumb| ThumbLook {
            position: thumb.state.position(time),
            glass: thumb.lens.look(time),
        };
        self.0.iter_mut().map(|thumb| (thumb.id, look(thumb))).collect()
    }

    pub fn follow<'a>(
        &mut self,
        time: f64,
        effects: Effects,
        find: impl Fn(InstanceId, bool) -> Option<&'a ChoiceInput>,
    ) {
        self.0.retain_mut(|thumb| {
            let Some(choice) = find(thumb.id, thumb.state.tracking()) else {
                return false;
            };
            let count = choice.steps();
            if thumb.state.tracking() && StepSlider::index(thumb.state.target(), thumb.state.count) >= count {
                return false;
            }
            thumb.waiting.take_if(|(index, _)| *index >= count);
            thumb.state.show(choice.current, count, false, time);
            if let Shape::Steps(geometry) = &choice.shape
                && thumb.lens.is_installed()
            {
                thumb.move_lens(geometry, None, effects, time);
                thumb.lens.look(time);
            }
            thumb.state.tracking() || thumb.moving(time)
        });
    }

    pub fn press(&mut self, id: InstanceId, choice: &ChoiceInput, point: Point, effects: Effects, time: f64) -> bool {
        let Shape::Steps(geometry) = &choice.shape else {
            return false;
        };
        if !geometry.contains(point) {
            return false;
        }
        let index = self.0.iter().position(|t| t.id == id).unwrap_or_else(|| {
            let mut state = StepSlider::default();
            state.show(choice.current, geometry.count, false, time);
            self.0.push(Thumb {
                id,
                state,
                waiting: None,
                lens: ThumbLens::default(),
            });
            self.0.len() - 1
        });
        let thumb = &mut self.0[index];
        thumb.waiting = None;
        if let Some(from) = thumb.state.press(point, geometry, effects.glass, effects.calm, time) {
            thumb.move_lens(geometry, Some(from), effects, time);
        }
        true
    }

    pub fn drag(&mut self, id: InstanceId, choice: &ChoiceInput, point: Point, effects: Effects, time: f64) {
        if let Shape::Steps(geometry) = &choice.shape
            && let Some(thumb) = self.0.iter_mut().find(|t| t.id == id)
        {
            thumb.state.drag(point.x, geometry);
            thumb.move_lens(geometry, None, effects, time);
        }
    }

    pub fn release(&mut self, id: InstanceId, choice: Option<&ChoiceInput>, effects: Effects, time: f64) {
        self.0.retain_mut(|thumb| {
            if thumb.id != id {
                return true;
            }
            let release = thumb.state.release(effects.calm, time);
            if let Some(release) = release
                && let Some(ChoiceInput { shape: Shape::Steps(geometry), .. }) = choice
            {
                thumb.move_lens(geometry, Some(release.from), effects, time);
            }
            thumb.waiting = release.filter(|r| r.changes).map(|r| (r.index, time + APPLY_DELAY));
            thumb.moving(time)
        });
    }

    pub fn cancel(&mut self) {
        self.0.retain(|t| !t.state.tracking());
    }

    pub fn forget(&mut self, id: InstanceId) {
        self.0.retain(|thumb| thumb.id != id);
    }

    pub fn step(&mut self, id: InstanceId, direction: i32) -> Option<Option<usize>> {
        let at = self.0.iter().position(|t| t.id == id)?;
        let next = self.0[at].state.step(direction as isize);
        if next.is_some() {
            self.0.remove(at);
        }
        Some(next)
    }

    pub fn report(&mut self, time: f64, mut send: impl FnMut(InstanceId, usize)) {
        for thumb in &mut self.0 {
            if let Some((index, _)) = thumb.waiting.take_if(|w| w.1 <= time) {
                thumb.state.report(index);
                send(thumb.id, index);
            }
        }
    }
}

impl ChoiceInput {
    pub(super) fn steps(&self) -> usize {
        match &self.shape {
            Shape::Steps(geometry) => geometry.count,
            Shape::Titles { widths, .. } => widths.len(),
        }
    }
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
