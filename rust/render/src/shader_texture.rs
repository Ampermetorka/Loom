use crate::{
    passes::{U8_NORM, par_strips, par_workers, strip_rows},
    shader_fills::{Color, round_channel},
};
use std::{array::from_fn, sync::Arc};

const HALF_AVG_LUT: [u8; 1021] = {
    let mut lut = [0u8; 1021];
    let mut i = 0;
    while i < 1021 {
        lut[i] = ((i as f32 * 0.25) + 0.5_f32.next_down()) as u8;
        i += 1;
    }
    lut
};

const PAIR_AVG_LUT: [u8; 511] = {
    let mut lut = [0u8; 511];
    let mut i = 0;
    while i < 511 {
        lut[i] = ((i as f32 * 0.5) + 0.5_f32.next_down()) as u8;
        i += 1;
    }
    lut
};

pub const MAX_SIDE: usize = 2048;
pub const MAX_PIXELS: usize = 1 << 20;
pub const MAX_BYTES: usize = 32 << 20;

#[derive(Debug)]
enum Texels {
    Colors(Arc<[[u8; 4]]>),
    Numbers(Vec<f32>),
}

#[derive(Debug)]
struct Level {
    columns: usize,
    rows: usize,
    texels: Texels,
}

#[derive(Debug)]
pub struct Picture(Vec<Level>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrap {
    Clamp,
    Repeat,
    Mirror,
    Zero,
}

#[derive(Clone, Debug)]
pub struct Texture {
    id: u32,
    picture: Arc<Picture>,
    wrap: Wrap,
    linear: bool,
}

pub type Inputs = [Option<Texture>; 2];

impl Wrap {
    pub fn new(code: u32) -> Option<Self> {
        [Self::Clamp, Self::Repeat, Self::Mirror, Self::Zero]
            .get(code as usize)
            .copied()
    }

    fn turn(self, v: f32) -> f32 {
        match self {
            Self::Clamp | Self::Zero => v.clamp(-1., 2.),
            Self::Repeat => v - v.floor(),
            Self::Mirror => v - 2. * (v / 2.).floor(),
        }
    }

    fn place(self, at: i32, side: i32) -> Option<usize> {
        let at = match self {
            Self::Clamp => at.clamp(0, side - 1),
            Self::Repeat => at.rem_euclid(side),
            Self::Mirror => {
                let at = at.rem_euclid(2 * side);
                at.min(2 * side - 1 - at)
            }
            Self::Zero => (0..side).contains(&at).then_some(at)?,
        };
        Some(at as usize)
    }
}

pub fn fits(columns: usize, rows: usize) -> bool {
    let sides = 1..=MAX_SIDE;
    sides.contains(&columns) && sides.contains(&rows) && columns * rows <= MAX_PIXELS
}

struct FlatTaps {
    spans: Vec<(usize, usize, usize)>,
    weights: Vec<f32>,
}

fn flat_taps(from: usize, to: usize, goes_on: bool) -> FlatTaps {
    let step = from as f32 / to as f32;
    let mut spans = Vec::with_capacity(to);
    let mut weights = Vec::with_capacity(to * ((from / to.max(1)).max(2) + 2));
    for at in 0..to {
        let w_start = weights.len();
        if from <= to {
            let place = (at as f32 + 0.5) * step - 0.5;
            let place = if goes_on {
                place
            } else {
                place.clamp(0., (from - 1) as f32)
            };
            let first = (place as usize).min(from.saturating_sub(2));
            let right = place - first as f32;
            if from == 1 {
                weights.push(1.);
            } else {
                weights.push(1. - right);
                weights.push(right);
            }
            spans.push((first, w_start, weights.len() - w_start));
        } else {
            let (start, end) = (at as f32 * step, (at + 1) as f32 * step);
            let first = (start as usize).min(from - 1);
            let last = (end.ceil() as usize).clamp(first + 1, from);
            let mut sum = 0.0f32;
            for i in first..last {
                let c = (end.min((i + 1) as f32) - start.max(i as f32)).max(0.);
                weights.push(c);
                sum += c;
            }
            let count = weights.len() - w_start;
            for w in &mut weights[w_start..] {
                *w /= sum;
            }
            spans.push((first, w_start, count));
        }
    }
    FlatTaps { spans, weights }
}

pub fn resized(cells: Vec<Color>, columns: usize, [wide, high]: [usize; 2], goes_on: bool) -> Vec<Color> {
    let rows = cells.len() / columns;
    if (columns, rows) == (wide, high) {
        return cells;
    }
    let across = flat_taps(columns, wide, goes_on);
    let mut lines: Vec<Color> = vec![[0.; 4]; wide * rows];
    let h_workers = par_workers(wide * rows * 4, rows, 262_144, 131_072);
    let h_band = strip_rows(rows, h_workers);
    par_strips(
        cells.chunks(h_band * columns).zip(lines.chunks_mut(h_band * wide)),
        h_workers,
        |(src_chunk, dst_chunk)| {
            for (src_row, dst_row) in src_chunk.chunks_exact(columns).zip(dst_chunk.chunks_exact_mut(wide)) {
                for (dst, &(first, w_start, count)) in dst_row.iter_mut().zip(&across.spans) {
                    let ws = &across.weights[w_start..w_start + count];
                    let src = &src_row[first..first + count];
                    let mut sum = [0.0f32; 4];
                    for (&w, c) in ws.iter().zip(src) {
                        sum[0] += w * c[0];
                        sum[1] += w * c[1];
                        sum[2] += w * c[2];
                        sum[3] += w * c[3];
                    }
                    *dst = sum;
                }
            }
        },
    );
    let down = flat_taps(rows, high, goes_on);
    let mut out: Vec<Color> = vec![[0.; 4]; wide * high];
    let v_workers = par_workers(wide * high * 4, high, 262_144, 131_072);
    let v_band = strip_rows(high, v_workers);
    par_strips(
        out.chunks_mut(v_band * wide).enumerate(),
        v_workers,
        |(bi, dst_chunk)| {
            let y0 = bi * v_band;
            for (dy, dst_row) in dst_chunk.chunks_exact_mut(wide).enumerate() {
                let (first, w_start, count) = down.spans[y0 + dy];
                let ws = &down.weights[w_start..w_start + count];
                if let Some((&w0, rest_w)) = ws.split_first() {
                    let row0 = &lines[first * wide..(first + 1) * wide];
                    for (dst, c) in dst_row.iter_mut().zip(row0) {
                        *dst = [w0 * c[0], w0 * c[1], w0 * c[2], w0 * c[3]];
                    }
                    for (k, &wk) in rest_w.iter().enumerate() {
                        let rowk = &lines[(first + 1 + k) * wide..(first + 2 + k) * wide];
                        for (dst, c) in dst_row.iter_mut().zip(rowk) {
                            dst[0] += wk * c[0];
                            dst[1] += wk * c[1];
                            dst[2] += wk * c[2];
                            dst[3] += wk * c[3];
                        }
                    }
                }
            }
        },
    );
    out
}

impl Level {
    fn smaller(&self) -> Option<Self> {
        let Texels::Colors(colors) = &self.texels else {
            return None;
        };
        if self.columns.max(self.rows) == 1 {
            return None;
        }
        let [columns, rows] = [self.columns, self.rows].map(|side| (side / 2).max(1));
        if self.columns == columns * 2 && self.rows == rows * 2 {
            let src_w = self.columns;
            let mut out = vec![[0u8; 4]; columns * rows];
            let n_workers = par_workers(columns * rows * 4, rows, 1_500_000, 500_000);
            let band = strip_rows(rows, n_workers);
            par_strips(
                out.chunks_mut(band * columns).enumerate(),
                n_workers,
                |(bi, dst_chunk)| {
                    let y0 = bi * band;
                    for (dy, dst_row) in dst_chunk.chunks_exact_mut(columns).enumerate() {
                        let sy = (y0 + dy) * 2;
                        let r0 = &colors[sy * src_w..(sy + 1) * src_w];
                        let r1 = &colors[(sy + 1) * src_w..(sy + 2) * src_w];
                        for (dst, (p0, p1)) in dst_row
                            .iter_mut()
                            .zip(r0.as_chunks::<2>().0.iter().zip(r1.as_chunks::<2>().0))
                        {
                            *dst = [
                                HALF_AVG_LUT[usize::from(p0[0][0]) + usize::from(p0[1][0]) + usize::from(p1[0][0]) + usize::from(p1[1][0])],
                                HALF_AVG_LUT[usize::from(p0[0][1]) + usize::from(p0[1][1]) + usize::from(p1[0][1]) + usize::from(p1[1][1])],
                                HALF_AVG_LUT[usize::from(p0[0][2]) + usize::from(p0[1][2]) + usize::from(p1[0][2]) + usize::from(p1[1][2])],
                                HALF_AVG_LUT[usize::from(p0[0][3]) + usize::from(p0[1][3]) + usize::from(p1[0][3]) + usize::from(p1[1][3])],
                            ];
                        }
                    }
                },
            );
            return Some(Self {
                columns,
                rows,
                texels: Texels::Colors(out.into()),
            });
        }
        if self.columns == columns * 2 && self.rows == 1 {
            let out: Vec<[u8; 4]> = colors
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| {
                    [
                        PAIR_AVG_LUT[usize::from(p[0][0]) + usize::from(p[1][0])],
                        PAIR_AVG_LUT[usize::from(p[0][1]) + usize::from(p[1][1])],
                        PAIR_AVG_LUT[usize::from(p[0][2]) + usize::from(p[1][2])],
                        PAIR_AVG_LUT[usize::from(p[0][3]) + usize::from(p[1][3])],
                    ]
                })
                .collect();
            return Some(Self {
                columns,
                rows,
                texels: Texels::Colors(out.into()),
            });
        }
        if self.rows == rows * 2 && self.columns == 1 {
            let out: Vec<[u8; 4]> = colors
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| {
                    [
                        PAIR_AVG_LUT[usize::from(p[0][0]) + usize::from(p[1][0])],
                        PAIR_AVG_LUT[usize::from(p[0][1]) + usize::from(p[1][1])],
                        PAIR_AVG_LUT[usize::from(p[0][2]) + usize::from(p[1][2])],
                        PAIR_AVG_LUT[usize::from(p[0][3]) + usize::from(p[1][3])],
                    ]
                })
                .collect();
            return Some(Self {
                columns,
                rows,
                texels: Texels::Colors(out.into()),
            });
        }
        let cells = colors.iter().map(|color| color.map(f32::from)).collect();
        let texels = Texels::Colors(
            resized(cells, self.columns, [columns, rows], false)
                .into_iter()
                .map(|cell| cell.map(round_channel))
                .collect(),
        );
        Some(Self {
            columns,
            rows,
            texels,
        })
    }
}

