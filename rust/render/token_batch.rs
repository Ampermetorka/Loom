use super::{Batch, Error, runtime_batch, stage};
use loom_render::{geometry::Affine, token_field::{Cross, Layer}};

impl Batch<'_> {
    pub(super) fn tokens(
        &mut self,
        layer: &Layer,
        exact: Option<Affine>,
        opacity: f64,
    ) -> Result<(), Error> {
        for chip in layer.field.visible(layer.view) {
            self.spend(2)?;
            let alpha = opacity * f64::from(chip.line.opacity);
            let quad = chip.plate();
            if let Some(t) = exact {
                self.exact_quad(quad, t, alpha)?;
            } else {
                stage(|s| self.quad(s, quad, alpha))?;
            }
            self.text_lines(&[chip.line], exact, opacity)?;
            match layer.cross(chip) {
                Cross::Picture(picture) => {
                    self.spend(1)?;
                    self.picture(exact.map_or(picture, |t| picture.transformed(t)), alpha)?;
                }
                Cross::Mark(mark) => mark.draw(exact.unwrap_or(Affine::IDENTITY), |list| {
                    runtime_batch::drawing(self, list, alpha * Cross::MARK_OPACITY, None)
                })?,
            }
        }
        Ok(())
    }
}
