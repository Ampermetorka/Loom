use super::huffman::*;
const NEAR: [usize; 120] = [
    24, 7, 23, 25, 40, 6, 39, 41, 22, 26, 38, 42, 56, 5, 55, 57, 21, 27, 54, 58, 37, 43, 72, 4, 71,
    73, 20, 28, 53, 59, 70, 74, 36, 44, 88, 69, 75, 52, 60, 3, 87, 89, 19, 29, 86, 90, 35, 45, 68,
    76, 85, 91, 51, 61, 104, 2, 103, 105, 18, 30, 102, 106, 34, 46, 84, 92, 67, 77, 101, 107, 50,
    62, 120, 1, 119, 121, 83, 93, 17, 31, 100, 108, 66, 78, 118, 122, 33, 47, 117, 123, 49, 63, 99,
    109, 82, 94, 0, 116, 124, 65, 79, 16, 32, 98, 110, 48, 115, 125, 81, 95, 64, 114, 126, 97, 111,
    80, 113, 127, 96, 112,
];
enum Transform {
    Predict(usize, Vec<u32>),
    Cross(usize, Vec<u32>),
    Green,
    Palette(usize, usize, Vec<u32>),
}
fn add(x: u32, y: u32) -> u32 {
    let a = 0x00ff00ff;
    (x & a).wrapping_add(y & a) & a | (x & !a).wrapping_add(y & !a) & !a
}
fn avg(x: u32, y: u32) -> u32 {
    (x & y) + (((x ^ y) & 0xfefefefe) >> 1)
}
fn each(row: &mut [u32], above: &[u32], mut l: u32, guess: impl Fn(u32, u32, u32, u32) -> u32) {
    for (v, near) in row.iter_mut().zip(above.windows(3)) {
        l = add(*v, guess(l, near[1], near[0], near[2]));
        *v = l
    }
}
fn predict(mode: u32, row: &mut [u32], above: &[u32], left: u32) {
    match mode {
        1 => each(row, above, left, |l, _, _, _| l),
        2 => each(row, above, left, |_, t, _, _| t),
        3 => each(row, above, left, |_, _, _, r| r),
        4 => each(row, above, left, |_, _, c, _| c),
        5 => each(row, above, left, |l, t, _, r| avg(avg(l, r), t)),
        6 => each(row, above, left, |l, _, c, _| avg(l, c)),
        7 => each(row, above, left, |l, t, _, _| avg(l, t)),
        8 => each(row, above, left, |_, t, c, _| avg(c, t)),
        9 => each(row, above, left, |_, t, _, r| avg(t, r)),
        10 => each(row, above, left, |l, t, c, r| avg(avg(l, c), avg(t, r))),
        11 => each(row, above, left, |l, t, c, _| {
            if distance(l, c) <= distance(t, c) {
                t
            } else {
                l
            }
        }),
        12 => each(row, above, left, |l, t, c, _| {
            channels([l, t, c], |l, t, c| l + t - c)
        }),
        13 => each(row, above, left, |l, t, c, _| {
            channels([l, t, c], |l, t, c| {
                let middle = (l + t) / 2;
                middle + (middle - c) / 2
            })
        }),
        _ => each(row, above, left, |_, _, _, _| 0xff000000),
    }
}
fn distance(x: u32, y: u32) -> u32 {
    let (x, y) = (x.to_le_bytes(), y.to_le_bytes());
    let mut sum = 0;
    for i in 0..4 {
        sum += u32::from(x[i].abs_diff(y[i]))
    }
    sum
}
fn channels(colors: [u32; 3], join: impl Fn(i16, i16, i16) -> i16) -> u32 {
    let [l, t, c] = colors.map(u32::to_le_bytes);
    let mut out = [0; 4];
    for i in 0..4 {
        let value = join(i16::from(l[i]), i16::from(t[i]), i16::from(c[i]));
        out[i] = value.clamp(0, 255) as u8
    }
    u32::from_le_bytes(out)
}
fn code(r: &mut Bits<'_>, count: usize, buffer: &mut [usize]) -> Option<Code> {
    let simple = r.bits(1)? != 0;
    buffer[..count.max(256)].fill(0);
    if simple {
        let two = r.bits(1)? != 0;
        let width = if r.bits(1)? == 1 { 8 } else { 1 };
        let first = r.bits(width)?;
        if !two {
            return (first < count).then(|| Code::only(first));
        }
        buffer[first] = 1;
        buffer[r.bits(8)?] = 1
    } else {
        let mut sizes = [0; 19];
        for &i in &[
            17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        ][..4 + r.bits(4)?]
        {
            sizes[i] = r.bits(3)?
        }
        let order = Code::from_lengths(&sizes, false)?;
        let mut left = count;
        if r.bits(1)? != 0 {
            let n = 2 + 2 * r.bits(3)?;
            left = 2 + r.bits(n as u32)?;
            if left > count {
                return None;
            }
        }
        let mut i = 0;
        let mut previous = 8;
        while i < count && left > 0 {
            left -= 1;
            let len = order.read(r)?;
            if len < 16 {
                buffer[i] = len;
                if len != 0 {
                    previous = len
                }
                i += 1;
            } else {
                let times = match len {
                    16 => 3 + r.bits(2)?,
                    17 => 3 + r.bits(3)?,
                    _ => 11 + r.bits(7)?,
                };
                if i + times > count {
                    return None;
                }
                if len == 16 {
                    buffer[i..i + times].fill(previous)
                }
                i += times
            }
        }
    }
    Code::from_lengths(&buffer[..count], false)
}
fn span(s: usize, r: &mut Bits<'_>) -> Option<usize> {
    if s < 4 {
        return Some(s + 1);
    }
    let n = (s - 2) >> 1;
    Some(((2 + (s & 1)) << n) + r.bits(n as u32)? + 1)
}
fn grid(n: usize, b: usize) -> usize {
    n.div_ceil(1 << b)
}
struct Group {
    codes: [Code; 5],
    fixed: Option<u32>,
}
fn image(r: &mut Bits<'_>, w: usize, h: usize, main: bool) -> Option<Vec<u32>> {
    let mut shift = 0;
    let mut cache = Vec::new();
    if r.bits(1)? != 0 {
        let bits = r.bits(4)?;
        if !(1..=11).contains(&bits) {
            return None;
        }
        shift = 32 - bits;
        cache.resize(1 << bits, 0)
    }
    let mut size = 0;
    let mut tiles = Vec::new();
    if main && r.bits(1)? == 1 {
        size = r.bits(3)? + 2;
        tiles = image(r, grid(w, size), grid(h, size), false)?;
        for v in &mut tiles {
            *v = (*v >> 8) & 65535
        }
    }
    let count = 1 + tiles.iter().copied().max().unwrap_or(0) as usize;
    let mut lookup = vec![usize::MAX; count];
    if tiles.is_empty() {
        lookup[0] = 0
    }
    for &v in &tiles {
        lookup[v as usize] = 0
    }
    let mut groups = Vec::new();
    let mut room = 1usize << 24;
    let mut scratch = vec![0; 280 + cache.len()];
    for index in &mut lookup {
        let mut read = |n| code(r, n, &mut scratch);
        let codes = [
            read(280 + cache.len())?,
            read(256)?,
            read(256)?,
            read(256)?,
            read(40)?,
        ];
        if *index == usize::MAX {
            continue;
        }
        for c in &codes {
            room = room.checked_sub(c.entries())?
        }
        let fixed = match (codes[1].single(), codes[2].single(), codes[3].single()) {
            (Some(a), Some(b), Some(c)) => Some((c << 24 | a << 16 | b) as u32),
            _ => None,
        };
        *index = groups.len();
        groups.push(Group { codes, fixed })
    }
    let count = w.checked_mul(h)?;
    let mut out = vec![0; count];
    let cols = grid(w, size);
    let tile = 1usize << size;
    let mut pos = 0;
    while pos < count {
        let (id, end) = if tiles.is_empty() {
            (0, count)
        } else {
            let (x, y) = (pos % w, pos / w);
            let id = tiles[(y >> size) * cols + (x >> size)] as usize;
            (lookup[id], pos + (tile - (x & (tile - 1))).min(w - x))
        };
        let group = &groups[id];
        let [g, a, b, c, d] = &group.codes;
        while pos < end {
            let start = pos;
            let symbol = g.read(r)?;
            if symbol < 256 {
                let color = if let Some(fixed) = group.fixed {
                    fixed
                } else {
                    (a.read(r)? << 16 | b.read(r)? | c.read(r)? << 24) as u32
                };
                out[pos] = color | ((symbol as u32) << 8);
                pos += 1
            } else if symbol < 280 {
                let len = span(symbol - 256, r)?;
                let distance = span(d.read(r)?, r)?;
                let distance = if distance <= 120 {
                    let near = NEAR[distance - 1];
                    ((near >> 4) * w + 8).saturating_sub(near & 15).max(1)
                } else {
                    distance - 120
                };
                if distance > pos || len > count - pos {
                    return None;
                }
                if distance >= len {
                    out.copy_within(pos - distance..pos - distance + len, pos)
                } else {
                    for i in pos..pos + len {
                        out[i] = out[i - distance]
                    }
                }
                pos += len
            } else {
                out[pos] = *cache.get(symbol - 280)?;
                pos += 1
            }
            if !cache.is_empty() {
                for &color in &out[start..pos] {
                    cache[(color.wrapping_mul(0x1e35a7bd) >> shift) as usize] = color
                }
            }
        }
    }
    Some(out)
}
pub(super) fn pixels(r: &mut Bits<'_>, mut w: usize, h: usize) -> Option<Vec<u32>> {
    let mut transforms = Vec::new();
    let mut seen = [false; 4];
    while r.bits(1)? == 1 {
        let kind = r.bits(2)?;
        if std::mem::replace(&mut seen[kind], true) {
            return None;
        }
        transforms.push(match kind {
            0 | 1 => {
                let b = r.bits(3)? + 2;
                let tile = image(r, grid(w, b), grid(h, b), false)?;
                if kind == 0 {
                    Transform::Predict(b, tile)
                } else {
                    Transform::Cross(b, tile)
                }
            }
            2 => Transform::Green,
            _ => {
                let count = 1 + r.bits(8)?;
                let b = match count {
                    1..=2 => 3,
                    3..=4 => 2,
                    5..=16 => 1,
                    _ => 0,
                };
                let mut palette = image(r, count, 1, false)?;
                for i in 1..count {
                    palette[i] = add(palette[i], palette[i - 1])
                }
                palette.resize(1 << (8 >> b), 0);
                let orig = w;
                w = grid(w, b);
                Transform::Palette(orig, b, palette)
            }
        })
    }
    let mut v = image(r, w, h, true)?;
    for t in transforms.into_iter().rev() {
        match t {
            Transform::Green => {
                for p in &mut v {
                    let g = *p >> 8 & 255;
                    *p = add(*p, (g << 16) | g)
                }
            }
            Transform::Palette(width, b, colors) => {
                if b == 0 {
                    for p in &mut v {
                        *p = colors[(*p as usize >> 8) & 255]
                    }
                } else {
                    let step = 8 >> b;
                    let mut pixels = vec![0; width * h];
                    for (row, packed) in pixels.chunks_exact_mut(width).zip(v.chunks_exact(w)) {
                        for (run, &packed) in row.chunks_mut(1 << b).zip(packed) {
                            let mut indices = packed as usize >> 8 & 255;
                            for p in run {
                                *p = colors[indices & ((1 << step) - 1)];
                                indices >>= step
                            }
                        }
                    }
                    v = pixels;
                }
                w = width;
            }
            Transform::Cross(b, tiles) => {
                let cols = grid(w, b);
                let share = |a: u32, c: u32| ((a as i8 as i32) * (c as i8 as i32) >> 5) as u32;
                for (y, row) in v.chunks_exact_mut(w).enumerate() {
                    let factors = &tiles[(y >> b) * cols..];
                    for (run, &factor) in row.chunks_mut(1 << b).zip(factors) {
                        for p in run {
                            let green = *p >> 8;
                            let red = (*p >> 16).wrapping_add(share(factor, green)) & 255;
                            let blue = p
                                .wrapping_add(share(factor >> 8, green))
                                .wrapping_add(share(factor >> 16, red))
                                & 255;
                            *p = *p & 0xff00ff00 | red << 16 | blue
                        }
                    }
                }
            }
            Transform::Predict(b, modes) => {
                let cols = grid(w, b);
                v[0] = add(v[0], 0xff000000);
                for i in 1..w {
                    v[i] = add(v[i], v[i - 1])
                }
                for y in 1..h {
                    let start = y * w;
                    v[start] = add(v[start], v[start - w]);
                    let (above, row) = v.split_at_mut(start + 1);
                    let above = &above[start - w..];
                    let mut left = above[w];
                    let row = &mut row[..w - 1];
                    for (i, mode) in modes[(y >> b) * cols..][..cols].iter().enumerate() {
                        let from = (i << b).max(1);
                        let to = ((i + 1) << b).min(w);
                        if from >= to {
                            continue;
                        }
                        let run = &mut row[from - 1..to - 1];
                        predict(mode >> 8 & 15, run, &above[from - 1..], left);
                        left = run[run.len() - 1]
                    }
                }
            }
        }
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(mode: u32, l: u32, t: u32, c: u32, r: u32) -> u32 {
        let bytes = |v: u32| v.to_le_bytes().map(i32::from);
        let each = |join: &dyn Fn([i32; 4]) -> i32| {
            let [l, t, c, r] = [l, t, c, r].map(bytes);
            u32::from_le_bytes(std::array::from_fn(|i| {
                join([l[i], t[i], c[i], r[i]]).clamp(0, 255) as u8
            }))
        };
        let far = |v: u32| {
            let (v, c) = (bytes(v), bytes(c));
            (0..4).map(|i| (v[i] - c[i]).abs()).sum::<i32>()
        };
        match mode {
            1 => l,
            2 => t,
            3 => r,
            4 => c,
            5 => each(&|[l, t, _, r]| ((l + r) / 2 + t) / 2),
            6 => each(&|[l, _, c, _]| (l + c) / 2),
            7 => each(&|[l, t, _, _]| (l + t) / 2),
            8 => each(&|[_, t, c, _]| (c + t) / 2),
            9 => each(&|[_, t, _, r]| (t + r) / 2),
            10 => each(&|[l, t, c, r]| ((l + c) / 2 + (t + r) / 2) / 2),
            11 => {
                if far(l) <= far(t) {
                    t
                } else {
                    l
                }
            }
            12 => each(&|[l, t, c, _]| l + t - c),
            13 => each(&|[l, t, c, _]| (l + t) / 2 + ((l + t) / 2 - c) / 2),
            _ => 0xff000000,
        }
    }

    #[test]
    fn runs_of_guesses_match_single_pixels() {
        let mut state = 9u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let v = (state >> 16) as u32;
            match state >> 62 {
                0 => v & 0x01010101 | 0xfefefefe,
                1 => v & 0x03030303,
                _ => v,
            }
        };
        for mode in 0..16 {
            for length in [1, 2, 3, 8, 33] {
                for _ in 0..200 {
                    let above: Vec<u32> = (0..length + 2).map(|_| random()).collect();
                    let mut row: Vec<u32> = (0..length).map(|_| random()).collect();
                    let first = random();
                    let mut left = first;
                    let mut expected = Vec::new();
                    for (x, &v) in row.iter().enumerate() {
                        let guess = single(mode, left, above[x + 1], above[x], above[x + 2]);
                        let (v, guess) = (v.to_le_bytes(), guess.to_le_bytes());
                        left = u32::from_le_bytes(std::array::from_fn(|i| {
                            v[i].wrapping_add(guess[i])
                        }));
                        expected.push(left)
                    }
                    predict(mode, &mut row, &above, first);
                    assert_eq!(row, expected, "{mode}")
                }
            }
        }
    }
}