impl Picture {
    pub fn new(
        columns: usize,
        rows: usize,
        colors: &[u8],
        numbers: &[f32],
        is_reduced: bool,
    ) -> Option<Self> {
        if !fits(columns, rows) {
            return None;
        }
        let texels = match (colors.as_chunks::<4>(), numbers) {
            ((colors, []), []) if colors.len() == columns * rows => {
                let mut out = vec![[0u8; 4]; colors.len()];
                let n_workers = par_workers(colors.len().saturating_mul(4), rows, 2_000_000, 1_000_000);
                let band = strip_rows(rows, n_workers);
                par_strips(
                    out.chunks_mut(band * columns).zip(colors.chunks(band * columns)),
                    n_workers,
                    |(dst_c, src_c)| {
                        for (dst, &[b, g, r, a]) in dst_c.iter_mut().zip(src_c) {
                            *dst = [r, g, b, a];
                        }
                    },
                );
                Texels::Colors(out.into())
            }
            (([], []), numbers) if numbers.len() == columns * rows => {
                Texels::Numbers(numbers.to_vec())
            }
            _ => return None,
        };
        let mut levels = vec![Level {
            columns,
            rows,
            texels,
        }];
        while is_reduced && let Some(next) = levels.last().and_then(Level::smaller) {
            levels.push(next);
        }
        Some(Self(levels))
    }

