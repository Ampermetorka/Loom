use super::{Fill, Scene, Shape, part::TimedQuad, text};
use gpui::{App, Bounds, ContentMask, CornerCurve, Pixels, Point, Window, point, px};
use loom_render::presentation::{Motion, Sample};
use std::{ops::{Range, RangeInclusive}, sync::Arc};

pub struct ScrollBand {
    pub generation: u64,
    pub items: Range<usize>,
    pub viewport: Bounds<Pixels>,
    pub prepared: RangeInclusive<f64>,
    pub origin: f64,
    pub motion: Motion,
}

#[derive(Clone)]
pub(super) struct Scroll {
    pub band: Arc<ScrollBand>,
    pub sample: Sample,
    thumb: Option<Arc<TimedQuad>>,
    held_at: Option<f64>,
}

impl Scroll {
    pub(super) fn range(&self) -> Range<usize> {
        self.band.items.start..self.band.items.end + usize::from(self.thumb.is_some())
    }

    pub(super) fn advance(&mut self, time: f64) -> Option<()> {
        if self.held_at.is_some() { return Some(()); }
        let sample = self.band.motion.sample(time);
        if !self.band.prepared.contains(&sample.position) { return None; }
        self.sample = sample;
        Some(())
    }

    fn elapsed(&self, time: f64) -> f64 {
        time - self.held_at.unwrap_or_else(|| self.band.motion.end_time())
    }
}

impl Scene {
    #[cfg(all(test, feature = "capture"))]
    pub(in crate::desktop) fn shares_strip(&self, other: &Self) -> bool {
        self.scroll.as_ref().zip(other.scroll.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(&a.band, &b.band))
    }

    #[cfg(feature = "desktop")]
    pub(in crate::desktop) fn needs_rows(&self, dy: f32) -> bool {
        let Some(scroll) = &self.scroll else { return false };
        let Some(thumb) = &scroll.thumb else { return true };
        let space = &scroll.band.prepared;
        let reserve = (f64::from(dy.abs()) * 2.).max(64.);
        if dy < 0. {
            *space.end() < thumb.scroll_limit() && space.end() - scroll.sample.position <= reserve
        } else {
            *space.start() > 0. && scroll.sample.position - space.start() <= reserve
        }
    }

    pub(in crate::desktop) fn shift_by(&mut self, at: Point<Pixels>, time: f64, dy: f64) -> Option<()> {
        let scroll = self.scroll.as_mut().filter(|s| s.held_at.is_some() && s.band.viewport.contains(&at))?;
        let position = scroll.sample.position - dy;
        if !scroll.band.prepared.contains(&position) { return None; }
        scroll.sample.position = position;
        scroll.held_at = Some(time);
        self.time = time;
        Some(())
    }

    pub(in crate::desktop) fn hold(&mut self, band: ScrollBand, time: f64) -> Option<()> {
        self.release(band)?;
        self.scroll.as_mut()?.held_at = Some(time);
        self.time = time;
        Some(())
    }

    pub(in crate::desktop) fn indicator_offset(&self) -> Option<f64> {
        if let Some(scroll) = &self.scroll { return Some(scroll.sample.position); }
        let [part] = self.parts.as_slice() else { return None };
        part.scroll_offset()
    }

    pub(in crate::desktop) fn strip(&self, at: Point<Pixels>, generation: u64, launch: impl FnOnce(f64) -> Option<Motion>) -> Option<ScrollBand> {
        if let Some(scroll) = &self.scroll {
            let old = &scroll.band;
            if !old.viewport.contains(&at) || scroll.thumb.is_none() { return None; }
            return Some(ScrollBand {
                generation, items: old.items.clone(), viewport: old.viewport, prepared: old.prepared.clone(),
                origin: old.origin, motion: launch(scroll.sample.position)?,
            });
        }
        let [part] = self.parts.as_slice() else { return None };
        if self.is_behind(&part.items) { return None; }
        self.rows(at, generation, part.items.start, part.scroll_offset()?, launch)
    }

    #[cfg(feature = "desktop")]
    pub(in crate::desktop) fn start_wheel(&self, at: Point<Pixels>, time: f64, dy: f64) -> Option<ScrollBand> {
        if !self.parts.is_empty() || self.scroll.is_some() { return None; }
        let end = self.items().iter().rposition(|item| matches!(item.shape, Shape::Row(..)) && item.clip.contains(&at))?;
        let (handle, point, _, false) = self.target(at)? else { return None };
        let (offset, frame) = loom_bridge::window_scroll(handle, point, dy)?;
        let viewport = super::rect(f32::from(at.x) + (frame.x - point.x) as f32, f32::from(at.y) + (frame.y - point.y) as f32,
            frame.width as f32, frame.height as f32);
        if viewport != self.items()[end].clip { return None; }
        self.rows(at, 0, end + 1, offset, |y| Motion::hold(time, y - dy))
    }

