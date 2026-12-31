mod bands;
mod channel;
#[cfg(test)]
mod checks;
mod palette;
mod reader;
mod writer;

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use reader::Bitmap;
pub(super) use writer::{bitmap_bytes, write_bitmap};

pub(super) const MAXIMUM_BYTES: usize = 64 << 20;
pub(super) const MAXIMUM_PASTED_BITMAP_BYTES: usize = 2 * MAXIMUM_BYTES;
const MAXIMUM_SIDE: usize = 32_768;
pub(super) const MAXIMUM_PIXELS: usize = 16 << 20;
const HEADER_BYTES: usize = 40;

fn opened(bytes: &[u8], most: usize) -> Option<Bitmap<'_>> {
    if !(HEADER_BYTES..=MAXIMUM_PASTED_BITMAP_BYTES).contains(&bytes.len()) || most == 0 {
        return None;
    }
    let bitmap = Bitmap::new(bytes, most.min(MAXIMUM_PIXELS))?;
    let fits = bitmap.width > 0 && bitmap.height > 0 && bitmap.width <= MAXIMUM_PIXELS / bitmap.height;
    fits.then_some(bitmap)
}

pub(super) fn readable(bytes: &[u8]) -> bool {
    opened(bytes, MAXIMUM_PIXELS).is_some()
}

pub(super) fn pixels(bytes: &[u8], most: usize) -> Option<(usize, usize, Vec<u8>)> {
    let bitmap = opened(bytes, most)?;
    let mut pixels = vec![0; bitmap.width * bitmap.height * 4];
    bitmap.paint_into(&mut pixels).then_some((bitmap.width, bitmap.height, pixels))
}

pub(super) fn encoded(width: usize, height: usize, premultiplied: &[u8]) -> Option<Vec<u8>> {
    let mut plain = premultiplied.to_vec();
    for pixel in plain.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha != 0 && alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    let mut png = Vec::new();
    let written = PngEncoder::new(&mut png).write_image(&plain, u32::try_from(width).ok()?, u32::try_from(height).ok()?, ExtendedColorType::Rgba8);
    written.ok().map(|()| png)
}

pub(super) fn png(bytes: &[u8], most: usize) -> Option<Vec<u8>> {
    let (width, height, pixels) = pixels(bytes, most)?;
    encoded(width, height, &pixels)
}
