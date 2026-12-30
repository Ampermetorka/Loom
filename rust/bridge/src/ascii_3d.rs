#![forbid(unsafe_code)]

pub(crate) mod tilt;

use loom_ascii_3d::{Config, Frame, Glyphs, Grid};

#[derive(Default)]
#[repr(C)]
pub(crate) struct Lab {
    pub(crate) l: f32,
    pub(crate) a: f32,
    pub(crate) b: f32,
}

pub(crate) fn normalize(v: &mut [f32]) -> bool {
    if v.len() != 20 {
        return false;
    }
    let c = Config {
        cell: if v[19].is_finite() { Config::scalar_cell(v[19]) } else { [v[0], v[1]] },
        stars: v[2],
        hue_shift: v[3],
        fog: Some([v[4], v[5]]),
        shade: v[6],
        exposure: v[7],
        edge_threshold: v[8],
        glow: v[9],
        vignette: v[10],
        quiet: v[11],
        outline: v[12],
        focus: v[13],
        ground_dim: v[14],
        aerial: v[15],
        aerial_range: Some([v[16], v[17]]),
        levels: if v[18].is_finite() { v[18] as u8 } else { 0 },
        ..Config::default()
    }.normalized();
    let [near, far] = c.fog.unwrap_or([f32::NAN; 2]);
    let [start, end] = c.aerial_range.unwrap_or([f32::NAN; 2]);
    v[..19].copy_from_slice(&[
        c.cell[0], c.cell[1], c.stars, c.hue_shift, near, far, c.shade, c.exposure,
        c.edge_threshold, c.glow, c.vignette, c.quiet, c.outline, c.focus, c.ground_dim,
        c.aerial, start, end, f32::from(c.levels),
    ]);
    true
}

#[derive(Default)]
#[repr(C)]
struct Viewport {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    scale_x: f32,
    scale_y: f32,
    left: f32,
    top: f32,
}

#[derive(Default)]
#[repr(C)]
pub(crate) struct Layout {
    cell: [usize; 2],
    size: [usize; 2],
    scene: [usize; 2],
    cell_bytes: usize,
    scene_bytes: usize,
    viewport: Viewport,
}

impl Layout {
    pub(crate) fn new(grid: Grid, view: [usize; 2], pixel: usize) -> Self {
        let [x, y, _, origin] = grid.projection(view);
        let [width, height] = view;
        Self {
            cell: grid.cell,
            size: grid.size,
            scene: grid.scene,
            cell_bytes: grid.size[0] * grid.size[1] * 8,
            scene_bytes: grid.scene[0] * grid.scene[1] * pixel,
            viewport: Viewport {
                x: grid.size[0] * grid.cell[0],
                y: grid.size[1] * grid.cell[1],
                width,
                height,
                scale_x: x[0],
                scale_y: y[1],
                left: origin[0],
                top: origin[1],
            },
        }
    }
}

pub(crate) fn bounds(input: &[f32], output: &mut [f32]) -> bool {
    let ([x, y, z, w, low, high], []) = input.as_chunks::<4>() else { return false };
    let [l, t, r, b] = output else { return false };
    let Some(rect) = Grid::detail_rect(&[*x, *y, *z, *w], [low[0], low[1], low[2]], [high[0], high[1], high[2]]) else {
        return false;
    };
    [*l, *t, *r, *b] = rect;
    true
}

pub(crate) fn fine(
    level: isize,
    [cw, ch, cols, rows, w, h]: [usize; 6],
    input: &[f32],
    output: &mut [f32],
) -> Option<loom_ascii_3d::FineRegion> {
    let (rects, rest) = input.as_chunks::<4>();
    let (result, tail) = output.as_chunks_mut::<4>();
    if !rest.is_empty() || !tail.is_empty() || rects.len() > 32 {
        return None;
    }
    let grid = Grid {
        cell: [cw, ch],
        size: [cols, rows],
        scene: [w, h],
    };
    Some(grid.fine_region([w, h], rects, level.max(0) as usize, result.try_into().ok()?))
}

fn take<const N: usize>(words: &mut &[u32]) -> Option<[u32; N]> {
    let (head, tail) = words.split_first_chunk()?;
    *words = tail;
    Some(*head)
}

fn vectors(words: &mut &[u32], count: u32, storage: &mut [[f32; 4]; 8]) -> Option<usize> {
    let count = count as usize;
    for value in storage.get_mut(..count)? {
        *value = take(words)?.map(f32::from_bits);
    }
    Some(count)
}

fn glyphs(word: u32) -> Option<Glyphs> {
    let [ramp, water, grass, stars] = word.to_le_bytes();
    let g = Glyphs {
        ramp,
        water,
        grass,
        stars,
    };
    g.validate().ok()?;
    Some(g)
}

pub(crate) fn uniforms(mut words: &[u32], output: &mut [f32]) -> Option<()> {
    let [width, height, cols, rows, cw, ch, level, w, h] = take(&mut words)?.map(|v| v as usize);
    let [counts, flags, levels, background, fog_color, base, horizon, fog, outline_color] = take(&mut words)?;
    let [time, vignette, stars, hue_shift, shade, exposure, edge_threshold, glow, quiet] =
        take(&mut words)?.map(f32::from_bits);
    let [outline, focus, ground_dim, aerial, near, far, start, end] = take(&mut words)?.map(f32::from_bits);
    let [ns, nt, nr] = take(&mut words)?;
    let mut sets = [[0.; 4]; 8];
    let mut tints = [[0.; 4]; 8];
    let mut rects = [[0.; 4]; 8];
    let ns = vectors(&mut words, ns, &mut sets)?;
    let nt = vectors(&mut words, nt, &mut tints)?;
    let nr = vectors(&mut words, nr, &mut rects)?;
    if words.len() > 16 || levels > 64 || flags > 511 || !(1..=4).contains(&level) {
        return None;
    }
    let config = Config {
        edges: flags & 1 != 0,
        animate: flags & 2 != 0,
        crisp: flags & 4 != 0,
        background: (flags & 8 != 0).then_some(base),
        horizon: (flags & 16 != 0).then_some(horizon),
        fog_color: (flags & 32 != 0).then_some(fog),
        outline_color: (flags & 64 != 0).then_some(outline_color),
        fog: (flags & 128 != 0).then_some([near, far]),
        aerial_range: (flags & 256 != 0).then_some([start, end]),
        levels: levels as u8,
        palette: words,
        vignette,
        stars,
        hue_shift,
        shade,
        exposure,
        edge_threshold,
        glow,
        quiet,
        outline,
        focus,
        ground_dim,
        aerial,
        ..Config::default()
    };
    let frame = Frame {
        width,
        height,
        cols,
        rows,
        cell: [cw, ch],
        time,
        background,
        fog_color,
        fine_level: level,
        sets: &sets[..ns],
        tints: &tints[..nt],
        fine_rects: &rects[..nr],
        config,
        ..Frame::default()
    };
    let block = frame.uniforms(glyphs(counts)?, [w, h]);
    let (slots, []) = output.as_chunks_mut::<4>() else { return None };
    if slots.len() != block.len() {
        return None;
    }
    slots.copy_from_slice(&block);
    Some(())
}
