use super::{Scene, Shape, damage, hidden, layer, scroll::{Scroll, ScrollBand}, text};
use crate::desktop::window;
use gpui::{App, Bounds, DevicePixels, Pixels, Point, SystemLayer, SystemLayerId, Window, point, px};
use std::cell::Cell;

thread_local! { static REVISION: Cell<u64> = const { Cell::new(0) }; }

impl Scene {
    pub(in crate::desktop) fn has_system_layer(&self) -> bool {
        self.scroll.as_ref().is_some_and(|scroll| scroll.layer.is_some())
    }

    pub(super) fn list_layer(&self, band: &ScrollBand) -> Option<SystemLayer> {
        if !self.parts.is_empty() || self.navigation.is_some() { return None; }
        let frame = self.frame.as_ref()?;
        let scale = frame.scale;
        let viewport = band.viewport;
        if !scale.is_finite() || scale <= 0. || !layer::is_on_grid(&viewport, scale) || !viewport.is_contained_within(&frame.viewport) { return None; }
        let pixel = |v: Pixels| (f32::from(v) * scale).round() as i32;
        let offset = |v: f64| (v * f64::from(scale)).round();
        let above = offset(band.origin) - offset(*band.prepared.start());
        let below = offset(*band.prepared.end()) - offset(band.origin);
        let height = pixel(viewport.size.height);
        if !(above + below <= f64::from(height)) || !(1..=16384).contains(&height) || !(1..=16384).contains(&pixel(viewport.size.width)) { return None; }
        let top = pixel(viewport.top()).checked_sub(above as i32)?;
        let bottom = pixel(viewport.bottom()).checked_add(below as i32)?;
        let mut covered = top;
        let strip = frame.strip.as_ref().filter(|strip| strip.items == band.items);
        if strip.is_some_and(|strip| !strip.viewport_images.is_empty()) { return None; }
        for index in band.items.clone() {
            let item = &frame.items[index];
            if matches!(item.shape, Shape::Image(_)) { continue; }
            let Shape::Row(row, by) = &item.shape else { return None };
            let area = row.opaque_band(*by, viewport, scale)?;
            let clip = strip.map_or(item.clip, |strip| strip.original_clip(index, item.clip));
            if clip.left() > viewport.left() || clip.right() < viewport.right() { return None; }
            let area = if clip == viewport { area } else { area.intersect(&clip) };
            if pixel(area.top()) > covered || !layer::is_on_grid(&area, scale) { return None; }
            covered = covered.max(pixel(area.bottom()));
        }
        if covered < bottom { return None; }
        let mut clear = viewport;
        for (index, item) in frame.items.iter().enumerate().skip(band.items.end) {
            let mut bounds = match &item.shape {
                Shape::Glass(glass) if !glass.opening() => glass.effect.bounds.map(|p| px(p.as_f32() / scale)),
                Shape::Backdrop(_) | Shape::Group(..) | Shape::Glass(_) => return None,
                _ => damage::covered(item, scale),
            };
            if index == band.items.end {
                bounds.origin.y = viewport.top();
                bounds.size.height = viewport.size.height;
            }
            if bounds.is_empty() { continue; }
            let overlap = clear.intersect(&bounds.dilate(px(2.)));
            if overlap.is_empty() { continue; }
            clear = hidden::around(clear, overlap).max_by_key(|area| {
                i64::from(pixel(area.size.width)) * i64::from(pixel(area.size.height))
            })?;
        }
        let clip = Bounds::from_corners(clear.origin.map(|p| DevicePixels(pixel(p))), clear.bottom_right().map(|p| DevicePixels(pixel(p))));
        if clip.size.height.0 < height / 2 || clip.size.width.0 < pixel(viewport.size.width) / 2 { return None; }
        let size = gpui::size(clip.size.width, DevicePixels(bottom - top));
        let crop = Bounds::new(point(DevicePixels(0), DevicePixels(clip.top().0 - top)), clip.size);
        let revision = REVISION.get().wrapping_add(1);
        REVISION.set(revision);
        Some(SystemLayer {
            id: SystemLayerId(1), revision, size, crop, position: clip.origin, clip,
            damage: std::iter::once(Bounds::new(Point::default(), size)).collect(),
            opacity: 1., opaque: true,
        })
    }

    pub(super) fn paint_layer_plan(&self, scroll: &Scroll, initial: &SystemLayer, by: Point<Pixels>, letters: &mut text::Letters, window: &mut Window, cx: &mut App) {
        let scale = window.scale_factor();
        let logical = |v: DevicePixels| px(v.0 as f32 / scale);
        let mut plan = initial.clone();
        plan.crop.origin.y.0 -= (f32::from(by.y) * scale).round() as i32;
        let hole = plan.clip.to_pixels(scale);
        let content = Bounds::new(Point::default(), plan.size.map(logical));
        let origin = (initial.crop.origin - initial.position).map(logical);
        let shift = (initial.crop.origin - plan.crop.origin).map(logical);
        let band = &scroll.band;
        if window::needs_single_surface() || super::SHOWS_DAMAGE.get()
            || !hole.is_contained_within(&window.content_mask().bounds)
            || !plan.crop.is_contained_within(&Bounds::new(Point::default(), plan.size))
        {
            return self.paint_shifted(scroll, scroll.range(), shift, band.viewport, letters, window, cx);
        }
        if !window.paint_system_layer(plan, |window| {
            self.paint_shifted(scroll, band.items.clone(), origin, content, letters, window, cx);
        }) {
            if window.root::<window::Screen>().flatten().is_some() {
                window::SYSTEM_LAYERS.set(false);
            }
            return self.paint_shifted(scroll, scroll.range(), shift, band.viewport, letters, window, cx);
        }
        for strip in hidden::around(band.viewport, hole) {
            self.paint_shifted(scroll, band.items.clone(), shift, strip, letters, window, cx);
        }
        self.paint_shifted(scroll, band.items.end..scroll.range().end, shift, band.viewport, letters, window, cx);
    }
}
