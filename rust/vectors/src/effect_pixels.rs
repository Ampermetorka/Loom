use crate::geometry::Transform;
use crate::number::least;
use crate::vector_effect::{MAX_DEVIATION, VectorEffect, VectorShadow};

const LANES: usize = 16;
type Block = [f32; LANES];

const MAX_SIDE: usize = 1 << 14;
const ROWS: usize = LANES / 4;

pub fn apply(
    source: &[u8],
    out: &mut [u8],
    [width, height]: [usize; 2],
    effect: &VectorEffect,
    place: &Transform,
) -> bool {
    let is_side = |side: usize| (1..=MAX_SIDE).contains(&side);
    if !is_side(width) || !is_side(height) || [source.len(), out.len()] != [width * height * 4; 2] {
        return false;
    }
    let scale = VectorEffect::scale(place);
    if scale <= 0.0 {
        out.copy_from_slice(source);
        return true;
    }
    let shadows = effect.shadows.iter().filter(|shadow| shadow.color & 0xff != 0);
    let has_shadows = shadows.clone().next().is_some();
    let blurs = effect.blur > 0.0;
    if !has_shadows && (!effect.draws_source || !blurs) {
        if effect.draws_source {
            for (dest, pixel) in out.as_chunks_mut::<4>().0.iter_mut().zip(source.as_chunks::<4>().0) {
                *dest = pixel.map(|value| value.min(pixel[3]));
            }
        } else {
            out.fill(0);
        }
        return true;
    }
    let alpha: Vec<u8> =
        if !has_shadows { Vec::new() } else { source.as_chunks::<4>().0.iter().map(|pixel| pixel[3]).collect() };
    let shades = |is_inner: bool| {
        let shadows = shadows.clone().filter(move |shadow| shadow.is_inner == is_inner);
        shadows.map(|shadow| Shade::new(shadow, &alpha, width, height, place, scale)).collect()
    };
    let mut layers = Layers {
        width,
        row: 0,
        alpha: &alpha,
        outer: shades(false),
        inner: shades(true),
        draws_source: effect.draws_source,
        moved: vec![[0.0; LANES]; width.div_ceil(LANES) * ROWS],
    };
    let is_linear = effect.is_linear && blurs;
    let mut blur = Blur::<4>::new(width, height, if blurs { effect.blur * scale } else { 0.0 });
    let mut rows = vec![[0.0; LANES]; blur.stride * ROWS];
    let mut known = vec![(0, 0.0); if is_linear { 1 << KNOWN_BITS } else { 0 }];
    for out in out.chunks_mut(width * 4 * ROWS) {
        let rows = &mut rows[..blur.stride * (out.len() / (width * 4))];
        blur.next(rows, &mut |rows| {
            layers.next(source, rows);
            if is_linear {
                decode_rows(rows, &mut known);
            }
        });
        for (row, bytes) in rows.chunks_exact(blur.stride).zip(out.chunks_exact_mut(width * 4)) {
            store(row, bytes, is_linear);
        }
    }
    true
}

fn store(row: &[Block], bytes: &mut [u8], is_linear: bool) {
    let to_bytes = |block: &Block| {
        if (0..LANES).step_by(4).all(|lane| block[lane | 3] < 1.0 / 512.0) {
            return [0; LANES];
        }
        if !is_linear {
            return round(&levels(block)).0;
        }
        let (mut bytes, is_near_border) = round(&levels(&encode_near(block)));
        if is_near_border != [false; LANES] {
            for lane in (0..LANES).filter(|lane| is_near_border[*lane] && lane % 4 < 3 && block[lane | 3] > 0.0) {
                let mut exact = *block;
                exact[lane] = encode(least(1.0, block[lane] / block[lane | 3])) * block[lane | 3];
                bytes[lane] = round(&levels(&exact)).0[lane];
            }
        }
        bytes
    };
    let (blocks, rest) = bytes.as_chunks_mut::<LANES>();
    for (bytes, block) in blocks.iter_mut().zip(row) {
        *bytes = to_bytes(block);
    }
    if let Some(block) = row.get(blocks.len()) {
        rest.copy_from_slice(&to_bytes(block)[..rest.len()]);
    }
}

fn levels(block: &Block) -> Block {
    let top: Block = std::array::from_fn(|lane| block[lane | 3].clamp(0.0, 1.0));
    std::array::from_fn(|lane| block[lane].max(0.0).min(top[lane]) * 255.0)
}