    pub fn bytes(&self) -> usize {
        self.0.iter().map(|level| level.columns * level.rows * 4).sum()
    }
}

impl Texture {
    pub(crate) fn from_input(input: &loom_runtime::display::ShaderTexture, shown: Option<&loom_scene_3d::FillPicture>) -> Option<Self> {
        use loom_runtime::display::{TextureFilter, TextureSource, TextureWrap};
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(u32::MAX);
        let picture = match &input.source {
            TextureSource::Numbers { width, height, values } => {
                Picture::new(*width as usize, *height as usize, &[], values, input.filter == TextureFilter::Trilinear)?
            }
            TextureSource::Asset(_) | TextureSource::Element(_) => {
                Picture(shown?.levels().map(|(columns, rows, colors)| Level { columns, rows, texels: Texels::Colors(colors) }).collect())
            }
        };
        let wrap = match input.wrap {
            TextureWrap::Clamp => Wrap::Clamp,
            TextureWrap::Repeat => Wrap::Repeat,
            TextureWrap::Mirror => Wrap::Mirror,
            TextureWrap::Zero => Wrap::Zero,
        };
        Some(Self::new(NEXT.fetch_sub(1, Ordering::Relaxed), Arc::new(picture), wrap, input.filter != TextureFilter::Nearest))
    }

