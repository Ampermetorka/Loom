use super::*;
use loom_ascii_3d::{Analyzer, Cell, Composer, FineRegion, Frame, Glyphs, Image, Masks};
use loom_raster_3d::metal::{self, Sheet};
use loom_scene_3d::{AsciiFrame, AsciiStyle};
use std::collections::HashMap;

pub use loom_scene_3d::GlyphMask;

pub fn letter(c: char, [width, height]: [usize; 2], draw: impl FnOnce() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    if !(2..=256).contains(&width) || !(2..=256).contains(&height) || c.len_utf16() != 1 {
        return None;
    }
    if c == ' ' { Some(vec![0; width * height]) } else { draw() }
}

struct Atlas {
    slot: [usize; 2],
    bold: bool,
    names: [String; 4],
    glyphs: Glyphs,
    alpha: Vec<u8>,
    sheet: Option<Sheet>,
}

impl Atlas {
    fn is_of(&self, style: &AsciiStyle, slot: [usize; 2]) -> bool {
        self.slot == slot && self.bold == style.bold && self.names == style.glyphs
    }

    fn sheet(&mut self) -> Result<Sheet, Error> {
        if self.sheet.is_none() {
            let [width, height] = self.slot;
            let size = [width, self.alpha.len() / width.max(1)];
            debug_assert!(size[1].is_multiple_of(height));
            self.sheet = Some(Sheet::new(size, 1, 1, self.alpha.clone()).map_err(|_| Error::Resource)?);
        }
        self.sheet.clone().ok_or(Error::Resource)
    }

    fn new(style: &AsciiStyle, slot: [usize; 2], mask: GlyphMask) -> Self {
        let count = slot[0] * slot[1];
        let mut images = HashMap::new();
        let mut alpha = Vec::new();
        let mut set = |s: &str, fixed: bool| {
            let mut seen = Vec::new();
            for c in s.chars() {
                if !fixed && seen.contains(&c) {
                    continue;
                }
                let image = images
                    .entry(c)
                    .or_insert_with(|| mask(c, slot, style.bold).filter(|p| p.len() == count));
                if let Some(image) = image {
                    alpha.extend_from_slice(image);
                } else if fixed {
                    alpha.resize(alpha.len() + count, 0);
                } else {
                    continue;
                }
                seen.push(c);
            }
            if seen.is_empty() {
                alpha.resize(alpha.len() + count, 0);
            }
            seen.len().max(1) as u8
        };
        let [ramp, edges, water, grass] = &style.glyphs;
        let ramp = set(ramp, false);
        set(edges, true);
        let water = set(water, false);
        let grass = set(grass, false);
        let stars = set("·+*", false);
        set(" .,", true);
        Self {
            slot,
            bold: style.bold,
            names: style.glyphs.clone(),
            glyphs: Glyphs {
                ramp,
                water,
                grass,
                stars,
            },
            alpha,
            sheet: None,
        }
    }
}

type FineRects = [[f32; 4]; loom_ascii_3d::MAX_FINE_RECTS];

#[derive(Default)]
pub(super) struct Pass {
    atlas: Option<Atlas>,
    fine: Option<Atlas>,
    analyzer: Analyzer,
    composer: Composer,
    cells: Vec<Cell>,
    pixels: Vec<u8>,
}

impl Pass {
    fn prepare(&mut self, target: [usize; 2], ascii: &AsciiFrame<'_>, mask: GlyphMask) -> (FineRects, FineRegion) {
        let AsciiFrame { style, grid, rects, level, .. } = ascii;
        if self.atlas.as_ref().is_none_or(|atlas| !atlas.is_of(style, grid.cell)) {
            self.atlas = Some(Atlas::new(style, grid.cell, mask));
        }
        let mut fine = FineRects::default();
        let region = grid.fine_region(target, rects, *level, &mut fine);
        let slot = [region.slot_x, region.slot_y];
        if region.count == 0 {
            self.fine = None;
        } else if self.fine.as_ref().is_none_or(|atlas| !atlas.is_of(style, slot)) {
            self.fine = Some(Atlas::new(style, slot, mask));
        }
        (fine, region)
    }