fn round(levels: &Block) -> ([u8; LANES], [bool; LANES]) {
    const WHOLE: f32 = 8_388_608.0;
    const MARGIN: f32 = 1.0 / 1024.0;
    let (mut bytes, mut is_near_border) = ([0; LANES], [false; LANES]);
    for lane in 0..LANES {
        let sum = levels[lane] + WHOLE;
        let part = levels[lane] - (sum - WHOLE);
        bytes[lane] = (sum.to_bits() as u8).wrapping_add(u8::from(part == 0.5));
        is_near_border[lane] = part.abs() > 0.5 - MARGIN;
    }
    (bytes, is_near_border)
}

fn decode(value: f32) -> f32 {
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn encode(value: f32) -> f32 {
    if value <= 0.003_130_8 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 }
}

fn encode_near(block: &Block) -> Block {
    let alpha: Block = std::array::from_fn(|lane| block[lane | 3]);
    let mut out = [0.0; LANES];
    for lane in 0..LANES {
        let value = least(1.0, block[lane] / alpha[lane]);
        let mut root = f32::from_bits(0x54a2_fa8c_u32.wrapping_sub(value.to_bits() / 3));
        for _ in 0..3 {
            root *= (4.0 - value * root * root * root) * (1.0 / 3.0);
        }
        let curved = 1.055 * (value * value * root).sqrt().sqrt() - 0.055;
        out[lane] = if value <= 0.003_130_8 { value * 12.92 } else { curved } * alpha[lane];
    }
    std::array::from_fn(|lane| if lane % 4 == 3 { block[lane] } else { out[lane] })
}

const KNOWN_BITS: u32 = 10;

fn decode_rows(rows: &mut [Block], known: &mut [(u32, f32)]) {
    for [colors @ .., alpha] in rows.as_flattened_mut().as_chunks_mut::<4>().0 {
        if *alpha > 0.0 {
            for color in colors {
                let value = least(1.0, *color / *alpha);
                let place = &mut known[(value.to_bits().wrapping_mul(0x9e37_79b1) >> (32 - KNOWN_BITS)) as usize];
                if place.0 != value.to_bits() {
                    *place = (value.to_bits(), decode(value));
                }
                *color = place.1 * *alpha;
            }
        }
    }
}

struct Layers<'a> {
    width: usize,
    row: usize,
    alpha: &'a [u8],
    outer: Vec<Shade<'a>>,
    inner: Vec<Shade<'a>>,
    draws_source: bool,
    moved: Vec<Block>,
}

impl Layers<'_> {
    fn next(&mut self, bgra: &[u8], rows: &mut [Block]) {
        let (width, stride) = (self.width, (self.width * 4).div_ceil(LANES));
        let count = rows.len() / stride;
        let moved = &mut self.moved[..width.div_ceil(LANES) * count];
        let base = &self.alpha[(self.row * width).min(self.alpha.len())..];
        rows.fill([0.0; LANES]);
        for shade in &mut self.outer {
            shade.lay(rows, moved, base, |shown, _| shown, |shown, base| shown * (1.0 - base));
        }
        if self.draws_source {
            let source = bgra[self.row * width * 4..].chunks_exact(width * 4);
            for (row, source) in rows.chunks_exact_mut(stride).zip(source) {
                for (pixel, source) in
                    row.as_flattened_mut().as_chunks_mut::<4>().0.iter_mut().zip(source.as_chunks::<4>().0)
                {
                    let source = source.map(|byte| f32::from(byte) / 255.0);
                    let rest = 1.0 - source[3];
                    for channel in 0..4 {
                        pixel[channel] = source[channel] + pixel[channel] * rest;
                    }
                }
            }
        }
        for shade in &mut self.inner {
            let cover = |moved: f32, base: f32| if base - moved > 0.0 { base - moved } else { 0.0 };
            shade.lay(rows, moved, base, cover, cover);
        }
        self.row += count;
    }
}

struct Shade<'a> {
    ink: [f32; 4],
    is_solid: bool,
    is_cut_out: bool,
    blur: Blur<1>,
    plane: Plane<'a>,
}

