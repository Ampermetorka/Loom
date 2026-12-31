use crate::{
    adler32, crc32,
    deflate::{BLOCK, deflate},
};

fn chunk(output: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) -> Option<()> {
    output.extend(u32::try_from(bytes.len()).ok()?.to_be_bytes());
    let start = output.len();
    output.extend(kind);
    output.extend(bytes);
    output.extend(crc32(&output[start..]).to_be_bytes());
    Some(())
}

pub fn encode(width: u32, height: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    let stride = (width as usize).checked_mul(4)?;
    if stride.checked_mul(height as usize)? != bgra.len() {
        return None;
    }
    encode_rows(width, height, stride, bgra, false)
}

pub fn encode_rows(
    width: u32,
    height: u32,
    stride: usize,
    pixels: &[u8],
    rgba: bool,
) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return None;
    }
    let width_bytes = (width as usize).checked_mul(4)?;
    let stride = if rgba { width_bytes } else { stride };
    let required = stride
        .checked_mul(height as usize - 1)?
        .checked_add(width_bytes)?;
    if stride < width_bytes || pixels.len() < required || (rgba && pixels.len() != required) {
        return None;
    }
    let raw_size = width_bytes.checked_add(1)?.checked_mul(height as usize)?;
    let mut raw = Vec::new();
    raw.try_reserve_exact(raw_size).ok()?;
    for row in pixels[..required].chunks(stride) {
        raw.push(0);
        if rgba {
            raw.extend_from_slice(row);
            continue;
        }
        for &[b, g, r, a] in row[..width_bytes].as_chunks::<4>().0 {
            let divisor = u32::from(a).max(1);
            let straight =
                |value| ((u32::from(value) * 255 + divisor / 2) / divisor).min(255) as u8;
            raw.extend([straight(r), straight(g), straight(b), a]);
        }
    }

    let blocks = raw.len().div_ceil(BLOCK);
    let size = raw
        .len()
        .checked_add(blocks.checked_mul(5)?)?
        .checked_add(6)?;
    let mut header = [0; 13];
    header[..4].copy_from_slice(&width.to_be_bytes());
    header[4..8].copy_from_slice(&height.to_be_bytes());
    header[8..].copy_from_slice(&[8, 6, 0, 0, 0]);
    let mut output = Vec::new();
    output.try_reserve_exact(size.checked_add(57)?).ok()?;
    output.extend(b"\x89PNG\r\n\x1a\n");
    chunk(&mut output, b"IHDR", &header)?;
    output.extend([0; 4]);
    let start = output.len();
    output.extend(b"IDAT");
    output.extend([0x78, 0x01]);
    deflate(&raw, &mut output);
    output.extend(adler32(&raw).to_be_bytes());
    let size = u32::try_from(output.len() - start - 4).ok()?;
    output[start - 4..start].copy_from_slice(&size.to_be_bytes());
    output.extend(crc32(&output[start..]).to_be_bytes());
    chunk(&mut output, b"IEND", &[])?;
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_accept_padded_rows_and_straight_rgba_stays_straight() {
        let padded = [8, 64, 72, 128, 1, 2, 3, 4, 128, 9, 0, 255];
        let rgba = [143, 128, 16, 128, 0, 9, 128, 255];
        let tight = [8, 64, 72, 128, 128, 9, 0, 255];
        let png = encode(1, 2, &tight).unwrap();
        assert_eq!(encode_rows(1, 2, 8, &padded, false).unwrap(), png);
        assert_eq!(encode_rows(1, 2, 0, &rgba, true).unwrap(), png);
        assert!(encode_rows(1, 2, 8, &padded[..11], false).is_none());
        assert!(encode_rows(1, 2, 3, &padded, false).is_none());
        assert!(encode_rows(1, 2, usize::MAX, &padded, false).is_none());
        assert!(encode_rows(1, 2, 0, &padded, true).is_none());
        assert!(encode(1, 2, &padded).is_none());
    }

    #[test]
    fn a_page_takes_a_small_part_of_its_pixels() {
        let ink = |x: u32, y: u32| {
            if y % 40 == 39 || (x * y).is_multiple_of(97) && x < 200 {
                32
            } else {
                240
            }
        };
        let rows =
            (0..700).map(|y| (0..400).flat_map(move |x| [ink(x, y), ink(x, y), ink(x, y), 255]));
        let png = encode(400, 700, &rows.clone().flatten().collect::<Vec<_>>()).unwrap();
        assert!(png.len() < 60_000, "{}", png.len());
        let raw = crate::inflate_zlib(&png[41..png.len() - 16], 700 * 1601).unwrap();
        assert!(
            raw.into_iter()
                .eq(rows.flat_map(|row| [0].into_iter().chain(row)))
        );
    }
}