    fn frame<'a>(
        scene: &loom_raster_3d::Scene,
        ascii: &AsciiFrame<'a>,
        region: FineRegion,
        fine: &'a FineRects,
        image: Option<loom_raster_3d::Image<'a>>,
    ) -> Frame<'a> {
        let AsciiFrame { style, grid, fog, .. } = ascii;
        let empty = loom_raster_3d::Image {
            width: grid.scene[0],
            height: grid.scene[1],
            pixels: &[],
            depth: &[],
            info: &[],
            sets: &[],
            tints: &[],
        };
        let image = image.unwrap_or(empty);
        Frame {
            width: image.width,
            height: image.height,
            cols: grid.size[0],
            rows: grid.size[1],
            pixels: image.pixels,
            info: image.info,
            depth: image.depth,
            sets: image.sets,
            tints: image.tints,
            cell: grid.cell,
            time: if style.config.animate { scene.detail.time as f32 } else { 0. },
            background: scene.view.background,
            fog_color: *fog,
            fine_level: region.level.max(1),
            fine_rects: &fine[..region.count],
            config: loom_ascii_3d::Config { palette: &style.palette, ..style.config.clone() },
        }
    }

    pub(super) fn describe(
        &mut self,
        scene: &loom_raster_3d::Scene,
        target: [usize; 2],
        ascii: &AsciiFrame<'_>,
        mask: GlyphMask,
    ) -> Result<metal::Ascii, Error> {
        let (rects, region) = self.prepare(target, ascii, mask);
        let atlas = self.atlas.as_mut().ok_or(Error::Resource)?;
        let [sets, tints] = scene.ascii_sets.all();
        let frame = Frame { sets, tints, ..Self::frame(scene, ascii, region, &rects, None) };
        let config = &frame.config;
        let fine = match &mut self.fine {
            Some(atlas) if region.cells > 0 => Some(metal::Fine {
                cells: [region.cols, region.rows],
                area: [region.x, region.y, region.width, region.height],
                letters: atlas.sheet()?,
            }),
            _ => None,
        };
        Ok(metal::Ascii {
            size: ascii.grid.scene,
            cells: ascii.grid.size,
            uniforms: frame.uniforms(atlas.glyphs, target),
            finds_edges: config.edges || config.outline > 0.,
            letters: atlas.sheet()?,
            fine,
        })
    }

    pub(super) fn draw(
        &mut self,
        raster: &mut Renderer,
        scene: &loom_raster_3d::Scene,
        target: [usize; 2],
        ascii: AsciiFrame<'_>,
        mask: GlyphMask,
    ) -> Result<Arc<[u8]>, Error> {
        let grid = ascii.grid;
        let (rects, region) = self.prepare(target, &ascii, mask);
        let atlas = self.atlas.as_ref().ok_or(Error::Resource)?;
        let [width, height] = grid.scene;
        let image = raster
            .draw(scene, width, height)
            .map_err(|_| Error::Resource)?;
        let [cols, rows] = grid.size;
        let frame = Self::frame(scene, &ascii, region, &rects, Some(image));
        self.cells
            .resize(cols.checked_mul(rows).ok_or(Error::Limit)?, Cell::default());
        let detail = self.analyzer
            .analyze_detail(&frame, atlas.glyphs, self.fine.as_ref().map(|a| a.glyphs), &mut self.cells)
            .map_err(|_| Error::Resource)?;
        let image = Image {
            frame: &frame,
            atlas: Masks {
                slot: grid.cell,
                alpha: &atlas.alpha,
            },
            coarse: &self.cells,
            fine: self.fine.as_ref().map(|a| Masks { slot: a.slot, alpha: &a.alpha }),
            detail,
        };
        let [w, h] = target;
        self.pixels.resize(
            w.checked_mul(h)
                .and_then(|n| n.checked_mul(4))
                .ok_or(Error::Limit)?,
            0,
        );
        self.composer
            .compose(&image, w, h, &mut self.pixels)
            .map_err(|_| Error::Resource)?;
        Ok(Arc::from(self.pixels.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas(glyphs: [&str; 4], mask: GlyphMask) -> Atlas {
        let (config, palette) = (loom_ascii_3d::Config::default(), Vec::new());
        Atlas::new(&AsciiStyle { config, palette, glyphs: glyphs.map(str::to_owned), bold: false }, [1, 1], mask)
    }

    #[test]
    fn letters_keep_their_order_and_edges_their_places_when_a_symbol_is_missing() {
        let names = ["é🙂é##~", "-🙂-~", "~~+~", "X?"];
        let set = atlas(names, |c, _, _| "é~-+".contains(c).then(|| vec![c as u8]));
        let Glyphs { ramp, water, grass, stars } = set.glyphs;
        assert_eq!([ramp, water, grass, stars], [2, 2, 1, 1]);
        let g = set.glyphs;
        assert_eq!([g.water_start(), g.grass_start(), g.star_start(), g.quiet_start()], [6, 8, 9, 10]);
        let [e, tilde, minus, plus] = ['é', '~', '-', '+'].map(|c| c as u8);
        assert_eq!(set.alpha, [e, tilde, minus, 0, minus, tilde, tilde, plus, 0, plus, 0, 0, 0]);
        assert!(atlas(names, |c, _, _| Some(vec![c as u8])).alpha.ends_with(b" .,"));
    }

    #[test]
    fn an_empty_font_keeps_a_valid_slot_in_every_range() {
        let set = atlas([" .:-=+*#%@", "|/-\\", " .-~=≈", " .,;!|"], |_, _, _| None);
        assert_eq!(set.glyphs, Glyphs { ramp: 1, water: 1, grass: 1, stars: 1 });
        assert_eq!(set.alpha, [0; 11]);
    }

    #[test]
    fn quiet_dots_do_not_depend_on_the_ramp_and_an_invalid_mask_is_ignored() {
        let style = AsciiStyle {
            config: loom_ascii_3d::Config::default(),
            palette: Vec::new(),
            glyphs: ["#".into(), "|/-\\".into(), "~".into(), "|".into()],
            bold: false,
        };
        let set = Atlas::new(&style, [4, 6], |c, [w, h], _| {
            if c == '~' {
                return Some(vec![1, 2]);
            }
            Some(vec![if c == '.' || c == ',' { 255 } else { 0 }; w * h])
        });
        let slot = 4 * 6;
        let sample = |glyph: u8| set.alpha[usize::from(glyph) * slot];
        assert_eq!(sample(set.glyphs.quiet_start() + 1), 255);
        assert_eq!(sample(set.glyphs.quiet_start() + 2), 255);
        assert_eq!(set.glyphs.water, 1);
        assert_eq!(sample(set.glyphs.water_start()), 0);
    }
}