impl<'a> Shade<'a> {
    fn new(shadow: &VectorShadow, alpha: &'a [u8], width: usize, height: usize, place: &Transform, scale: f32) -> Self {
        let [red, green, blue, strength] = shadow.color.to_be_bytes().map(f32::from);
        let strength = strength / 255.0;
        let color = |value: f32| value / 255.0 * strength;
        Self {
            ink: [color(blue), color(green), color(red), strength],
            is_solid: shadow.is_solid,
            is_cut_out: shadow.is_cut_out,
            blur: Blur::new(width, height, shadow.blur * scale),
            plane: Plane::new(alpha, width, height, shadow.offset(place), shadow.is_solid),
        }
    }

    fn lay(
        &mut self,
        rows: &mut [Block],
        moved: &mut [Block],
        base: &[u8],
        shown: impl Fn(f32, f32) -> f32,
        cut_out: impl Fn(f32, f32) -> f32,
    ) {
        let width = self.plane.width;
        self.blur.next(moved, &mut |rows| self.plane.next(rows));
        let stride = self.blur.stride;
        let rows = rows
            .chunks_exact_mut((width * 4).div_ceil(LANES))
            .zip(moved.chunks_exact(stride))
            .zip(base.chunks_exact(width));
        for ((row, moved), base) in rows {
            let pixels = row.as_flattened_mut().as_chunks_mut::<4>().0.iter_mut().zip(moved.as_flattened()).zip(base);
            for ((pixel, moved), base) in pixels {
                let base = coverage(*base, self.is_solid);
                let shown = if self.is_cut_out { cut_out(*moved, base) } else { shown(*moved, base) };
                let rest = 1.0 - shown * self.ink[3];
                for channel in 0..4 {
                    pixel[channel] = shown * self.ink[channel] + pixel[channel] * rest;
                }
            }
        }
    }
}

fn coverage(alpha: u8, is_solid: bool) -> f32 {
    let alpha = f32::from(alpha) / 255.0;
    if is_solid { (alpha * 127.0).min(1.0) } else { alpha }
}

struct Plane<'a> {
    alpha: &'a [u8],
    width: usize,
    left: isize,
    top: isize,
    part: [f32; 2],
    is_solid: bool,
    row: isize,
    line: Vec<f32>,
    above: Vec<f32>,
}

impl<'a> Plane<'a> {
    fn new(alpha: &'a [u8], width: usize, height: usize, offset: [f32; 2], is_solid: bool) -> Self {
        let is_inside = offset[0].abs() < width as f32 && offset[1].abs() < height as f32;
        let [dx, dy] = if is_inside { offset } else { [width as f32, 0.0] };
        let part = [dx - dx.floor(), dy - dy.floor()];
        let has_parts = part != [0.0; 2];
        let buffer = || vec![0.0; if has_parts { width + 2 } else { 0 }];
        Self {
            alpha,
            width,
            left: dx.floor() as isize,
            top: dy.floor() as isize,
            part,
            is_solid,
            row: 0,
            line: buffer(),
            above: buffer(),
        }
    }

    fn next(&mut self, rows: &mut [Block]) {
        for row in rows.chunks_exact_mut(self.width.div_ceil(LANES)) {
            let row = &mut row.as_flattened_mut()[..self.width];
            row.fill(0.0);
            let (from, to) = (self.left.min(0).unsigned_abs(), self.left.max(0).unsigned_abs());
            if self.line.is_empty() {
                if let Some(alpha) = source_row(self.alpha, self.width, self.row - self.top)
                    && to < self.width
                {
                    for (out, alpha) in row[to..].iter_mut().zip(&alpha[from..]) {
                        *out = coverage(*alpha, self.is_solid);
                    }
                }
            } else {
                if self.row == 0 {
                    self.interpolate(-self.top - 1);
                }
                std::mem::swap(&mut self.line, &mut self.above);
                self.interpolate(self.row - self.top);
                let y = self.part[1];
                for ((out, near), far) in row[to..].iter_mut().zip(&self.line[from..]).zip(&self.above[from..]) {
                    *out = near * (1.0 - y) + far * y;
                }
            }
            self.row += 1;
        }
    }

    fn interpolate(&mut self, row: isize) {
        self.line.fill(0.0);
        if let Some(alpha) = source_row(self.alpha, self.width, row) {
            let x = self.part[0];
            let mut before = 0.0;
            for (out, alpha) in self.line.iter_mut().zip(alpha.iter().chain(&[0])) {
                let value = coverage(*alpha, self.is_solid);
                *out = value * (1.0 - x) + before * x;
                before = value;
            }
        }
    }
}

fn source_row(alpha: &[u8], width: usize, row: isize) -> Option<&[u8]> {
    alpha.get(usize::try_from(row).ok()? * width..)?.get(..width)
}

