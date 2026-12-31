use super::{Blend, Pattern, decoded, encoded, gradient_axis};
use crate::desktop::stage::soft::{Look, Place, Texels};
use gpui::{Bounds, Corners, EffectContents, Pixels, RenderImage};
use std::sync::Arc;

const BLOCK: usize = 8;
const MOST_KEPT: usize = 8 << 20;
const KEPT_FRAMES: u32 = 8;

type Color = [f32; 3];

pub struct Painted {
    pub blend: Blend,
    pub bounds: Bounds<Pixels>,
    pub radii: Corners<Pixels>,
    pub angle: f32,
    pub stops: Vec<(f32, [f32; 4])>,
}

struct Shares {
    color: Option<Color>,
    alphas: Vec<f32>,
}

impl Shares {
    fn beside(self, left: Self, rows: usize) -> Option<Self> {
        if self.color.is_some() && left.color.is_some_and(|color| self.color != Some(color)) {
            return None;
        }
        let [before, added] = [&left, &self].map(|shares| shares.alphas.chunks_exact(shares.alphas.len() / rows));
        Some(Self { color: self.color.or(left.color), alphas: before.zip(added).flat_map(<[_; 2]>::from).collect::<Vec<_>>().concat() })
    }
}

struct Stencil {
    id: u64,
    columns: Vec<Option<Line>>,
    rows: Vec<Option<Line>>,
    shares: Option<Shares>,
    unused: u32,
}

#[derive(Default)]
pub struct Stencils(Vec<Stencil>);

impl Stencils {
    fn shares(&mut self, pattern: &Pattern, place: &Place) -> Option<&Shares> {
        let ([columns, rows], id) = (pattern.lines(place), pattern.id);
        let index = self.0.iter().position(|kept| kept.id == id && kept.rows == rows && kept.columns.iter().zip(&columns).all(|(a, b)| a == b));
        let mut kept = if let Some(index) = index { self.0.remove(index) } else {
            self.0.retain(|kept| kept.id != id || kept.unused <= 1);
            Stencil { id, columns: Vec::new(), rows, shares: None, unused: 0 }
        };
        kept.unused = 0;
        let width = kept.columns.len();
        let pixels = width.max(columns.len()) * kept.rows.len();
        while !self.0.is_empty() && self.0.iter().map(|kept| kept.columns.len() * kept.rows.len()).sum::<usize>() + pixels > MOST_KEPT {
            self.0.pop();
        }
        if width < columns.len() {
            let added = || pattern.shares(&columns[width..], &kept.rows);
            kept.shares = if width == 0 { added() } else { kept.shares.take().and_then(|left| added()?.beside(left, kept.rows.len())) };
            kept.columns = columns;
        }
        self.0.push(kept);
        self.0.last()?.shares.as_ref()
    }

