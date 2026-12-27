//! The layers of a group that move or mix what its children drew.

use super::{Painter, PaintError, corners};
use crate::{
    Frame,
    geometry::{Affine, Edges},
    list::{Command, Error},
    picture_layer::PictureLayer,
};
use loom_pixels::{Image, polygon_coverage};

impl Painter<'_> {
    /// `Layer::Transform`: the children are drawn upright into a layer of
    /// their own, and the layer is laid on the picture through the matrix,
    /// sampled bilinearly, with the edge of the layer smoothed. The matrix is
    /// in points, so its shift is scaled; what the matrix throws out of `clip`
    /// is cut. A matrix that cannot be inverted shows nothing.
    pub(super) fn turned(
        &self,
        image: &mut PictureLayer,
        t: Affine,
        children: &[Command],
        clip: Edges,
    ) -> Result<(), PaintError> {
        if children.is_empty() || !clip.positive() {
            return self.draw(image, children, Edges::default());
        }
        let device = Affine {
            tx: t.tx * self.scale,
            ty: t.ty * self.scale,
            ..t
        };
        if !device.is_finite() {
            return Err(Error::Geometry.into());
        }
        let mut content = image.empty();
        let area = content.area().clone();
        let whole = Edges {
            left: area.columns.start as f64,
            top: area.rows.start as f64,
            right: area.columns.end as f64,
            bottom: area.rows.end as f64,
        };
        self.draw(&mut content, children, whole)?;
        let (width, height) = (
            (area.columns.end - area.columns.start) as usize,
            (area.rows.end - area.rows.start) as usize,
        );
        let pixels = Image::new(content.bgra(), width, height, width * 4).ok_or(Error::Geometry)?;
        let mut turned = image.empty();
        let frame = Frame {
            x: whole.left,
            y: whole.top,
            width: whole.right - whole.left,
            height: whole.bottom - whole.top,
        };
        turned.draw_pixels(pixels, frame, device, false, None, None)?;
        if clip.intersect(whole) != whole {
            let coverage = polygon_coverage(&[corners(clip.intersect(whole))], false, turned.area());
            turned.ink().canvas_mut().keep(&coverage);
        }
        image.composite(&turned, 1.)?;
        Ok(())
    }
}