    pub fn new(id: u32, picture: Arc<Picture>, wrap: Wrap, linear: bool) -> Self {
        Self {
            id,
            picture,
            wrap,
            linear,
        }
    }

    pub fn wrap(&self) -> Wrap {
        self.wrap
    }

    pub fn sign(&self) -> [u32; 3] {
        [self.id, self.wrap as u32, u32::from(self.linear)]
    }

    pub fn is_reduced(&self) -> bool {
        self.picture.0.len() > 1
    }

    #[inline(always)]
    pub(crate) fn sides(&self) -> [f32; 2] {
        [self.picture.0[0].columns as f32, self.picture.0[0].rows as f32]
    }

    pub fn level(&self, across: [f32; 2], down: [f32; 2]) -> f32 {
        let sides = [
            self.picture.0[0].columns as f32,
            self.picture.0[0].rows as f32,
        ];
        let length = |step: [f32; 2]| -> f32 {
            from_fn::<f32, 2, _>(|axis| (step[axis] * sides[axis]).powi(2))
                .iter()
                .sum()
        };
        0.5 * length(across).max(length(down)).log2()
    }

    #[inline(always)]
    fn texel_rgba(colors: &[[u8; 4]], at: usize) -> Color {
        let [r, g, b, a] = colors[at];
        [U8_NORM[usize::from(r)], U8_NORM[usize::from(g)], U8_NORM[usize::from(b)], U8_NORM[usize::from(a)]]
    }

    pub fn sample(&self, uv: [f32; 2], level: f32) -> Color {
        if !(uv[0].is_finite() && uv[1].is_finite()) {
            return [0.; 4];
        }
        let level = level.max(0.).min((self.picture.0.len() - 1) as f32);
        let (whole, part) = (level as usize, level.fract());
        let near = self.sample_level(uv, &self.picture.0[whole]);
        if part == 0. {
            return near;
        }
        let far = self.sample_level(uv, &self.picture.0[whole + 1]);
        [
            near[0] + (far[0] - near[0]) * part,
            near[1] + (far[1] - near[1]) * part,
            near[2] + (far[2] - near[2]) * part,
            near[3] + (far[3] - near[3]) * part,
        ]
    }