    fn rows(&self, at: Point<Pixels>, generation: u64, end: usize, origin: f64, launch: impl FnOnce(f64) -> Option<Motion>) -> Option<ScrollBand> {
        let items = self.items().get(..end)?;
        let viewport = items.last()?.clip;
        if !viewport.contains(&at) { return None; }
        let mut span = None::<Bounds<Pixels>>;
        let mut first = end;
        for item in items.iter().rev() {
            let Shape::Row(row, by) = &item.shape else { break };
            if item.clip != viewport { return None; }
            let area = row.extent(*by, viewport)?;
            if span.is_some_and(|next| next.top() != area.bottom()) { return None; }
            span = Some(span.map_or(area, |next| next.union(&area)));
            first -= 1;
        }
        let all = span?;
        if !viewport.is_contained_within(&all) || end - first < 2 { return None; }
        let above = f64::from(f32::from(viewport.top() - all.top()));
        let below = f64::from(f32::from(all.bottom() - viewport.bottom()));
        let prepared = (origin - above).max(0.)..=origin + below;
        Some(ScrollBand { generation, items: first..end, viewport, prepared, origin, motion: launch(origin)? })
    }

    pub(in crate::desktop) fn release(&mut self, band: ScrollBand) -> Option<()> {
        let items = self.items().get(band.items.clone())?;
        if items.is_empty() || band.viewport.is_empty() || band.items.start < self.hidden()
            || !self.arcs().is_empty() || !self.cycles_in(&band.items).is_empty()
            || !band.prepared.contains(&band.origin) || !band.prepared.contains(&band.motion.target())
            || !band.origin.is_finite() || !items.iter().all(|item| matches!(item.shape,
                Shape::Quad(_, _, Fill::Solid(_), ..) | Shape::Image(_) | Shape::Row(..) | Shape::Shadow(..) | Shape::Text(_, _, _, _, 1., false, ..)
            ))
        {
            return None;
        }
        let sample = band.motion.sample(self.time);
        if !band.prepared.contains(&sample.position) { return None; }
        let thumb = match (&self.scroll, self.parts.as_slice()) {
            (Some(old), []) if old.band.items == band.items && old.band.origin == band.origin => old.thumb.clone(),
            (None, []) => None,
            (None, [part]) => Some(Arc::new(part.thumb(band.items.end, band.origin)?)),
            _ => return None,
        };
        self.parts.clear();
        self.scroll = Some(Scroll { band: Arc::new(band), sample, thumb, held_at: None });
        Some(())
    }

    pub(in crate::desktop) fn scroll_sample(&self, generation: u64) -> Option<Sample> {
        self.scroll.as_ref().filter(|scroll| scroll.band.generation == generation).map(|scroll| scroll.sample)
    }

    pub(super) fn scroll_alike(&self, other: &Self) -> bool {
        match (&self.scroll, &other.scroll) {
            (Some(a), Some(b)) => Arc::ptr_eq(&a.band, &b.band) && a.sample == b.sample && (a.thumb.is_none() || self.time == other.time),
            (None, None) => true,
            _ => false,
        }
    }

    pub(super) fn scrolling(&self) -> bool {
        self.scroll.as_ref().is_some_and(|scroll| !scroll.sample.finished)
    }

    pub(super) fn next_thumb(&self) -> Option<f64> {
        let scroll = self.scroll.as_ref().filter(|scroll| scroll.sample.finished)?;
        let (_, wait) = scroll.thumb.as_ref()?.following(scroll.sample.position, scroll.elapsed(self.time));
        wait.is_finite().then_some(self.time + wait)
    }

    pub(super) fn paint_scroll(&self, scroll: &Scroll, range: Range<usize>, letters: &mut text::Letters, window: &mut Window, cx: &mut App) {
        let by = point(px(0.), px((scroll.band.origin - scroll.sample.position) as f32));
        let mut last = None;
        let viewport = scroll.band.viewport;
        for index in range {
            let knob;
            let item = if index == scroll.band.items.end {
                let thumb = scroll.thumb.as_ref().unwrap();
                let Some(item) = thumb.following(scroll.sample.position, scroll.elapsed(self.time)).0 else { continue };
                knob = item;
                &knob
            } else {
                &self.items()[index]
            };
            let by = if index == scroll.band.items.end { Default::default() } else { by };
            let bounds = if item.clip == viewport { viewport } else { (item.clip + by).intersect(&viewport) };
            if bounds.is_empty() { continue; }
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut paint = |window: &mut Window| item.shape.paint_at(by, &[], window, cx, &mut last, letters);
                match item.curve {
                    CornerCurve::Circular => paint(window),
                    curve => window.with_corner_curve(curve, paint),
                }
            });
        }
    }
}
