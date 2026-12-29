use crate::glyph::Filter;
use crate::grass::Rows;
use crate::math::{add, cross, dot, pack, scale, sub, transform};
use crate::{
    BAND, Emitter, Error, Frame, Glyph, GlyphMaterial, GrassField, Panel, Phases, Scene, Surface, View, Water,
    ascii_info,
};
use std::mem::size_of;
use std::ops::Range;

pub(crate) const SAMPLES: [[f32; 2]; 4] = [[0.375, 0.125], [0.875, 0.375], [0.125, 0.625], [0.625, 0.875]];
const UP: [f32; 3] = [0., 1., 0.];

#[derive(Clone, Copy, Debug)]
pub struct DetailLimits {
    pub grass: usize,
    pub particles: usize,
    pub emissions: usize,
}

impl DetailLimits {
    pub const UNTRUSTED: Self = Self { grass: 20_000, particles: 3_000, emissions: 1_000 };
    pub const USER: Self = Self { grass: 80_000, particles: 8_000, emissions: 4_000 };
    pub const APP: Self = Self { grass: 250_000, particles: 20_000, emissions: 8_000 };
}

impl Default for DetailLimits {
    fn default() -> Self {
        Self::UNTRUSTED
    }
}

#[derive(Clone, Debug, Default)]
pub struct Details {
    pub limits: DetailLimits,
    pub time: f64,
    pub phases: Phases,
    pub frost: f32,
    pub wetness: f32,
    pub water: Water,
    pub letters: Vec<Option<Glyph>>,
    pub masks: Vec<Option<Glyph>>,
    pub glyphs: Vec<GlyphMaterial>,
    pub grass: Vec<GrassField>,
    pub pushers: Vec<[f32; 3]>,
    pub particles: Vec<ParticleCard>,
    pub panels: Vec<Panel>,
    pub emitters: Vec<Emitter>,
    pub sprites_behind: Option<crate::SpriteLayer>,
    pub sprites_in_front: Option<crate::SpriteLayer>,
}

