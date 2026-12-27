use super::Options;

#[derive(PartialEq)]
pub(super) struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}
struct Share {
    first: usize,
    weights: Vec<f32>,
}
fn shares(source: usize, target: usize) -> Vec<Share> {
    let step = source as f64 / target as f64;
    let share = |index: usize| {
        let start = index as f64 * step;
        let end = ((index + 1) as f64 * step).min(source as f64);
        let first = start as usize;
        let last = (end.ceil() as usize).min(source).max(first + 1);
        let weight = |i: usize| {
            let span = end.min((i + 1) as f64) - start.max(i as f64);
            (span / step) as f32
        };
        let weights = (first..last).map(weight).collect();
        Share { first, weights }
    };
    (0..target).map(share).collect()
}
fn rounded(v: f32) -> u8 {
    let near = v + 8_388_608.0;
    let rest = v - (near - 8_388_608.0);
    (near.to_bits() + u32::from(rest == 0.5)) as u8
}
const EVEN: u32 = 0x00ff_00ff;
fn gather<const N: usize>(sums: &mut [[u32; 2]], line: &[[u8; 4]]) {
    for (sum, pixels) in sums.iter_mut().zip(line.as_chunks::<N>().0) {
        for &pixel in pixels {
            let v = u32::from_le_bytes(pixel);
            sum[0] += v & EVEN;
            sum[1] += v >> 8 & EVEN
        }
    }
}
impl Image {
    fn render(w: usize, h: usize, max: usize, mut draw: impl FnMut(usize, &mut [u8])) -> Self {
        if w.max(h) <= max {
            let mut pixels = vec![0; w * h * 4];
            for (y, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
                draw(y, row)
            }
            return Image {
                width: w,
                height: h,
                pixels,
            };
        }
        let scale = max as f64 / w.max(h) as f64;
        let [width, height] = [w, h].map(|n| ((n as f64 * scale).round() as usize).max(1));
        let mut raw = vec![0; w * 4];
        let mut pixels = vec![0; width * height * 4];
        let lines = pixels.chunks_exact_mut(width * 4).enumerate();
        if let Some((across, down)) = whole_steps(w, width).zip(whole_steps(h, height)) {
            let gather = match across {
                1 => gather::<1>,
                2 => gather::<2>,
                4 => gather::<4>,
                8 => gather::<8>,
                _ => gather::<16>,
            };
            let shift = (across * down).ilog2();
            let half = EVEN / 255 << shift >> 1;
            let mut sums = vec![[0; 2]; width];
            for (y, line) in lines {
                sums.fill([0; 2]);
                for row in y * down..(y + 1) * down {
                    draw(row, &mut raw);
                    gather(&mut sums, raw.as_chunks().0)
                }
                for (pixel, sum) in line.as_chunks_mut::<4>().0.iter_mut().zip(&sums) {
                    let [even, odd] = sum.map(|v| (v + half) >> shift & EVEN);
                    *pixel = (even | odd << 8).to_le_bytes()
                }
            }
            return Image {
                width,
                height,
                pixels,
            };
        }
        let (cols, rows) = (shares(w, width), shares(h, height));
        let mut prev = None;
        let mut source = vec![[0f32; 4]; w];
        let mut narrow = vec![[0f32; 4]; width];
        let mut total = vec![[0f32; 4]; width];
        for ((_, line), share) in lines.zip(&rows) {
            total.fill([0.; 4]);
            for (row, weight) in (share.first..).zip(&share.weights) {
                if prev != Some(row) {
                    draw(row, &mut raw);
                    prev = Some(row);
                    for (v, &byte) in source.as_flattened_mut().iter_mut().zip(&raw) {
                        *v = f32::from(byte)
                    }
                    for (pixel, share) in narrow.iter_mut().zip(&cols) {
                        let mut sum = [0f32; 4];
                        for (rgba, portion) in source[share.first..].iter().zip(&share.weights) {
                            for (v, n) in sum.iter_mut().zip(rgba) {
                                *v += n * portion
                            }
                        }
                        *pixel = sum
                    }
                }
                let narrow = narrow.as_flattened();
                for (v, n) in total.as_flattened_mut().iter_mut().zip(narrow) {
                    *v += n * weight
                }
            }
            for (byte, &v) in line.iter_mut().zip(total.as_flattened()) {
                *byte = rounded(v)
            }
        }
        Image {
            width,
            height,
            pixels,
        }
    }
}
fn whole_steps(source: usize, target: usize) -> Option<usize> {
    let steps = source / target;
    (steps * target == source && steps <= 16 && steps.is_power_of_two()).then_some(steps)
}
pub(super) fn decode(data: &[u8], options: Options, alpha: bool) -> Option<Image> {
    if options.limits.texture_dimension == 0 {
        return None;
    }
    if data.starts_with(&[255, 216, 255]) {
        return jpeg::decode(data, options);
    }
    if data.starts_with(b"RIFF") {
        return webp::decode(data, options, alpha);
    }
    if data.starts_with(ktx::MAGIC) {
        return ktx::decode(data, options, alpha);
    }
    if data.starts_with(b"DDS ") {
        return dds::decode(data, options, alpha);
    }
    png(data, options, alpha)
}
fn number(data: &[u8]) -> Option<usize> {
    Some(u32::from_be_bytes(*data.first_chunk()?) as usize)
}
fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let turn = i16::from(corner) * 3 - i16::from(left) - i16::from(up);
    let (low, high) = (left.min(up), left.max(up));
    let near = if i16::from(high) <= turn { low } else { corner };
    if turn <= i16::from(low) { high } else { near }
}
fn undo<const N: usize, const LANES: usize>(
    row: &mut [u8],
    above: &[u8],
    guess: impl Fn(u8, u8, u8) -> u8,
) {
    let (mut left, mut corner) = ([0; LANES], [0; LANES]);
    let pixels = row.as_chunks_mut::<N>().0.iter_mut();
    for (pixel, up) in pixels.zip(above.as_chunks::<N>().0) {
        let (mut value, mut top) = ([0; LANES], [0; LANES]);
        value[..N].copy_from_slice(pixel);
        top[..N].copy_from_slice(up);
        for i in 0..LANES {
            left[i] = value[i].wrapping_add(guess(left[i], top[i], corner[i]))
        }
        pixel.copy_from_slice(&left[..N]);
        corner = top
    }
}
fn unfilter_row<const N: usize, const LANES: usize>(mode: u8, row: &mut [u8], above: &[u8]) {
    let middle = |l: u8, u: u8| ((u16::from(l) + u16::from(u)) / 2) as u8;
    match mode {
        1 => undo::<N, LANES>(row, above, |l, _, _| l),
        2 => {
            for (v, up) in row.iter_mut().zip(above) {
                *v = v.wrapping_add(*up)
            }
        }
        3 => undo::<N, LANES>(row, above, |l, u, _| middle(l, u)),
        4 => undo::<N, LANES>(row, above, paeth),
        _ => {}
    }
}
fn unfilter(raw: &mut [u8], stride: usize, step: usize) -> Option<()> {
    let row_of = match step {
        1 => unfilter_row::<1, 1>,
        2 => unfilter_row::<2, 2>,
        3 => unfilter_row::<3, 4>,
        4 => unfilter_row::<4, 4>,
        6 => unfilter_row::<6, 8>,
        _ => unfilter_row::<8, 8>,
    };
    let first = vec![0; stride - 1];
    let mut above = &first[..];
    for row in raw.chunks_exact_mut(stride) {
        let (&mut mode, row) = row.split_first_mut()?;
        if mode > 4 {
            return None;
        }
        row_of(mode, row, above);
        above = row;
    }
    Some(())
}
fn multiplied(rgba: [u8; 4]) -> [u8; 4] {
    let v = u32::from_le_bytes(rgba);
    let alpha = v >> 24;
    let share = |v: u32| {
        let v = v * alpha + EVEN / 255 * 127;
        (v + EVEN / 255 + (v >> 8 & EVEN)) >> 8 & EVEN
    };
    (share(v & EVEN) | share(v >> 8 & 255) << 8 | alpha << 24).to_le_bytes()
}
fn png(data: &[u8], options: Options, alpha: bool) -> Option<Image> {
    let mut chunks = data.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")?;
    let width = number(chunks)?;
    let height = number(chunks.get(4..)?)?;
    if !(1..=16384).contains(&width)
        || !(1..=16384).contains(&height)
        || width * height > options.source_pixels
    {
        return None;
    }
    let &[depth, kind, 0, 0, interlace @ 0..=1] = chunks.get(8..13)? else {
        return None;
    };
    let channels = match (kind, depth) {
        (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1,
        (2, 8 | 16) => 3,
        (4, 8 | 16) => 2,
        (6, 8 | 16) => 4,
        _ => return None,
    };
    let depth = depth as usize;
    let bits = depth * channels;
    let mut palette = &[][..];
    let mut clear = &[][..];
    let mut packed = Vec::new();
    let mut first = true;
    chunks = &data[8..];
    loop {
        let len = number(chunks)?;
        let (chunk, next) = chunks.get(4..)?.split_at_checked(len.checked_add(4)?)?;
        let crc = number(next)?;
        chunks = next.get(4..)?;
        let (tag, body) = chunk.split_first_chunk::<4>()?;
        let optional = tag[0] & 32 != 0;
        if loom_wire_bytes::crc32(chunk) as usize != crc {
            if optional {
                continue;
            }
            return None;
        }
        match tag {
            b"IHDR" if first => {}
            b"PLTE" => {
                if len == 0 || len > 768 || len % 3 != 0 || !palette.is_empty() {
                    return None;
                }
                palette = body
            }
            b"tRNS" => clear = body,
            b"IDAT" => packed.extend_from_slice(body),
            b"IEND" => break,
            _ if optional => {}
            _ => return None,
        }
        first = false
    }
    if kind == 3 && palette.is_empty() {
        return None;
    }
    let pattern: &[(usize, usize, usize, usize)] = if interlace == 1 {
        &[
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ]
    } else {
        &[(0, 0, 1, 1)]
    };
    let mut size = 0usize;
    let mut passes = Vec::with_capacity(pattern.len());
    for &(x, y, dx, dy) in pattern {
        if width <= x || height <= y {
            continue;
        }
        let columns = (width - x).div_ceil(dx);
        let rows = (height - y).div_ceil(dy);
        let stride = (columns * bits).div_ceil(8) + 1;
        let end = size.checked_add(rows.checked_mul(stride)?)?;
        passes.push((x, y, dx, dy, columns, stride, size, end));
        size = end;
    }
    let mut raw = loom_wire_bytes::inflate_zlib(&packed, size)?;
    drop(packed);
    for &(_, _, _, _, _, stride, start, end) in &passes {
        unfilter(&mut raw[start..end], stride, (bits / 8).max(1))?
    }
    let max = (1u32 << depth) - 1;
    let scale = |n: u16| ((u32::from(n) * 255 + max / 2) / max) as u8;
    let rgba = |r: u8, g: u8, b: u8, a: u8| {
        if !alpha || a == 255 {
            return [r, g, b, 255];
        }
        multiplied([r, g, b, a])
    };
    let indexed = |i: usize| {
        if let Some(&[r, g, b]) = palette.get(i * 3..i * 3 + 3) {
            rgba(r, g, b, clear.get(i).copied().unwrap_or(255))
        } else {
            [0, 0, 0, 255]
        }
    };
    let mut table = [[0u8; 4]; 256];
    let tabled = kind == 3 || kind == 0 && depth <= 8;
    if tabled {
        for (i, entry) in table[..=max as usize].iter_mut().enumerate() {
            *entry = if kind == 3 {
                indexed(i)
            } else {
                let gray = scale(i as u16);
                let hidden = clear == (i as u16).to_be_bytes();
                rgba(gray, gray, gray, if hidden { 0 } else { 255 })
            }
        }
    }
    Some(Image::render(
        width,
        height,
        options.limits.texture_dimension,
        |row, out| {
            for &(x, y, dx, dy, cols, stride, start, _) in &passes {
                if row < y || (row - y) % dy != 0 {
                    continue;
                }
                let from = start + ((row - y) / dy) * stride + 1;
                let data = &raw[from..from + stride - 1];
                let pixels = out.as_chunks_mut::<4>().0;
                if depth == 8 && dx == 1 && (kind == 6 || kind == 2 && clear.is_empty()) {
                    if kind == 2 {
                        for (pixel, &[r, g, b]) in pixels.iter_mut().zip(data.as_chunks::<3>().0) {
                            *pixel = [r, g, b, 255];
                        }
                    } else if alpha {
                        for (pixel, &rgba) in pixels.iter_mut().zip(data.as_chunks().0) {
                            *pixel = multiplied(rgba)
                        }
                    } else {
                        for (pixel, &[r, g, b, _]) in pixels.iter_mut().zip(data.as_chunks::<4>().0)
                        {
                            *pixel = [r, g, b, 255];
                        }
                    }
                    continue;
                }
                if depth == 8 && dx == 1 && tabled {
                    for (pixel, &v) in pixels.iter_mut().zip(data) {
                        *pixel = table[v as usize]
                    }
                    continue;
                }
                let sample = |n: usize| -> u16 {
                    match depth {
                        8 => data[n] as u16,
                        16 => u16::from_be_bytes([data[n * 2], data[n * 2 + 1]]),
                        _ => {
                            ((data[n * depth / 8] >> (8 - depth - n * depth % 8)) & (max as u8))
                                as u16
                        }
                    }
                };
                for i in 0..cols {
                    let first = i * channels;
                    let a = sample(first);
                    if tabled {
                        pixels[x + i * dx] = table[a as usize];
                        continue;
                    }
                    pixels[x + i * dx] = match kind {
                        0 | 4 => {
                            let gray = scale(a);
                            let opacity = if kind == 4 {
                                scale(sample(first + 1))
                            } else if clear == a.to_be_bytes() {
                                0
                            } else {
                                255
                            };
                            rgba(gray, gray, gray, opacity)
                        }
                        _ => {
                            let b = sample(first + 1);
                            let c = sample(first + 2);
                            let opacity = if kind == 6 {
                                scale(sample(first + 3))
                            } else if clear == [a, b, c].map(u16::to_be_bytes).as_flattened() {
                                0
                            } else {
                                255
                            };
                            rgba(scale(a), scale(b), scale(c), opacity)
                        }
                    };
                }
            }
        },
    ))
}

mod dds;
mod etc;
mod huffman;
mod jpeg;
mod ktx;
mod lossless;
mod vp8;
mod webp;
type Block = [[u8; 4]; 16];
fn word(src: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(*src.get(i..)?.first_chunk()?) as usize)
}
fn blocks(
    w: usize,
    h: usize,
    max: usize,
    alpha: bool,
    swap: bool,
    mut next: impl FnMut() -> Option<Block>,
) -> Option<Image> {
    let mut strip = vec![[[0; 4]; 16]; w.div_ceil(4)];
    let mut drawn = None;
    let mut intact = true;
    let image = Image::render(w, h, max, |y, row| {
        if !intact {
            return;
        }
        if drawn != Some(y / 4) {
            for block in &mut strip {
                let Some(b) = next() else {
                    intact = false;
                    return;
                };
                *block = b;
            }
            drawn = Some(y / 4);
        }
        for (block, pixels) in strip.iter().zip(row.as_chunks_mut::<4>().0.chunks_mut(4)) {
            for (dst, &[r, g, b, a]) in pixels.iter_mut().zip(&block[(y % 4) * 4..]) {
                *dst = if swap {
                    [r, a, 0, 255]
                } else if alpha {
                    let mix = |n: u8| ((u16::from(n) * u16::from(a) + 127) / 255) as u8;
                    [mix(r), mix(g), mix(b), a]
                } else {
                    [r, g, b, 255]
                }
            }
        }
    });
    intact.then_some(image)
}

#[cfg(test)]
mod dds_tests;
#[cfg(test)]
mod ktx_tests;
#[cfg(test)]
mod png_tests;
#[cfg(test)]
mod webp_tests;