struct Blur<const CHANNELS: usize> {
    width: usize,
    height: usize,
    stride: usize,
    packed: Vec<Block>,
    passes: Vec<Pass>,
}

struct Pass {
    before: usize,
    after: usize,
    kernel: Vec<f32>,
    ring: Vec<Block>,
    ring_rows: usize,
    filled: usize,
    done: usize,
    sum: Vec<Block>,
    input: Vec<Block>,
}

impl<const CHANNELS: usize> Blur<CHANNELS> {
    const BATCH: usize = LANES / CHANNELS;

    fn new(width: usize, height: usize, deviation: f32) -> Self {
        let deviation = least(deviation, MAX_DEVIATION);
        let stride = (width * CHANNELS).div_ceil(LANES);
        let pass = |before: usize, after: usize, kernel: Vec<f32>| {
            let ring_rows = height.min(before + after + Self::BATCH);
            Pass {
                before,
                after,
                sum: vec![[0.0; LANES]; if kernel.is_empty() { stride } else { 0 }],
                kernel,
                ring: vec![[0.0; LANES]; stride * ring_rows],
                ring_rows,
                filled: 0,
                done: 0,
                input: vec![[0.0; LANES]; stride * Self::BATCH.min(height)],
            }
        };
        let (mut passes, mut packed) = (Vec::new(), 0);
        if deviation >= 2.0 {
            let size = (deviation * 1.879_971_2 + 0.5) as usize;
            let half = size / 2;
            let windows =
                if size % 2 == 1 { [(half, half); 3] } else { [(half, half - 1), (half - 1, half), (half, half)] };
            passes.extend(windows.map(|(before, after)| pass(before, after, Vec::new())));
            packed = width + 2 * half;
        } else if deviation > 0.01 {
            let reach = (deviation * 3.0).ceil() as usize;
            let mut kernel: Vec<f32> =
                (0..=reach).map(|at| (-((at * at) as f32) / (2.0 * deviation * deviation)).exp()).collect();
            let total = kernel[0] + 2.0 * kernel[1..].iter().fold(0.0, |sum, value| sum + value);
            kernel.iter_mut().for_each(|value| *value /= total);
            packed = stride + (2 * reach * CHANNELS).div_ceil(LANES);
            passes.push(pass(reach, reach, kernel));
        }
        Self { width, height, stride, packed: vec![[0.0; LANES]; packed], passes }
    }

    fn next(&mut self, out: &mut [Block], source: &mut dyn FnMut(&mut [Block])) {
        let Self { width, height, stride, packed, passes } = self;
        Self::pull(passes, packed, [*width, *height, *stride], out, source);
    }

    fn pull(
        passes: &mut [Pass],
        packed: &mut [Block],
        size: [usize; 3],
        out: &mut [Block],
        source: &mut dyn FnMut(&mut [Block]),
    ) {
        let Some((pass, earlier)) = passes.split_last_mut() else {
            return source(out);
        };
        let [width, height, stride] = size;
        for out in out.chunks_exact_mut(stride) {
            while pass.filled < height.min(pass.done + pass.after + 1) {
                let count = Self::BATCH.min(height - pass.filled);
                let mut input = std::mem::take(&mut pass.input);
                Self::pull(earlier, packed, size, &mut input[..stride * count], source);
                if pass.kernel.is_empty() {
                    pass.sum_across::<CHANNELS>(&input, packed, width, stride, count);
                } else {
                    pass.weigh_across::<CHANNELS>(&input, packed, width, stride, count);
                }
                pass.input = input;
                pass.filled += count;
            }
            if pass.kernel.is_empty() {
                pass.sum_down(out, height);
            } else {
                pass.weigh_down(out, height);
            }
            pass.done += 1;
        }
    }
}

