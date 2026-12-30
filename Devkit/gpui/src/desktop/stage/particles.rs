use super::{Scene, Shape, cover::reads_frame, damage, group, layer, navigation, text, visible_tail};
use crate::desktop::media;
use gpui::{App, BackdropEffect, Bounds, EffectImage, Pixels, Window, px};
use std::{cell::Cell, ops::Range, rc::Rc};

struct Sheet {
    display: Rc<BackdropEffect>,
    image: Rc<EffectImage>,
    still: Vec<Range<usize>>,
    particles: Range<usize>,
}

pub(super) struct Page {
    sheets: Vec<Sheet>,
    moving: Vec<usize>,
    stamps: Option<Vec<media::Draw>>,
    saved: Cell<bool>,
    left: Cell<Vec<Bounds<Pixels>>>,
}

impl Scene {
    pub(in crate::desktop) fn reuse_particle_layers(&mut self, shown: &Self) {
        let Some(old) = &shown.particles else { return };
        let Some(page) = self.particles.as_mut().and_then(Rc::get_mut) else { return };
        if old.moving != page.moving || old.sheets.len() != page.sheets.len() { return; }
        for &i in &page.moving {
            self.parts[i].due = self.parts[i].due.min(shown.parts[i].due);
        }
        if old.saved.get() && old.sheets.iter().zip(&page.sheets).all(|(a, b)| {
            a.still == b.still && a.display.bounds == b.display.bounds
        }) {
            for (a, b) in old.sheets.iter().zip(&mut page.sheets) {
                b.display = a.display.clone();
                b.image = a.image.clone();
            }
            page.saved.set(true);
        }
    }
}

impl Page {
    pub(super) fn new(scene: &Scene, scale: f32) -> Option<Self> {
        if scene.parts.is_empty() || scene.visible_cycles().next().is_some() || !scene.arcs().is_empty() {
            return None;
        }
        let viewport = scene.frame.as_ref()?.viewport;
        let items = scene.items();
        if items.iter().any(|item| match &item.shape {
            Shape::Glass(glass) => glass.opening(),
            Shape::Masked(inner, _) => reads_frame(inner),
            _ => false,
        }) { return None; }
        let mut start = 0;
        let mut gaps = Vec::new();
        let mut moving = Vec::new();
        let mut reaches = Vec::new();
        for (i, part) in scene.parts.iter().enumerate() {
            if scene.is_behind(&part.items) || part.due == f64::INFINITY { continue; }
            let bounds = part.particle_area()?;
            if part.items.start < start || moving.len() == 64 { return None; }
            gaps.push(start..part.items.start);
            start = part.items.end;
            reaches.push(layer::whole_pixels(bounds.dilate(px(1. / scale)), scale));
            moving.push(i);
        }
        let first = &scene.parts[*moving.first()?];
        gaps[0].start = items.len() - visible_tail(items, viewport, scale).len();
        if gaps[0].start > first.items.start { return None; }
        gaps.push(start..items.len());
        let stamps = moving.iter().map(|&index| {
            let part = &scene.parts[index];
            if part.wait != first.wait || part.due != first.due { return None; }
            part.stamp(scene).cloned()
        }).collect();
        let mut pixels = 0u64;
        let mut sheets = Vec::new();
        let mut groups = vec![(0, viewport)];
        for (i, gap) in gaps.iter().enumerate().skip(1) {
            let mut area: Option<Bounds<Pixels>> = None;
            let mut separate = false;
            let mut reads = false;
            let changed = scene.parts_in(gap).flat_map(|(_, shown)| shown.items());
            for item in items[gap.clone()].iter().chain(changed) {
                let drawn = match &item.shape {
                    Shape::Row(row, by) => (row.ink + *by).intersect(&item.clip),
                    Shape::Backdrop(backdrop) => backdrop.read().union(&backdrop.bounds),
                    Shape::Group(_, area) => *area,
                    _ => damage::covered(item, scale),
                };
                if drawn.is_empty() { continue; }
                let drawn = drawn.dilate(px(2.)).intersect(&viewport);
                let current = groups.last().unwrap().0;
                separate |= reaches[current..i].iter().any(|reach| drawn.intersects(reach));
                reads |= reads_frame(&item.shape);
                area = Some(area.map_or(drawn, |bounds| bounds.union(&drawn)));
            }
            if reads && (separate || groups.len() > 1) { return None; }
            if separate {
                groups.push((i, area?));
            } else if groups.len() > 1 && let Some(area) = area {
                let last = groups.last_mut().unwrap();
                last.1 = last.1.union(&area);
            }
        }
        for (i, &(from, bounds)) in groups.iter().enumerate() {
            let end = groups.get(i + 1).map_or(gaps.len(), |next| next.0);
            let area = group::area(bounds, scale)?;
            let size = [area.size.width, area.size.height].map(|side| side.as_f32() as u32);
            if size.iter().any(|side| *side == 0 || *side > 8192) { return None; }
            pixels += u64::from(size[0]) * u64::from(size[1]);
            if pixels > 12 << 20 { return None; }
            let image = navigation::texture(size);
            let offset = [area.left().as_f32(), area.top().as_f32()];
            let display = Rc::new(group::page_effect(image.clone(), offset, 1., area, i == 0));
            sheets.push(Sheet { display, image, still: gaps[from..end].to_vec(), particles: from..end.min(moving.len()) });
        }
        Some(Self { sheets, moving, stamps, saved: Cell::new(false), left: Cell::default() })
    }

    pub(super) fn direct(&self) -> bool { self.stamps.is_some() && !damage::SHOWS_DAMAGE.get() }

    pub(super) fn paint(&self, scene: &Scene, window: &mut Window, cx: &mut App) {
        let mut letters = text::Letters::default();
        if !self.saved.replace(true) {
            group::begin_frame();
            for sheet in &self.sheets {
                for range in &sheet.still {
                    scene.paint_items(range.clone(), &mut letters, window, cx);
                }
                group::capture(sheet.image.clone(), sheet.display.bounds, window);
            }
        }
        for sheet in &self.sheets {
            window.paint_backdrop_effect(sheet.display.clone());
            for p in sheet.particles.clone() {
                let part = &scene.parts[self.moving[p]];
                if let Some(stamps) = &self.stamps && self.direct() {
                    part.paint_stamp(scene.time, &stamps[p], window);
                } else if let Some(shown) = &part.shown {
                    shown.paint_run(0..shown.items().len(), &mut letters, window, cx);
                } else {
                    scene.paint_run(part.items.clone(), &mut letters, window, cx);
                }
            }
        }
        scene.mark_parts(0, self.moving.iter().map(|&i| scene.parts[i].items.clone()), &self.left, window);
    }
}
