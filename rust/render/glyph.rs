use super::{Error, Face, text, valid_face};
use crate::desktop::glass;
use loom_render::Frame;
use std::{borrow::Cow, rc::Rc};

pub use text::{LoomTextFace as Metrics, LoomTextLevel as Level};

fn plain(source: &str) -> Result<Cow<'_, str>, Error> {
    if source.len() > 1 << 20 {
        return Err(Error::Limit);
    }
    Ok(if source.contains('\0') {
        Cow::Owned(source.replace('\0', " "))
    } else {
        Cow::Borrowed(source)
    })
}

pub fn line_breaks(source: &str, out: &mut Vec<u32>) -> Result<(), Error> {
    text::batch::breaks(&plain(source)?, out);
    Ok(())
}

pub fn line_breaks_rc(source: &str) -> Result<Rc<[u32]>, Error> {
    Ok(text::batch::breaks_rc(&plain(source)?))
}

pub fn reading_parts(source: &str, out: &mut Vec<Level>) -> Result<(), Error> {
    text::batch::levels(&plain(source)?, out);
    Ok(())
}

pub fn set_features(set: u16, tags: &[&str]) -> Result<(), Error> {
    if set == 0
        || tags.len() > 64
        || tags
            .iter()
            .any(|tag| tag.len() != 4 || !tag.bytes().all(|c| c.is_ascii_alphanumeric()))
    {
        return Err(Error::Geometry);
    }
    text::batch::features(set, tags);
    Ok(())
}

fn with_fonts<T>(face: Face<'_>, f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    if !valid_face(face) {
        return Err(Error::Geometry);
    }
    text::with_fonts(f)
}

#[derive(Clone, Debug, PartialEq)]
pub struct InkMask {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

impl Face<'_> {
    pub fn metrics(self) -> Result<Metrics, Error> {
        with_fonts(self, || Ok(text::batch::metrics(self)))
    }

    pub fn mask(self, source: &str, scale: f32, x: f32) -> Result<Option<InkMask>, Error> {
        if source.is_empty() || !(0.5..=8.).contains(&scale) || !x.is_finite() {
            return Ok(None);
        }
        let source = plain(source)?;
        with_fonts(self, || {
            let family = self.family.split('\0').next().unwrap_or("");
            let mask = glass::label_mask(
                &source,
                family,
                self.size,
                self.weight,
                self.flags,
                scale,
                [x, 0.],
                true,
            );
            let width = mask.width as usize;
            let height = mask.height as usize;
            if width == 0 || height == 0 {
                return Ok(None);
            }
            if width > 4096 || height > 4096 {
                return Err(Error::Limit);
            }
            let mut bytes = vec![0; width * height];
            if !glass::loom_label_mask_read(bytes.as_mut_slice().into()) {
                return Err(Error::Resource);
            }
            Ok(Some(InkMask {
                x: mask.x,
                y: mask.y,
                width,
                height,
                bytes,
            }))
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct GlyphMask {
    pub frame: Frame,
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

struct Key {
    source: Box<str>,
    family: Box<str>,
    flags: u32,
    size: f32,
    weight: f32,
    scale: f32,
    advance: f64,
}

#[derive(Default)]
pub struct GlyphMasks {
    masks: Vec<(Key, Rc<GlyphMask>)>,
    bytes: usize,
}

impl GlyphMasks {
    pub fn make(
        &mut self,
        source: &str,
        face: Face<'_>,
        scale: f32,
        advance: f64,
    ) -> Result<Option<Rc<GlyphMask>>, Error> {
        if !advance.is_finite() {
            return Err(Error::Geometry);
        }
        if let Some((_, mask)) = self.masks.iter().rev().find(|(key, _)| {
            key.size == face.size
                && key.weight == face.weight
                && key.flags == face.flags
                && key.scale == scale
                && key.advance == advance
                && key.source.as_ref() == source
                && key.family.as_ref() == face.family
        }) {
            return Ok(Some(mask.clone()));
        }
        let Some(ink) = face.mask(source, scale, (-advance / 2.) as f32)? else {
            return Ok(None);
        };
        let width = ink.width + 5;
        let height = ink.height + 5;
        if width > 4096 || height > 4096 {
            return Ok(None);
        }
        let mut bytes = vec![0; width * height];
        for (i, row) in ink.bytes.chunks_exact(ink.width).enumerate() {
            let start = (i + 2) * width + 2;
            bytes[start..start + ink.width].copy_from_slice(row);
        }
        let factor = f64::from(scale);
        let frame = Frame {
            x: (f64::from(ink.x) - 2.) / factor,
            y: (f64::from(ink.y) - 2.) / factor,
            width: width as f64 / factor,
            height: height as f64 / factor,
        };
        let cost = bytes.len() + source.len() + face.family.len();
        let result = Rc::new(GlyphMask {
            frame,
            width,
            height,
            bytes,
        });
        if cost <= 16 << 20 {
            if self.masks.len() >= 64 || self.bytes + cost > 16 << 20 {
                self.masks.clear();
                self.bytes = 0
            }
            let key = Key {
                source: source.into(),
                family: face.family.into(),
                size: face.size,
                weight: face.weight,
                flags: face.flags,
                scale,
                advance,
            };
            self.masks.push((key, result.clone()));
            self.bytes += cost;
        }
        Ok(Some(result))
    }
}

#[cfg(all(test, feature = "capture"))]
#[path = "glyph_tests.rs"]
mod tests;

impl InkMask {
    pub fn centered_baseline(&self, frame: Frame, scale: f64) -> Result<[f64; 2], Error> {
        if !scale.is_finite() || scale <= 0. {
            return Err(Error::Geometry);
        }
        let x = (f64::from(self.x) + self.width as f64 / 2.) / scale;
        let y = -(f64::from(self.y) + self.height as f64 / 2.) / scale;
        let snap = |value: f64| (value * scale).floor() / scale;
        let pen = [
            snap(frame.x + frame.width / 2. - x),
            frame.y + frame.height - snap(frame.height / 2. - y),
        ];
        if !pen.iter().all(|v| v.is_finite()) {
            return Err(Error::Geometry);
        }
        Ok(pen)
    }
}
