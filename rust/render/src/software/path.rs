//! `Command::Path`: a filled or stroked outline. The points are in points; the
//! path's own transform and the page scale put them on the pixels, and the
//! canvas fills or strokes them as the window's painter does.

use super::{PaintError, Painter};
use crate::{
    geometry::{Affine, Edges},
    list::Error,
    path::{Path, PathStyle},
    picture_layer::PictureLayer,
};
use loom_pixels::{Cap, Element, Join, Pen, polygon_coverage};

impl Painter<'_> {
    pub(super) fn path(&self, image: &mut PictureLayer, path: Path, clip: Edges) -> Result<(), PaintError> {
        if path.gradient.is_some() {
            return Err(PaintError::Unsupported("gradient path"));
        }
        let verbs = path.verbs.slice(self.list.verbs).ok_or(Error::Index)?;
        let points = path.coordinates.slice(self.list.coordinates).ok_or(Error::Index)?;
        let elements = elements(verbs, points).ok_or(Error::Index)?;
        let [r, g, b, a] = path.color.to_be_bytes().map(|v| f32::from(v) / 255.);
        let color = [b * a, g * a, r * a, a];
        let (fill, stroke, even_odd, pen) = match path.style {
            PathStyle::Fill { even_odd } => (color, [0.; 4], even_odd, None),
            PathStyle::Stroke { width, miter, cap, join, dash } => {
                if dash.count > 0 {
                    return Err(PaintError::Unsupported("dashed path"));
                }
                let pen = Pen {
                    width: f64::from(width),
                    miter_limit: f64::from(miter),
                    cap: [Cap::Butt, Cap::Round, Cap::Square][cap as usize % 3],
                    join: [Join::Miter, Join::Round, Join::Bevel][join as usize % 3],
                };
                ([0.; 4], color, false, Some(pen))
            }
        };
        if !clip.positive() || a <= 0. {
            return Ok(());
        }
        let pen = pen.unwrap_or(Pen { width: 0., cap: Cap::Butt, join: Join::Miter, miter_limit: 4. });
        let device = path.transform.then(Affine { a: self.scale, d: self.scale, ..Affine::IDENTITY });
        let mut layer = image.empty();
        layer.draw_path(&elements, device, fill, even_odd, stroke, &pen, 0.0..1.0)?;
        let area = layer.area().clone();
        let whole = Edges {
            left: area.columns.start as f64,
            top: area.rows.start as f64,
            right: area.columns.end as f64,
            bottom: area.rows.end as f64,
        };
        if clip.intersect(whole) != whole {
            let coverage = polygon_coverage(&[super::corners(clip.intersect(whole))], false, layer.area());
            layer.ink().canvas_mut().keep(&coverage);
        }
        image.composite(&layer, 1.)?;
        Ok(())
    }
}

fn elements(verbs: &[u8], points: &[f32]) -> Option<Vec<Element>> {
    let mut at = points.iter().map(|&p| f64::from(p));
    let mut next = || Some([at.next()?, at.next()?]);
    let mut out = Vec::with_capacity(verbs.len());
    let mut here = [0.; 2];
    for verb in verbs {
        out.push(match verb {
            0 => {
                here = next()?;
                Element::Move(here)
            }
            1 => {
                here = next()?;
                Element::Line(here)
            }
            2 => {
                let (c, p) = (next()?, next()?);
                let third = |a: f64, b: f64| a + (b - a) * 2. / 3.;
                let one = [third(here[0], c[0]), third(here[1], c[1])];
                let two = [third(p[0], c[0]), third(p[1], c[1])];
                here = p;
                Element::Curve(one, two, p)
            }
            3 => {
                let (one, two, p) = (next()?, next()?, next()?);
                here = p;
                Element::Curve(one, two, p)
            }
            4 => Element::Close,
            _ => return None,
        });
    }
    Some(out)
}