    pub fn sweep(&mut self) {
        self.0.retain_mut(|kept| {
            kept.unused += 1;
            kept.unused <= KEPT_FRAMES
        });
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

pub struct Mixed {
    pub blend: Blend,
    pub bounds: Bounds<Pixels>,
    pub opacity: f32,
    pub drawn: Arc<RenderImage>,
}

#[inline(always)]
fn mix(a: f32, b: f32, c: f32, d: f32, across: f32, down: f32) -> f32 {
    (a * (1. - across) + b * across) * (1. - down) + (c * (1. - across) + d * across) * down
}

fn unpremultiply([r, g, b, a]: [f32; 4], opacity: f32) -> [f32; 4] {
    let solid = a.max(1e-6);
    [r / solid, g / solid, b / solid, a * opacity]
}

impl Blend {
    fn sign(self, key: &mut Vec<u32>) {
        key.extend([self.mode, u32::from(self.linear)]);
    }

    fn over_texel(self, below: [f32; 4], [r, g, b, alpha]: [f32; 4]) -> [f32; 4] {
        let is_opaque = below[3] > 0.999;
        let mut base = [0, 1, 2].map(|i| (below[i] / below[3].max(1e-6)).clamp(0., 1.));
        let mut top = [r, g, b].map(|v| v.clamp(0., 1.));
        if self.linear {
            (base, top) = (base.map(decoded), top.map(decoded));
        }
        let mixed = self.mixed(base, top);
        let mut out = [0, 1, 2].map(|i| self.apply_channel(base[i], top[i], mixed[i], alpha, is_opaque));
        if self.linear {
            (out, top) = (out.map(|v| encoded(v.clamp(0., 1.))), top.map(encoded));
        }
        let out = out.map(|v| v.clamp(0., 1.));
        if is_opaque {
            return [out[0], out[1], out[2], 1.];
        }
        let [r, g, b] = [0, 1, 2].map(|i| (top[i] * (1. - below[3]) + out[i] * below[3]) * alpha);
        [r, g, b, alpha]
    }

    fn over_each(self, mut below: Texels, width: usize, color: impl Fn(usize, usize) -> [f32; 4]) -> Texels {
        let mut last = [[0.; 4]; 3];
        for (y, row) in below.chunks_exact_mut(width).enumerate() {
            for (x, texel) in row.iter_mut().enumerate() {
                let color = color(x, y);
                if color[3] <= 0. {
                    *texel = [0.; 4];
                    continue;
                }
                if last[0] != *texel || last[1] != color {
                    last = [*texel, color, self.over_texel(*texel, color)];
                }
                *texel = last[2];
            }
        }
        below
    }

    #[inline(always)]
    fn over_block(self, top: Color, alphas: &[f32; BLOCK], below: &[[u8; 4]; BLOCK], out: &mut [[u8; 4]; BLOCK]) {
        for (channel, s) in top.into_iter().enumerate() {
            let (mut base, mut mixed) = ([0.; BLOCK], [0; BLOCK]);
            for (base, texel) in base.iter_mut().zip(below) {
                *base = f32::from(texel[channel]) / 255.;
            }
            for ((mixed, b), alpha) in mixed.iter_mut().zip(base).zip(alphas) {
                let v = match self.mode {
                    16 => b + alpha * (s - 1.),
                    17 => b + alpha * s,
                    _ => b + (self.mixed_channel(b, s) - b) * alpha,
                };
                *mixed = if *alpha > 0. { (v.clamp(0., 1.) * 255. + 0.5) as i32 } else { 0 };
            }
            for (texel, v) in out.iter_mut().zip(mixed) {
                texel[channel] = v as u8;
            }
        }
        for (texel, alpha) in out.iter_mut().zip(alphas) {
            texel[3] = if *alpha > 0. { 255 } else { 0 };
        }
    }

    #[inline(always)]
    fn over_shares(self, shares: &Shares, opacity: f32, below: &[[u8; 4]], width: usize) -> Vec<u8> {
        let color = shares.color.unwrap_or_default();
        let top = color.map(|v| v.clamp(0., 1.));
        let is_even = self.is_by_channel() && !self.linear;
        let mut out = vec![[0; 4]; below.len()];
        let mut last = ([0; 4], 0., [0; 4]);
        let kept = shares.alphas.len() * width / below.len();
        let rows = out.chunks_mut(width).zip(below.chunks(width)).zip(shares.alphas.chunks(kept));
        for ((out, below), alphas) in rows.flat_map(|((out, below), alphas)| out.chunks_mut(BLOCK).zip(below.chunks(BLOCK)).zip(alphas.chunks(BLOCK))) {
            let mut block = [0.; BLOCK];
            for (alpha, share) in block.iter_mut().zip(alphas) {
                *alpha = share * opacity;
            }
            if block.iter().all(|alpha| *alpha <= 0.) {
                continue;
            }
            if is_even && let (Some(out), Some(below)) = (out.as_mut_array(), below.as_array()) && below.iter().all(|texel| texel[3] == 255) {
                self.over_block(top, &block, below, out);
                continue;
            }
            for ((out, below), alpha) in out.iter_mut().zip(below).zip(block) {
                if alpha > 0. && (last.0, last.1) != (*below, alpha) {
                    let mixed = self.over_texel(below.map(|v| f32::from(v) / 255.), [color[0], color[1], color[2], alpha]);
                    last = (*below, alpha, mixed.map(|v| (v.clamp(0., 1.) * 255. + 0.5) as u8));
                }
                if alpha > 0. {
                    *out = last.2;
                }
            }
        }
        out.into_flattened()
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Line {
    near: usize,
    far: usize,
    along: f32,
}

impl Line {
    fn new(at: f32, side: u32) -> Self {
        let place = at * side as f32 - 0.5;
        let first = place.floor();
        let near = |at: f32| at.clamp(0., side as f32 - 1.) as usize;
        Self { near: near(first), far: near(first + 1.), along: place - first }
    }
}

impl Pattern {
    fn lines(&self, place: &Place) -> [Vec<Option<Line>>; 2] {
        let ([width, height], &Place { size, start, texel }, columns) = (self.picture.texture.size, place, self.columns);
        let [left, top] = [self.tile.origin.x - self.bounds.origin.x, self.tile.origin.y - self.bounds.origin.y].map(f32::from);
        let [across, down] = [self.tile.size.width, self.tile.size.height].map(f32::from);
        let at = |index: usize, axis: usize, first: f32, side: f32| (start[axis] + (index as f32 + 0.5) * texel[axis] - first) / side;
        [
            (0..size[0]).map(|x| Some(at(x, 0, left, across)).filter(|u| *u >= 0. && *u < columns as f32).map(|u| Line::new(u.fract(), width))).collect(),
            (0..size[1]).map(|y| Some(at(y, 1, top, down)).filter(|v| (0. ..1.).contains(v)).map(|v| Line::new(v, height))).collect(),
        ]
    }

    fn color(&self, columns: &[Option<Line>], rows: &[Option<Line>]) -> Option<impl Fn(usize, usize) -> [f32; 4]> {
        let EffectContents::Pixels(bytes) = &self.picture.contents else { return None };
        let (pixels, width) = (bytes.as_chunks::<4>().0, self.picture.texture.size[0] as usize);
        Some(move |x: usize, y: usize| {
            let (Some(x), Some(y)) = (columns[x], rows[y]) else { return [0.; 4] };
            let [a, b, c, d] = [(x.near, y.near), (x.far, y.near), (x.near, y.far), (x.far, y.far)].map(|(x, y)| pixels[y * width + x].map(|v| f32::from(v) / 255.));
            unpremultiply(std::array::from_fn(|i| mix(a[i], b[i], c[i], d[i], x.along, y.along)), 1.)
        })
    }

    fn black_shares(&self, columns: &[Option<Line>], rows: &[Option<Line>]) -> Option<Shares> {
        let EffectContents::Pixels(bytes) = &self.picture.contents else { return None };
        let (pixels, width, size) = (bytes.as_chunks::<4>().0, self.picture.texture.size[0] as usize, columns.len());
        if pixels.iter().any(|[r, g, b, _]| r | g | b != 0) {
            return None;
        }
        let first = columns.iter().position(Option::is_some).unwrap_or(columns.len());
        let columns: Vec<Line> = columns[first..].iter().map_while(|column| *column).collect();
        let mut alphas = vec![0.; size * rows.len()];
        for (row, line) in rows.iter().zip(alphas.chunks_exact_mut(size)) {
            let Some(row) = row else { continue };
            let (upper, lower) = (&pixels[row.near * width..][..width], &pixels[row.far * width..][..width]);
            for (alphas, columns) in line[first..].chunks_mut(BLOCK).zip(columns.chunks(BLOCK)) {
                let (mut corners, mut along) = ([[0; BLOCK]; 4], [0.; BLOCK]);
                for (i, column) in columns.iter().enumerate() {
                    (corners[0][i], corners[1][i], corners[2][i], corners[3][i]) = (upper[column.near][3], upper[column.far][3], lower[column.near][3], lower[column.far][3]);
                    along[i] = column.along;
                }
                let [a, b, c, d] = corners.map(|corner| corner.map(|v| f32::from(v) / 255.));
                for (i, alpha) in alphas.iter_mut().enumerate() {
                    *alpha = mix(a[i], b[i], c[i], d[i], along[i], row.along);
                }
            }
        }
        Some(Shares { color: Some([0.; 3]), alphas })
    }

    fn shares(&self, columns: &[Option<Line>], rows: &[Option<Line>]) -> Option<Shares> {
        if let Some(shares) = self.black_shares(columns, rows) {
            return Some(shares);
        }
        let color = self.color(columns, rows)?;
        let [width, height] = [columns.len(), rows.len()];
        let (mut only, mut alphas) = (None, Vec::with_capacity(width * height));
        for y in 0..height {
            for x in 0..width {
                let [r, g, b, alpha] = color(x, y);
                if alpha > 0. && *only.get_or_insert([r, g, b]) != [r, g, b] {
                    return None;
                }
                alphas.push(alpha);
            }
        }
        Some(Shares { color: only, alphas })
    }
}

impl Look for Painted {
    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn radii(&self) -> Corners<Pixels> {
        self.radii
    }

    fn sign(&self, key: &mut Vec<u32>) {
        self.blend.sign(key);
        key.extend([f32::from(self.bounds.size.width), f32::from(self.bounds.size.height), self.angle].map(f32::to_bits));
        key.extend(self.stops.iter().flat_map(|(at, [r, g, b, a])| [*at, *r, *g, *b, *a]).map(f32::to_bits));
    }

    fn change(&self, below: Texels, place: &Place) -> Texels {
        let [width, height] = [self.bounds.size.width, self.bounds.size.height].map(f32::from);
        let (sin, cos, length) = gradient_axis(self.angle, width, height);
        let length = length.max(1e-6);
        self.blend.over_each(below, place.size[0], |x, y| {
            let Some((first, last)) = self.stops.first().zip(self.stops.last()).filter(|_| self.stops.len() > 1) else {
                return self.stops.first().map_or([0.; 4], |stop| stop.1);
            };
            let [across, down] = [(x, 0, width), (y, 1, height)].map(|(at, axis, side)| place.start[axis] + (at as f32 + 0.5) * place.texel[axis] - side / 2.);
            let t = 0.5 + (across * sin - down * cos) / length;
            if t <= first.0 {
                return first.1;
            }
            let Some(next) = self.stops.iter().position(|stop| t <= stop.0) else { return last.1 };
            let [(low, from), (high, to)] = [self.stops[next - 1], self.stops[next]];
            let along = if high > low { (t - low) / (high - low) } else { 1. };
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * along)
        })
    }
}

impl Look for Pattern {
    fn travels(&self) -> bool {
        true
    }

    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn radii(&self) -> Corners<Pixels> {
        self.radii
    }

    fn sign(&self, key: &mut Vec<u32>) {
        self.blend.sign(key);
        let tile = [self.tile.origin.x - self.bounds.origin.x, self.tile.origin.y - self.bounds.origin.y, self.tile.size.width, self.tile.size.height];
        key.extend(tile.map(|side| f32::from(side).to_bits()));
        key.extend([self.columns, self.opacity.to_bits(), self.id as u32, (self.id >> 32) as u32]);
    }

    fn change(&self, below: Texels, place: &Place) -> Texels {
        let [columns, rows] = self.lines(place);
        let Some(color) = self.color(&columns, &rows) else { return vec![[0.; 4]; below.len()] };
        self.blend.over_each(below, place.size[0], |x, y| {
            let [r, g, b, alpha] = color(x, y);
            [r, g, b, alpha * self.opacity]
        })
    }

    fn stamp(&self, below: &[[u8; 4]], place: &Place, stencils: &mut Stencils) -> Option<Vec<u8>> {
        let shares = stencils.shares(self, place)?;
        Some(match self.blend {
            Blend { mode: 8, linear: false } => Blend { mode: 8, linear: false }.over_shares(shares, self.opacity, below, place.size[0]),
            blend => blend.over_shares(shares, self.opacity, below, place.size[0]),
        })
    }
}

impl Look for Mixed {
    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn radii(&self) -> Corners<Pixels> {
        Corners::default()
    }

    fn sign(&self, key: &mut Vec<u32>) {
        self.blend.sign(key);
        let id = self.drawn.id.0 as u64;
        key.extend([self.opacity.to_bits(), id as u32, (id >> 32) as u32]);
    }

    fn change(&self, below: Texels, place: &Place) -> Texels {
        let Some(bytes) = self.drawn.as_bytes(0).filter(|bytes| bytes.len() == below.len() * 4) else { return vec![[0.; 4]; below.len()] };
        let drawn = bytes.as_chunks::<4>().0;
        self.blend.over_each(below, place.size[0], |x, y| {
            let [b, g, r, a] = drawn[y * place.size[0] + x].map(|v| f32::from(v) / 255.);
            unpremultiply([r, g, b, a], self.opacity)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{blend::MODES, stage::{corners, rect}};
    use gpui::{EffectFormat, EffectImage, EffectTexture};
    use std::rc::Rc;

    const SIZE: [usize; 2] = [61, 23];

    fn dice(mut seed: u32) -> impl FnMut() -> u8 {
        move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as u8
        }
    }

    fn pattern(blend: Blend, opacity: f32, id: u64, color: Color) -> Pattern {
        let mut next = dice(id as u32);
        let alphas = std::array::from_fn::<_, 60, _>(|i| if i % 3 == 0 { 0 } else { next() });
        let pixels = alphas.iter().flat_map(|alpha| [color[0], color[1], color[2], 1.].map(|v| (v * f32::from(*alpha)) as u8)).collect();
        let texture = EffectTexture { size: [10, 6], format: EffectFormat::Rgba8Unorm, mip_levels: 1 };
        let picture = Rc::new(EffectImage { texture, contents: EffectContents::Pixels(pixels) });
        Pattern { blend, bounds: rect(3., 4., 61., 23.), radii: corners(0., 0., 0., 0.), tile: rect(6.5, 2., 17.3, 22.), columns: 3, opacity, id, picture, is_covered: false, ground: None }
    }

    fn place(start: f32) -> Place {
        Place { size: SIZE, start: [start, 0.], texel: [1.; 2] }
    }

    fn below(seed: u32) -> Vec<[u8; 4]> {
        let mut next = dice(seed);
        (0..SIZE[0] * SIZE[1])
            .map(|i| {
                if i < 8 * SIZE[0] {
                    return [40, 90, 20, 200];
                }
                let alpha = if i % SIZE[0] > 40 { next() } else { 255 };
                [next(), next(), next(), 255].map(|v| (u16::from(v) * u16::from(alpha) / 255) as u8)
            })
            .collect()
    }

    fn sampled(pattern: &Pattern, place: &Place, x: usize, y: usize) -> [f32; 4] {
        let EffectContents::Pixels(bytes) = &pattern.picture.contents else { unreachable!() };
        let (pixels, [width, height]) = (bytes.as_chunks::<4>().0, pattern.picture.texture.size);
        let [left, top] = [pattern.tile.origin.x - pattern.bounds.origin.x, pattern.tile.origin.y - pattern.bounds.origin.y].map(f32::from);
        let texel = |x: f32, y: f32| {
            let near = |at: f32, side: u32| at.clamp(0., side as f32 - 1.) as usize;
            pixels[near(y, height) * width as usize + near(x, width)].map(|v| f32::from(v) / 255.)
        };
        let u = (place.start[0] + (x as f32 + 0.5) * place.texel[0] - left) / f32::from(pattern.tile.size.width);
        let v = (place.start[1] + (y as f32 + 0.5) * place.texel[1] - top) / f32::from(pattern.tile.size.height);
        if u < 0. || u >= pattern.columns as f32 || !(0. ..1.).contains(&v) {
            return [0.; 4];
        }
        let (px, py) = (u.fract() * width as f32 - 0.5, v * height as f32 - 0.5);
        let (x, y) = (px.floor(), py.floor());
        let (fx, fy) = (px - x, py - y);
        let [a, b, c, d] = [texel(x, y), texel(x + 1., y), texel(x, y + 1.), texel(x + 1., y + 1.)];
        unpremultiply(std::array::from_fn(|i| (a[i] * (1. - fx) + b[i] * fx) * (1. - fy) + (c[i] * (1. - fx) + d[i] * fx) * fy), pattern.opacity)
    }

    fn formula(pattern: &Pattern, below: &[[u8; 4]], place: &Place) -> Vec<u8> {
        let texels = below.iter().map(|texel| texel.map(|v| f32::from(v) / 255.)).collect();
        pattern.blend.over_each(texels, place.size[0], |x, y| sampled(pattern, place, x, y)).into_iter().flatten().map(|v| (v.clamp(0., 1.) * 255. + 0.5) as u8).collect()
    }

    #[test]
    fn a_kept_pattern_gives_the_bytes_of_the_formula_in_every_mode() {
        for (mode, linear) in (1..=MODES).flat_map(|mode| [(mode, false), (mode, true)]) {
            let blend = Blend::new(mode, linear).unwrap();
            let mut stencils = Stencils::default();
            for (round, opacity) in [1., 0.4, 0.07, 0.].into_iter().enumerate() {
                for (id, color) in [(1, [0.; 3]), (2, [1.; 3]), (3, [1., 0., 1.])] {
                    let (pattern, below) = (pattern(blend, opacity, id, color), below(round as u32 * 7 + id as u32));
                    let stamped = pattern.stamp(&below, &place(0.), &mut stencils);
                    assert_eq!(stamped, Some(formula(&pattern, &below, &place(0.))), "mode {mode} linear {linear} opacity {opacity} color {color:?}");
                }
            }
            assert_eq!(stencils.0.len(), 3);
        }
    }

    #[test]
    fn a_pattern_is_read_like_the_formula_at_every_place_and_size() {
        let (mut next, mut kept) = (dice(9), 0);
        for round in 0..300 {
            let mut pattern = pattern(Blend::new(8, false).unwrap(), 1., round, [[0.; 3], [1.; 3]][round as usize % 2]);
            let mut side = |most: f32| f32::from(next()) / 255. * most;
            pattern.tile = rect(side(80.) - 40., side(60.) - 30., 0.5 + side(50.), 0.5 + side(60.));
            pattern.columns = 1 + round as u32 % 4;
            let scale = [1., 0.5, 2. / 3.][round as usize % 3];
            let place = Place { size: SIZE, start: [side(9.).floor(), side(9.).floor()], texel: [scale; 2] };
            let [columns, rows] = pattern.lines(&place);
            let Some(shares) = pattern.shares(&columns, &rows) else {
                assert!(round % 2 == 1, "round {round}");
                continue;
            };
            kept += 1;
            for (index, alpha) in shares.alphas.iter().enumerate() {
                let expected = sampled(&pattern, &place, index % SIZE[0], index / SIZE[0]);
                assert_eq!(alpha.to_bits(), expected[3].to_bits(), "round {round}, pixel {index}");
                assert!(*alpha <= 0. || shares.color.is_some_and(|color| color == expected[..3]), "round {round}, pixel {index}");
            }
        }
        assert!(kept > 250, "{kept}");
    }

    #[test]
    fn a_pattern_is_sampled_once_and_dropped_when_it_is_not_painted() {
        let blend = Blend::new(8, false).unwrap();
        let mut stencils = Stencils::default();
        let alphas = |stencils: &Stencils| stencils.0.iter().map(|kept| kept.shares.as_ref().unwrap().alphas.as_ptr()).collect::<Vec<_>>();
        let paint = |stencils: &mut Stencils, id: u64, opacity: f32, start: f32| {
            assert!(pattern(blend, opacity, id, [0.; 3]).stamp(&below(1), &place(start), stencils).is_some());
        };
        paint(&mut stencils, 1, 0.4, 0.);
        let first = alphas(&stencils);
        stencils.sweep();
        paint(&mut stencils, 1, 0.6, 0.);
        assert_eq!(alphas(&stencils), first);
        paint(&mut stencils, 1, 0.6, 1.);
        paint(&mut stencils, 2, 0.6, 0.);
        assert_eq!(stencils.0.len(), 3);
        for frame in 1..=KEPT_FRAMES {
            stencils.sweep();
            assert_eq!(stencils.0.len(), 3, "frame {frame}");
        }
        paint(&mut stencils, 2, 0.6, 0.);
        stencils.sweep();
        assert_eq!(stencils.0.len(), 1);
        paint(&mut stencils, 2, 0.6, 1.);
        stencils.sweep();
        assert_eq!(stencils.0.len(), 2);
        stencils.sweep();
        paint(&mut stencils, 2, 0.6, 2.);
        assert_eq!(stencils.0.len(), 1);
        (0..=KEPT_FRAMES).for_each(|_| stencils.sweep());
        assert!(stencils.0.is_empty());
    }

    fn wallpaper(width: usize, scale: f32, tile: f32, id: u64) -> (Pattern, Place, Vec<[u8; 4]>) {
        let mut pattern = pattern(Blend::new(8, false).unwrap(), 0.7, id, if id == 2 { [1.; 3] } else { [0.; 3] });
        (pattern.tile, pattern.columns) = (rect(tile, 2., 17., 22.), width as u32 / 17 + 2);
        let size = [width, SIZE[1]].map(|side| (side as f32 * scale).round() as usize);
        let place = Place { size, start: [0.; 2], texel: size.map(|side| side as f32 / scale / side as f32) };
        (pattern, place, below(width as u32).into_iter().cycle().take(size[0] * size[1]).collect())
    }

    #[test]
    fn a_wallpaper_that_changes_its_width_has_the_bytes_of_a_fresh_one() {
        for (scale, (tile, id)) in [1., 1.25, 1.5, 2.].into_iter().flat_map(|scale| [(0., 1), (6.5, 2), (-7.25, 3)].map(|tile| (scale, tile))) {
            let mut stencils = Stencils::default();
            for width in (20..60).rev().chain(20..90).chain([33, 88, 91, 40]) {
                let (pattern, place, below) = wallpaper(width, scale, tile, id);
                let stamped = pattern.stamp(&below, &place, &mut stencils);
                assert_eq!(stamped, pattern.stamp(&below, &place, &mut Stencils::default()), "scale {scale}, tile at {tile}, width {width}");
                assert_eq!(stamped, Some(formula(&pattern, &below, &place)), "scale {scale}, tile at {tile}, width {width}");
                stencils.sweep();
                assert!(stencils.0.len() <= 2, "scale {scale}, tile at {tile}, width {width}");
            }
        }
    }

    #[test]
    fn a_narrower_wallpaper_samples_nothing_again() {
        let mut stencils = Stencils::default();
        let mut paint = |width: usize| {
            let (pattern, place, below) = wallpaper(width, 1., 0., 1);
            pattern.stamp(&below, &place, &mut stencils).unwrap();
            assert_eq!(stencils.0.len(), 1);
            (stencils.0[0].shares.as_ref().unwrap().alphas.as_ptr(), stencils.0[0].columns.len())
        };
        let widest = paint(61);
        assert_eq!(widest.1, 61);
        (20..=61).rev().for_each(|width| assert_eq!(paint(width), widest, "width {width}"));
        assert_eq!(paint(64).1, 64);
    }

    #[test]
    fn only_a_limited_number_of_pixels_is_kept() {
        let mut stencils = Stencils::default();
        for id in 0..5 {
            stencils.0.push(Stencil { id: 100 + id, columns: vec![None; 2048], rows: vec![None; 1024], shares: None, unused: 0 });
        }
        pattern(Blend::new(8, false).unwrap(), 1., 1, [0.; 3]).stamp(&below(1), &place(0.), &mut stencils).unwrap();
        let ids = |stencils: &Stencils| stencils.0.iter().map(|kept| kept.id).collect::<Vec<_>>();
        assert_eq!(ids(&stencils), [100, 101, 102, 1]);
        let wide = Place { size: [100_000, SIZE[1]], ..place(0.) };
        assert!(stencils.shares(&pattern(Blend::new(8, false).unwrap(), 1., 1, [0.; 3]), &wide).is_some());
        assert_eq!(ids(&stencils), [100, 101, 1]);
    }

    #[test]
    fn a_pattern_with_several_colors_is_not_kept() {
        let mut stencils = Stencils::default();
        let colored = pattern(Blend::new(8, false).unwrap(), 1., 1, [0.9, 0.31, 0.2]);
        assert_eq!(colored.stamp(&below(1), &place(0.), &mut stencils), None);
        let texels = below(1).iter().map(|texel| texel.map(|v| f32::from(v) / 255.)).collect();
        let bytes = colored.change(texels, &place(0.)).into_iter().flatten().map(|v| (v.clamp(0., 1.) * 255. + 0.5) as u8);
        assert_eq!(bytes.collect::<Vec<_>>(), formula(&colored, &below(1), &place(0.)));
        assert!(stencils.0[0].shares.is_none());
    }
}
