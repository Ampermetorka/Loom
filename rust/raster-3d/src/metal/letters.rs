use super::resources::Sheet;
use crate::{Details, Error, Glyph};
use std::sync::Arc;

const PLAIN: usize = 94;
const EXTRA: usize = 64;
const WEIGHTS: usize = 3;

pub(super) struct Letters {
    known: Vec<Option<Glyph>>,
    pub sheet: Sheet,
}

fn layer(key: usize) -> Option<usize> {
    let (weight, code) = (key / 256, key % 256);
    match code {
        _ if weight >= WEIGHTS => None,
        33..=126 => Some(weight * PLAIN + code - 33),
        128..=191 => Some(WEIGHTS * PLAIN + weight * EXTRA + code - 128),
        _ => None,
    }
}

impl Letters {
    fn is_of(&self, detail: &Details) -> bool {
        self.known.len() == detail.letters.len()
            && self.known.iter().zip(&detail.letters).all(|pair| match pair {
                (Some(old), Some(new)) => Arc::ptr_eq(&old.0, &new.0),
                (None, None) => true,
                _ => false,
            })
    }

    pub fn refresh(kept: &mut Option<Self>, detail: &Details) -> Result<(), Error> {
        let wants = !(detail.glyphs.is_empty() && detail.grass.is_empty() && detail.particles.is_empty());
        if !wants || detail.letters.iter().all(Option::is_none) {
            *kept = None;
        } else if kept.as_ref().is_none_or(|kept| !kept.is_of(detail)) {
            let has_extra = detail.letters.iter().enumerate().any(|(key, glyph)| key % 256 >= 128 && glyph.is_some());
            let layers = WEIGHTS * (PLAIN + if has_extra { EXTRA } else { 0 });
            let mut alpha = vec![0; layers * Glyph::ALPHA_BYTES];
            for (key, glyph) in detail.letters.iter().enumerate() {
                if let (Some(glyph), Some(layer)) = (glyph, layer(key)) {
                    let start = layer * Glyph::ALPHA_BYTES;
                    glyph.write_alpha(&mut alpha[start..start + Glyph::ALPHA_BYTES]);
                }
            }
            let sheet = Sheet::new([Glyph::WIDTH, Glyph::HEIGHT], layers, 7, alpha)?;
            *kept = Some(Self { known: detail.letters.clone(), sheet });
        }
        Ok(())
    }
}