impl Pass {
    fn sum_across<const CHANNELS: usize>(
        &mut self,
        input: &[Block],
        packed: &mut [Block],
        width: usize,
        stride: usize,
        count: usize,
    ) {
        let (before, after) = (self.before, self.after);
        let columns = LANES / CHANNELS;
        packed[..before].fill([0.0; LANES]);
        packed[before + width..before + width + after].fill([0.0; LANES]);
        for (index, packed) in packed[before..before + width].chunks_mut(columns).enumerate() {
            for row in 0..count {
                let block = &input[row * stride + index];
                for (packed, pixel) in packed.iter_mut().zip(block.as_chunks::<CHANNELS>().0) {
                    packed.as_chunks_mut::<CHANNELS>().0[row] = *pixel;
                }
            }
        }
        let share = 1.0 / (before + after + 1) as f32;
        let mut sum = [0.0; LANES];
        for column in &packed[before..before + after] {
            sum = each(&sum, column, |sum, value| sum + value);
        }
        for column in 0..width {
            let full = each(&sum, &packed[column + before + after], |sum, value| sum + value);
            sum = each(&full, &packed[column], |sum, value| sum - value);
            packed[column] = full.map(|sum| if sum > 0.0 { sum } else { 0.0 } * share);
        }
        let firsts: [usize; LANES] = std::array::from_fn(|row| (self.filled + row) % self.ring_rows * stride);
        for (index, packed) in packed[..width].chunks(columns).enumerate() {
            for (row, first) in firsts[..count].iter().enumerate() {
                let out = self.ring[first + index].as_chunks_mut::<CHANNELS>().0;
                for (pixel, column) in out.iter_mut().zip(packed) {
                    *pixel = column.as_chunks::<CHANNELS>().0[row];
                }
            }
        }
    }

    fn sum_down(&mut self, out: &mut [Block], height: usize) {
        let stride = out.len();
        let (row, rows) = (self.done, self.ring_rows);
        let line = |row: usize| &self.ring[row % rows * stride..][..stride];
        if row == 0 {
            for first in 0..self.after.min(height) {
                for (sum, line) in self.sum.iter_mut().zip(line(first)) {
                    *sum = each(sum, line, |sum, value| sum + value);
                }
            }
        }
        let share = 1.0 / (self.before + self.after + 1) as f32;
        const NOTHING: Block = [0.0; LANES];
        let entering = (row + self.after < height).then(|| line(row + self.after));
        let leaving = (row >= self.before).then(|| line(row - self.before));
        for (index, (out, sum)) in out.iter_mut().zip(&mut self.sum).enumerate() {
            let entering = entering.map_or(&NOTHING, |line| &line[index]);
            let leaving = leaving.map_or(&NOTHING, |line| &line[index]);
            let full = each(sum, entering, |sum, value| sum + value);
            *out = full.map(|sum| if sum > 0.0 { sum } else { 0.0 } * share);
            *sum = each(&full, leaving, |sum, value| sum - value);
        }
    }

    fn weigh_across<const CHANNELS: usize>(
        &mut self,
        input: &[Block],
        padded: &mut [Block],
        width: usize,
        stride: usize,
        count: usize,
    ) {
        let padded = padded.as_flattened_mut();
        let edge = self.before * CHANNELS;
        for (row, input) in input.chunks_exact(stride).take(count).enumerate() {
            padded[edge..][..width * CHANNELS].copy_from_slice(&input.as_flattened()[..width * CHANNELS]);
            let out = &mut self.ring[(self.filled + row) % self.ring_rows * stride..][..stride];
            for (index, out) in out.iter_mut().enumerate() {
                let at = |shift: usize| padded[index * LANES + shift..].first_chunk::<LANES>().unwrap_or(&[0.0; LANES]);
                *out = weigh(&self.kernel, at(edge), |step| [at(edge - step * CHANNELS), at(edge + step * CHANNELS)]);
            }
        }
    }

    fn weigh_down(&self, out: &mut [Block], height: usize) {
        let (stride, row) = (out.len(), self.done);
        let line = |row: usize| row % self.ring_rows * stride;
        for (index, out) in out.iter_mut().enumerate() {
            let at = |row: usize| if row < height { &self.ring[line(row) + index] } else { &[0.0; LANES] };
            *out = weigh(&self.kernel, at(row), |step| [at(row.wrapping_sub(step)), at(row + step)]);
        }
    }
}

fn each(a: &Block, b: &Block, change: impl Fn(f32, f32) -> f32) -> Block {
    std::array::from_fn(|lane| change(a[lane], b[lane]))
}

fn weigh<'a>(kernel: &[f32], center: &Block, sides: impl Fn(usize) -> [&'a Block; 2]) -> Block {
    let mut sum = center.map(|value| value * kernel[0]);
    for (step, weight) in kernel.iter().enumerate().skip(1) {
        let [before, after] = sides(step);
        for lane in 0..LANES {
            sum[lane] = sum[lane] + before[lane] * weight + after[lane] * weight;
        }
    }
    sum
}
