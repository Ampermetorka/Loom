use super::*;
use loom_ascii_3d::{Analyzer, Cell, Composer, Frame, Glyphs, Image, Masks};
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
}

impl Atlas {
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
        }
    }
}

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
    pub(super) fn draw(
        &mut self,
        raster: &mut Renderer,
        scene: &loom_raster_3d::Scene,
        target: [usize; 2],
        ascii: AsciiFrame<'_>,
        mask: GlyphMask,
    ) -> Result<Arc<[u8]>, Error> {
        let AsciiFrame { style, grid, fog, rects, level } = ascii;
        if self
            .atlas
            .as_ref()
            .is_none_or(|a| a.slot != grid.cell || a.bold != style.bold || a.names != style.glyphs)
        {
            self.atlas = Some(Atlas::new(style, grid.cell, mask));
        }
        let atlas = self.atlas.as_ref().ok_or(Error::Resource)?;
        let [width, height] = grid.scene;
        let image = raster
            .draw(scene, width, height)
            .map_err(|_| Error::Resource)?;
        let [cols, rows] = grid.size;
        let mut fine = [[0.; 4]; loom_ascii_3d::MAX_FINE_RECTS];
        let region = grid.fine_region(target, &rects, level, &mut fine);
        let count = region.count;
        if count == 0 {
            self.fine = None;
        } else {
            let slot = [region.slot_x, region.slot_y];
            if self.fine.as_ref().is_none_or(|a| a.slot != slot || a.bold != style.bold || a.names != style.glyphs) {
                self.fine = Some(Atlas::new(style, slot, mask));
            }
        }
        let frame = Frame {
            width,
            height,
            cols,
            rows,
            pixels: image.pixels,
            info: image.info,
            depth: image.depth,
            sets: image.sets,
            tints: image.tints,
            cell: grid.cell,
            time: if style.config.animate {
                scene.detail.time as f32
            } else {
                0.
            },
            background: scene.view.background,
            fog_color: fog,
            fine_level: region.level.max(1),
            fine_rects: &fine[..count],
            config: loom_ascii_3d::Config {
                palette: &style.palette,
                ..style.config.clone()
            },
        };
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