impl Details {
    pub(crate) fn mask(&self, key: usize) -> Option<&Glyph> {
        if key >= 768 || key & 255 <= 32 {
            return None;
        }
        self.masks.get(key)?.as_ref()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ParticleCard {
    pub centre: [f32; 3],
    pub across: [f32; 3],
    pub along: [f32; 3],
    pub color: [f32; 3],
    pub code: u8,
    pub lit: bool,
    pub narrow: bool,
}

pub(crate) struct Shape {
    pub origin: [f32; 3],
    pub across: [f32; 3],
    pub down: [f32; 3],
    pub tint: [f32; 3],
    pub surface: usize,
    pub key: usize,
    pub share: f32,
}

pub(crate) struct Card {
    shape: Shape,
    filter: Filter,
    pub left: usize,
    pub right: usize,
    top: usize,
    bottom: usize,
    rows: Option<usize>,
    pub base: [f32; 4],
    pub dx: [f32; 4],
    pub dy: [f32; 4],
}

fn inverse(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [[f32; 3]; 3] {
    let r0 = cross(b, c);
    let r1 = cross(c, a);
    let r2 = cross(a, b);
    let det = dot(a, r0);
    let k = if det.abs() > 1e-12 { 1. / det } else { 0. };
    std::array::from_fn(|i| [r0[i] * k, r1[i] * k, r2[i] * k])
}

impl Card {
    fn project(shape: Shape, view: &View, size: [usize; 2]) -> Option<(Self, f32)> {
        let project = |[x, y, z]: [f32; 3], w| transform(view.view_proj, [x, y, z, w]);
        let a = project(shape.origin, 1.);
        let u = project(shape.across, 0.);
        let v = project(shape.down, 0.);
        let b = add(a, u);
        let c = add(a, v);
        let d = add(b, v);
        let corners = [a, b, c, d];
        if !corners.iter().flatten().chain(&shape.tint).all(|v| v.is_finite()) || !corners.iter().any(|q| q[2] >= 0.) {
            return None;
        }
        let size = size.map(|d| d as f32);
        let half = scale(size, 0.5);
        let mut low = [0f32; 2];
        let mut high = size;
        let mut filled = 0.;
        if corners.iter().all(|q| q[3] > 0.) {
            let points = corners.map(|[x, y, _, w]| [half[0] + x / w * half[0], half[1] - y / w * half[1]]);
            let mut bounds = [0.; 2];
            for i in 0..2 {
                let least = points.iter().map(|p| p[i]).fold(f32::INFINITY, f32::min);
                let most = points.iter().map(|p| p[i]).fold(f32::NEG_INFINITY, f32::max);
                low[i] = low[i].max(least);
                high[i] = high[i].min(most);
                bounds[i] = most - least;
            }
            let along = sub(points[1], points[0]);
            let up = sub(points[2], points[0]);
            filled = (along[0] * up[1] - along[1] * up[0]).abs() / (bounds[0] * bounds[1]);
        }
        if low[0] >= high[0] || low[1] >= high[1] {
            return None;
        }
        let screen = |[x, y, _, w]: [f32; 4]| [(x + w) * half[0], (w - y) * half[1], w];
        let [x, y, start] = inverse(screen(u), screen(v), screen(a));
        let z = [u[2], v[2], a[2]];
        let extend = |d: [f32; 3]| [d[0], d[1], d[2], dot(z, d)];
        let [base, dx, dy] = [start, x, y].map(extend);
        if x == [0.; 3] || y == [0.; 3] || ![base, dx, dy].iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let w = (a[3] + d[3]) * 0.5;
        let slope = |[x, y, z]: [f32; 3]| [(x - z * 0.5) * w * shape.share, (y - z * 0.5) * w];
        let filter = Filter::new(slope(x), slope(y));
        Some((
            Self {
                shape,
                filter,
                left: low[0] as usize,
                top: low[1] as usize,
                right: high[0].ceil() as usize,
                bottom: high[1].ceil() as usize,
                base,
                dx,
                dy,
                rows: None,
            },
            filled,
        ))
    }

    fn ink(
        &self,
        center: [f32; 4],
        glyph: &Glyph,
        surface: &Surface,
        view: &View,
        frame: &Frame,
    ) -> Option<(u32, [f32; 3])> {
        let u = center[0] / center[2];
        let v = center[1] / center[2];
        let s = &self.shape;
        if !glyph.covers([0.5 + (u - 0.5) * s.share, v], self.filter) {
            return None;
        }
        let world = add(add(s.origin, scale(s.across, u)), scale(s.down, v));
        let base = scale(s.tint, 0.7 + (1. - v) * 0.4);
        let shadow = view.light.projection.as_ref().map(|_| &frame.shadow);
        let lit = view.light.color(view.eye, surface, base, 1., world, UP, shadow);
        Some((pack(view.light.fogged(view.eye, lit, world)), world))
    }
}

#[derive(Default)]
pub(crate) struct Cards {
    pub(crate) cards: Vec<Card>,
    pub(crate) surfaces: Vec<Surface>,
    rows: Vec<Rows>,
    bands: Vec<Vec<u32>>,
    references: usize,
    pub animating: bool,
}

impl Cards {
    pub fn bytes(&self) -> usize {
        self.cards.capacity() * size_of::<Card>()
            + self.surfaces.capacity() * size_of::<Surface>()
            + self.rows.capacity() * size_of::<Rows>()
            + self.bands.capacity() * size_of::<Vec<u32>>()
            + self.bands.iter().map(|v| v.capacity() * 4).sum::<usize>()
    }

    pub fn prepare(&mut self, detail: &Details, view: &View, width: usize, height: usize) -> Result<(), Error> {
        if detail.grass.len() > 65_536
            || detail.glyphs.len() > 128
            || detail.letters.len() > 768
            || detail.masks.len() > 768
            || detail.glyphs.iter().any(|g| g.codes.len() > 16 || g.weight > 2)
        {
            return Err(Error::Limit);
        }
        if view.linear || (detail.grass.is_empty() && detail.particles.is_empty()) {
            *self = Self::default();
            return Ok(());
        }
        self.cards.clear();
        self.surfaces.clear();
        self.rows.clear();
        self.references = 0;
        self.animating = false;
        self.bands.resize_with(height.div_ceil(BAND), Vec::new);
        for band in &mut self.bands {
            if band.capacity() > 4096.max(band.len() * 4) { *band = Vec::new() } else { band.clear() }
        }
        self.surfaces.try_reserve(detail.grass.len() + 2).map_err(|_| Error::Limit)?;
        let size = [width, height];
        self.grass(detail, view, size)?;
        let lit = self.surfaces.len();
        for kind in [1, 0] {
            self.surfaces.push(Surface { receives: false, ..Surface::new(kind, 0, 0) });
        }
        let mut area = (width * height).max(1 << 20) * 32;
        for p in detail.particles.iter().take(detail.limits.particles.min(20_000) * 4) {
            let key = usize::from(p.code);
            let Some(glyph) = detail.mask(key) else { continue };
            let shape = Shape {
                origin: add(p.centre, scale(sub(p.along, p.across), 0.5)),
                across: p.across,
                down: p.along.map(|v| -v),
                tint: p.color,
                surface: lit + usize::from(!p.lit),
                key,
                share: if p.narrow { 0.35 } else { 1. },
            };
            self.add(shape, glyph, view, size, &mut area)?;
            if area == 0 {
                break;
            }
        }
        Ok(())
    }

    pub(crate) fn add(
        &mut self,
        shape: Shape,
        glyph: &Glyph,
        view: &View,
        size: [usize; 2],
        area: &mut usize,
    ) -> Result<(), Error> {
        let Some((mut card, filled)) = Card::project(shape, view, size) else { return Ok(()) };
        let width = card.right - card.left;
        let cost = width * (card.bottom - card.top);
        if cost > *area {
            return Ok(());
        }
        *area -= cost;
        if width > 6
            && card.shape.share == 1.
            && width as f32 * (1. - filled * glyph.spans(card.filter.level).share) > 6.
        {
            card.rows = Some(self.rows.len());
            self.rows.try_reserve(1).map_err(|_| Error::Limit)?;
            self.rows.push(Rows::new(&card, size.map(|v| v as f32)));
        }
        let id = self.cards.len() as u32;
        let first = card.top / BAND;
        let end = card.bottom.div_ceil(BAND);
        self.references += end - first;
        if self.references > 16_777_216 {
            return Err(Error::Limit);
        }
        self.cards.try_reserve(1).map_err(|_| Error::Limit)?;
        self.cards.push(card);
        for band in &mut self.bands[first..end] {
            band.try_reserve(1).map_err(|_| Error::Limit)?;
            band.push(id);
        }
        Ok(())
    }

    pub fn draws(&self, band: usize) -> bool {
        self.bands.get(band).is_some_and(|b| !b.is_empty())
    }

    fn columns(&self, card: &Card, row: [f32; 4], glyph: &Glyph) -> Range<usize> {
        if let Some(index) = card.rows {
            self.rows[index].columns(card, row, glyph.spans(card.filter.level))
        } else {
            card.left..card.right
        }
    }

    fn visible<'a>(
        &'a self,
        detail: &'a Details,
        top: usize,
    ) -> impl Iterator<Item = (&'a Card, &'a Surface, &'a Glyph)> {
        self.bands.get(top / BAND).into_iter().flatten().filter_map(move |&id| {
            let card = &self.cards[id as usize];
            Some((card, &self.surfaces[card.shape.surface], detail.mask(card.shape.key)?))
        })
    }

    pub fn draw_ascii(
        &self,
        scene: &Scene,
        frame: &Frame,
        top: usize,
        depth: &mut [f32],
        info: &mut [[u8; 4]],
        pixels: &mut [u8],
    ) {
        let view = &scene.view;
        let bottom = frame.height.min(top + BAND);
        for (card, surface, glyph) in self.visible(&scene.detail, top) {
            let offset = scale(add(card.dx, card.dy), 0.5);
            for y in top.max(card.top)..bottom.min(card.bottom) {
                let row = (y - top) * frame.width;
                let origin = add(card.base, scale(card.dy, y as f32));
                for x in self.columns(card, origin, glyph) {
                    let i = row + x;
                    let center = add(add(origin, scale(card.dx, x as f32)), offset);
                    let [u, v, q, z] = center;
                    if z >= 0.
                        && z < depth[i]
                        && u >= 0.
                        && u < q
                        && v >= 0.
                        && v < q
                        && let Some((pixel, world)) = card.ink(center, glyph, surface, view, frame)
                    {
                        depth[i] = z;
                        info[i] = ascii_info(surface.ascii_style, surface.ascii_set, view.eye, world, UP);
                        pixels[i * 4..i * 4 + 4].copy_from_slice(&pixel.to_le_bytes());
                    }
                }
            }
        }
    }

    pub fn draw(&self, scene: &Scene, frame: &Frame, top: usize, depth: &mut [[f32; 4]], samples: &mut [[u32; 4]]) {
        let bottom = frame.height.min(top + BAND);
        for (card, surface, glyph) in self.visible(&scene.detail, top) {
            let offset = scale(add(card.dx, card.dy), 0.5);
            let steps = SAMPLES.map(|[sx, sy]| add(scale(card.dx, sx), scale(card.dy, sy)));
            for y in top.max(card.top)..bottom.min(card.bottom) {
                let row = (y - top) * frame.width;
                let origin = add(card.base, scale(card.dy, y as f32));
                for x in self.columns(card, origin, glyph) {
                    let i = row + x;
                    let at = add(origin, scale(card.dx, x as f32));
                    let mut mask = 0u8;
                    for (j, step) in steps.iter().enumerate() {
                        let [u, v, q, z] = add(*step, at);
                        if z < depth[i][j] && z >= 0. && u >= 0. && u < q && v >= 0. && v < q {
                            mask |= 1 << j
                        }
                    }
                    if mask == 0 {
                        continue;
                    }
                    let Some((pixel, _)) = card.ink(add(at, offset), glyph, surface, &scene.view, frame) else {
                        continue;
                    };
                    for (j, step) in steps.iter().enumerate() {
                        if mask & (1 << j) != 0 {
                            depth[i][j] = step[3] + at[3];
                            samples[i][j] = pixel
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