    #[inline(always)]
    fn sample_level(&self, uv: [f32; 2], level: &Level) -> Color {
        let cols = level.columns;
        let rows = level.rows;
        let x = self.wrap.turn(uv[0]) * cols as f32;
        let y = self.wrap.turn(uv[1]) * rows as f32;
        if !self.linear {
            let px = self.wrap.place(x.floor() as i32, cols as i32);
            let py = self.wrap.place(y.floor() as i32, rows as i32);
            let place = px.zip(py).map(|(x, y)| y * cols + x);
            return match &level.texels {
                Texels::Colors(colors) => place.map_or([0.; 4], |at| Self::texel_rgba(colors, at)),
                Texels::Numbers(numbers) => [place.map_or(0., |at| numbers[at]), 0., 0., 1.],
            };
        }
        let x = x - 0.5;
        let y = y - 0.5;
        let left_f = x.floor();
        let top_f = y.floor();
        let right = x - left_f;
        let below = y - top_f;
        let lx = left_f as i32;
        let ty = top_f as i32;
        let inside = lx >= 0 && lx + 1 < cols as i32 && ty >= 0 && ty + 1 < rows as i32;
        match &level.texels {
            Texels::Colors(colors) => {
                let (c00, c10, c01, c11) = if inside {
                    let r0 = ty as usize * cols + lx as usize;
                    let r1 = r0 + cols;
                    (
                        Self::texel_rgba(colors, r0),
                        Self::texel_rgba(colors, r0 + 1),
                        Self::texel_rgba(colors, r1),
                        Self::texel_rgba(colors, r1 + 1),
                    )
                } else {
                    let x0 = self.wrap.place(lx, cols as i32);
                    let x1 = self.wrap.place(lx + 1, cols as i32);
                    let y0 = self.wrap.place(ty, rows as i32);
                    let y1 = self.wrap.place(ty + 1, rows as i32);
                    let get = |ox: Option<usize>, oy: Option<usize>| match (ox, oy) {
                        (Some(x), Some(y)) => Self::texel_rgba(colors, y * cols + x),
                        _ => [0.; 4],
                    };
                    (get(x0, y0), get(x1, y0), get(x0, y1), get(x1, y1))
                };
                let a = [
                    c00[0] + (c10[0] - c00[0]) * right,
                    c00[1] + (c10[1] - c00[1]) * right,
                    c00[2] + (c10[2] - c00[2]) * right,
                    c00[3] + (c10[3] - c00[3]) * right,
                ];
                let b = [
                    c01[0] + (c11[0] - c01[0]) * right,
                    c01[1] + (c11[1] - c01[1]) * right,
                    c01[2] + (c11[2] - c01[2]) * right,
                    c01[3] + (c11[3] - c01[3]) * right,
                ];
                [
                    a[0] + (b[0] - a[0]) * below,
                    a[1] + (b[1] - a[1]) * below,
                    a[2] + (b[2] - a[2]) * below,
                    a[3] + (b[3] - a[3]) * below,
                ]
            }
            Texels::Numbers(numbers) => {
                let (v00, v10, v01, v11) = if inside {
                    let r0 = ty as usize * cols + lx as usize;
                    let r1 = r0 + cols;
                    (numbers[r0], numbers[r0 + 1], numbers[r1], numbers[r1 + 1])
                } else {
                    let x0 = self.wrap.place(lx, cols as i32);
                    let x1 = self.wrap.place(lx + 1, cols as i32);
                    let y0 = self.wrap.place(ty, rows as i32);
                    let y1 = self.wrap.place(ty + 1, rows as i32);
                    let get = |ox: Option<usize>, oy: Option<usize>| match (ox, oy) {
                        (Some(x), Some(y)) => numbers[y * cols + x],
                        _ => 0.,
                    };
                    (get(x0, y0), get(x1, y0), get(x0, y1), get(x1, y1))
                };
                let a = v00 + (v10 - v00) * right;
                let b = v01 + (v11 - v01) * right;
                [a + (b - a) * below, 0., 0., 1.]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(wrap: Wrap, linear: bool) -> Texture {
        Texture::new(
            0,
            Arc::new(Picture::new(4, 1, &[], &[1., 2., 3., 4.], false).unwrap()),
            wrap,
            linear,
        )
    }

    #[test]
    fn each_wrap_reads_its_own_texel_outside_the_picture() {
        for (wrap, expected) in [
            (Wrap::Clamp, [1., 1., 1., 4., 4., 4.]),
            (Wrap::Repeat, [4., 3., 1., 4., 1., 2.]),
            (Wrap::Mirror, [1., 2., 1., 4., 4., 3.]),
            (Wrap::Zero, [0., 0., 1., 4., 0., 0.]),
        ] {
            let shown = [-0.125, -0.375, 0.125, 0.875, 1.125, 1.375]
                .map(|x| numbers(wrap, false).sample([x, 0.5], 0.));
            assert_eq!(shown, expected.map(|v| [v, 0., 0., 1.]), "{wrap:?}");
        }
    }

    #[test]
    fn linear_reads_between_texels_and_over_the_edge() {
        for (wrap, x, expected) in [
            (Wrap::Clamp, 0.25, 1.5),
            (Wrap::Clamp, 0., 1.),
            (Wrap::Repeat, 0., 2.5),
            (Wrap::Repeat, 5., 2.5),
            (Wrap::Mirror, 1., 4.),
            (Wrap::Zero, 0., 0.5),
            (Wrap::Zero, 9., 0.),
        ] {
            assert_eq!(
                numbers(wrap, true).sample([x, 0.5], 0.)[0],
                expected,
                "{wrap:?} {x}"
            );
        }
        assert_eq!(
            numbers(Wrap::Repeat, true).sample([f32::NAN, 0.5], 0.),
            [0.; 4]
        );
        assert!(
            numbers(Wrap::Repeat, true).sample([f32::MAX, -f32::MAX], 0.)[0].is_finite()
        );
    }

    #[test]
    fn colors_come_as_blue_green_red_alpha() {
        let picture = Arc::new(Picture::new(1, 1, &[51, 102, 255, 255], &[], false).unwrap());
        assert_eq!(
            Texture::new(0, picture, Wrap::Clamp, true).sample([0.5; 2], 0.),
            [1., 0.4, 0.2, 1.]
        );
    }

    #[test]
    fn a_reduced_picture_blends_between_its_halves() {
        let colors: Vec<u8> = (0..16)
            .flat_map(|at| {
                if (at % 4 + at / 4) % 2 == 0 {
                    [255; 4]
                } else {
                    [0; 4]
                }
            })
            .collect();
        let texture = |is_reduced: bool| {
            Texture::new(
                0,
                Arc::new(Picture::new(4, 4, &colors, &[], is_reduced).unwrap()),
                Wrap::Zero,
                true,
            )
        };
        let red = |texture: &Texture, at: f32, level: f32| texture.sample([at; 2], level)[0];
        let reduced = texture(true);
        assert_eq!(
            (
                reduced.picture.0.len(),
                reduced.picture.bytes(),
                texture(false).picture.bytes()
            ),
            (3, 84, 64)
        );
        for (level, expected) in [
            (0., 1.),
            (1., 0.28235),
            (9., 0.19608),
            (-1., 1.),
            (f32::NAN, 1.),
        ] {
            assert!((red(&reduced, 0.125, level) - expected).abs() < 0.0001, "{level}");
        }
        let half = red(&reduced, 0.375, 0.5);
        assert!((half - (1. + 128. / 255.) / 2.).abs() < 0.001, "{half}");
        assert_eq!(red(&texture(false), 0.125, 2.), 1.);
        assert_eq!(
            [0.25, 0.5, 1.].map(|step| reduced.level([step, 0.], [0., 0.1])),
            [0., 1., 2.]
        );
    }

    fn ref_taps(from: usize, to: usize, goes_on: bool) -> Vec<(usize, Vec<f32>)> {
        let step = from as f32 / to as f32;
        (0..to)
            .map(|at| {
                if from <= to {
                    let place = (at as f32 + 0.5) * step - 0.5;
                    let place = if goes_on { place } else { place.clamp(0., (from - 1) as f32) };
                    let first = (place as usize).min(from.saturating_sub(2));
                    let right = place - first as f32;
                    return (first, if from == 1 { vec![1.] } else { vec![1. - right, right] });
                }
                let (start, end) = (at as f32 * step, (at + 1) as f32 * step);
                let first = (start as usize).min(from - 1);
                let last = (end.ceil() as usize).clamp(first + 1, from);
                let covered: Vec<f32> = (first..last)
                    .map(|i| (end.min((i + 1) as f32) - start.max(i as f32)).max(0.))
                    .collect();
                let sum: f32 = covered.iter().sum();
                (first, covered.into_iter().map(|part| part / sum).collect())
            })
            .collect()
    }

    fn ref_resized(cells: &[Color], columns: usize, [wide, high]: [usize; 2], goes_on: bool) -> Vec<Color> {
        let rows = cells.len() / columns;
        if (columns, rows) == (wide, high) {
            return cells.to_vec();
        }
        let across = ref_taps(columns, wide, goes_on);
        let mut lines: Vec<Color> = Vec::with_capacity(wide * rows);
        for row in cells.chunks_exact(columns) {
            lines.extend(across.iter().map(|(first, weights)| -> Color {
                from_fn(|i| weights.iter().zip(&row[*first..]).map(|(w, c)| w * c[i]).sum())
            }));
        }
        ref_taps(rows, high, goes_on)
            .iter()
            .flat_map(|(first, weights)| {
                let lines = &lines[first * wide..];
                (0..wide).map(move |x| -> Color {
                    from_fn(|i| weights.iter().zip(lines[x..].iter().step_by(wide)).map(|(w, l)| w * l[i]).sum())
                })
            })
            .collect()
    }

    fn ref_sample_tex(tex: &Texture, uv: [f32; 2], level: f32) -> Color {
        if !uv.iter().all(|v| v.is_finite()) {
            return [0.; 4];
        }
        let texel = |lvl: &Level, x: i32, y: i32| -> Color {
            let place = tex
                .wrap
                .place(x, lvl.columns as i32)
                .zip(tex.wrap.place(y, lvl.rows as i32))
                .map(|(x, y)| y * lvl.columns + x);
            match &lvl.texels {
                Texels::Colors(colors) => place.map_or([0.; 4], |at| colors[at].map(|v| f32::from(v) / 255.)),
                Texels::Numbers(nums) => [place.map_or(0., |at| nums[at]), 0., 0., 1.],
            }
        };
        let sample_lvl = |lvl: &Level| -> Color {
            let sides = [lvl.columns as f32, lvl.rows as f32];
            let [x, y] = from_fn(|axis| tex.wrap.turn(uv[axis]) * sides[axis]);
            if !tex.linear {
                return texel(lvl, x.floor() as i32, y.floor() as i32);
            }
            let (x, y) = (x - 0.5, y - 0.5);
            let (left, top) = (x.floor(), y.floor());
            let (right, below) = (x - left, y - top);
            let row = |y: i32| -> Color {
                let (a, b) = (texel(lvl, left as i32, y), texel(lvl, left as i32 + 1, y));
                from_fn(|i| a[i] + (b[i] - a[i]) * right)
            };
            let (a, b) = (row(top as i32), row(top as i32 + 1));
            from_fn(|i| a[i] + (b[i] - a[i]) * below)
        };
        let level = level.max(0.).min((tex.picture.0.len() - 1) as f32);
        let (whole, part) = (level as usize, level.fract());
        let near = sample_lvl(&tex.picture.0[whole]);
        if part == 0. {
            return near;
        }
        let far = sample_lvl(&tex.picture.0[whole + 1]);
        from_fn(|i| near[i] + (far[i] - near[i]) * part)
    }

    #[test]
    fn randomized_mipmap_and_sampling_match_scalar_reference_bit_for_bit() {
        let mut seed: u64 = 0x85eb_ca6b_c2b2_ae35;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed
        };
        let rf = |n: u64, lo: f32, hi: f32| lo + ((n >> 40) as f32 / ((1u32 << 24) as f32)) * (hi - lo);
        let wraps = [Wrap::Clamp, Wrap::Repeat, Wrap::Mirror, Wrap::Zero];
        for case in 0..240 {
            let (w, h) = match case % 8 {
                0 => (1, 1 + (next() % 16) as usize),
                1 => (1 + (next() % 16) as usize, 1),
                2 => (1usize << (1 + next() % 6), 1usize << (1 + next() % 6)),
                3 => (2 * (1 + (next() % 24) as usize) + 1, 2 * (1 + (next() % 24) as usize) + 1),
                4 => (2 * (1 + (next() % 24) as usize), 2 * (1 + (next() % 24) as usize) + 1),
                _ => (1 + (next() % 48) as usize, 1 + (next() % 48) as usize),
            };
            let is_numbers = case % 5 == 0;
            let is_reduced = !is_numbers && next().is_multiple_of(2);
            let pic = if is_numbers {
                let nums: Vec<f32> = (0..w * h).map(|_| rf(next(), -5., 5.)).collect();
                Arc::new(Picture::new(w, h, &[], &nums, false).unwrap())
            } else {
                let bgra: Vec<u8> = (0..w * h * 4).map(|_| (next() >> 32) as u8).collect();
                let got_pic = Picture::new(w, h, &bgra, &[], is_reduced).unwrap();
                let mut ref_cols: Vec<[u8; 4]> = bgra
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&[b, g, r, a]| [r, g, b, a])
                    .collect();
                let (mut rw, mut rh) = (w, h);
                for lvl in &got_pic.0 {
                    let Texels::Colors(got_cols) = &lvl.texels else { unreachable!() };
                    assert_eq!((lvl.columns, lvl.rows), (rw, rh), "mip dims case={case}");
                    assert_eq!(&**got_cols, ref_cols, "mip pixels mismatch case={case} {rw}x{rh}");
                    if rw.max(rh) > 1 {
                        let nw = (rw / 2).max(1);
                        let nh = (rh / 2).max(1);
                        let fcells: Vec<Color> = ref_cols.iter().map(|c| c.map(f32::from)).collect();
                        ref_cols = ref_resized(&fcells, rw, [nw, nh], false)
                            .into_iter()
                            .map(|c| c.map(round_channel))
                            .collect();
                        rw = nw;
                        rh = nh;
                    }
                }
                Arc::new(got_pic)
            };
            if !is_numbers && case % 3 == 0 {
                let fcells: Vec<Color> = (0..w * h).map(|_| from_fn(|_| rf(next(), 0., 1.))).collect();
                let tw = 1 + (next() % 48) as usize;
                let th = 1 + (next() % 48) as usize;
                let goes_on = next().is_multiple_of(2);
                let got_r = resized(fcells.clone(), w, [tw, th], goes_on);
                let want_r = ref_resized(&fcells, w, [tw, th], goes_on);
                assert!(
                    got_r.iter().zip(&want_r).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)),
                    "resized mismatch case={case} {w}x{h}->{tw}x{th} goes_on={goes_on}"
                );
            }
            let wrap = wraps[(next() % 4) as usize];
            let linear = next().is_multiple_of(2);
            let tex = Texture::new(case as u32, pic, wrap, linear);
            for s in 0..48 {
                let u = if s == 0 { f32::NAN } else { rf(next(), -1.5, 2.5) };
                let v = rf(next(), -1.5, 2.5);
                let lvl = rf(next(), -0.5, 8.0);
                let got = tex.sample([u, v], lvl);
                let want = ref_sample_tex(&tex, [u, v], lvl);
                assert_eq!(
                    got.map(f32::to_bits),
                    want.map(f32::to_bits),
                    "sample mismatch case={case} s={s} wrap={wrap:?} linear={linear} uv=[{u},{v}] lvl={lvl}"
                );
            }
        }
    }
}
