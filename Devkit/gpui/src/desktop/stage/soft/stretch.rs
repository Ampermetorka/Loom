use super::{BYTE_PART, LEVEL, WHOLE_FLOATS, round_channel, rounded_elements};
use crate::desktop::turn::Flat;
use loom_render::pixels::{
    Area, Element, Place as PixelPlace, Round, Runs,
    bilinear::{Bilinear, Lines},
    path_coverage, round_coverage,
};

fn pixel_place(t: Flat) -> PixelPlace {
    PixelPlace {
        a: f64::from(t.sx),
        b: f64::from(t.ky),
        c: f64::from(t.kx),
        d: f64::from(t.sy),
        tx: f64::from(t.tx),
        ty: f64::from(t.ty),
    }
}

#[inline(always)]
fn sample_bilinear(src: &[[u8; 4]], sw: usize, max_x: f32, max_y: f32, last_x: f32, last_y: f32, u: f32, v: f32) -> [f32; 4] {
    let u0 = u - 0.5;
    let v0 = v - 0.5;
    let (x0, x1, fx) = if u0 >= 0. && u0 < max_x {
        let i = u0 as usize;
        (i, i + 1, u0 - i as f32)
    } else {
        let far = (u + 0.5) - (u + 0.5).floor();
        (u0.max(0.).min(last_x) as usize, (u0 + 1.).max(0.).min(last_x) as usize, far)
    };
    let (y0, y1, fy) = if v0 >= 0. && v0 < max_y {
        let i = v0 as usize;
        (i, i + 1, v0 - i as f32)
    } else {
        let far = (v + 0.5) - (v + 0.5).floor();
        (v0.max(0.).min(last_y) as usize, (v0 + 1.).max(0.).min(last_y) as usize, far)
    };
    let r0 = y0 * sw;
    let r1 = y1 * sw;
    let p00 = src[r0 + x0];
    let p10 = src[r0 + x1];
    let p01 = src[r1 + x0];
    let p11 = src[r1 + x1];
    let wx0 = 1. - fx;
    let wy0 = 1. - fy;
    let w00 = wx0 * wy0;
    let w10 = fx * wy0;
    let w01 = wx0 * fy;
    let w11 = fx * fy;
    [
        f32::from(p00[0]) * w00 + f32::from(p10[0]) * w10 + f32::from(p01[0]) * w01 + f32::from(p11[0]) * w11,
        f32::from(p00[1]) * w00 + f32::from(p10[1]) * w10 + f32::from(p01[1]) * w01 + f32::from(p11[1]) * w11,
        f32::from(p00[2]) * w00 + f32::from(p10[2]) * w10 + f32::from(p01[2]) * w01 + f32::from(p11[2]) * w11,
        f32::from(p00[3]) * w00 + f32::from(p10[3]) * w10 + f32::from(p01[3]) * w01 + f32::from(p11[3]) * w11,
    ]
}

#[inline(always)]
fn paint_bilinear_pixel(
    pixel: &mut [u8; 4],
    src: &[[u8; 4]],
    sw: usize,
    last_x: f32,
    last_y: f32,
    from: Flat,
    x: i32,
    y: i32,
    opacity: f32,
    cover_u8: u8,
) {
    if cover_u8 == 0 {
        return;
    }
    let at_x = (x as f32 + 0.5) * from.sx + from.tx;
    let first_x = at_x - 0.5;
    let far_x = (at_x + 0.5) - (at_x + 0.5).floor();
    let c0 = first_x.max(0.).min(last_x) as usize;
    let c1 = (first_x + 1.).max(0.).min(last_x) as usize;
    let at_y = (y as f32 + 0.5) * from.sy + from.ty;
    let first_y = at_y - 0.5;
    let far_y = (at_y + 0.5) - (at_y + 0.5).floor();
    let r0 = first_y.max(0.).min(last_y) as usize;
    let r1 = (first_y + 1.).max(0.).min(last_y) as usize;
    let wx0 = 1. - far_x;
    let wy0 = 1. - far_y;
    let w00 = wx0 * wy0;
    let w10 = far_x * wy0;
    let w01 = wx0 * far_y;
    let w11 = far_x * far_y;
    let p00 = src[r0 * sw + c0];
    let p10 = src[r0 * sw + c1];
    let p01 = src[r1 * sw + c0];
    let p11 = src[r1 * sw + c1];
    let cover = f32::from(cover_u8) / 255.;
    let mut over = [0.0f32; 4];
    for ch in 0..4 {
        let v = (w00 * (f32::from(p00[ch]) * LEVEL)
            + w10 * (f32::from(p10[ch]) * LEVEL)
            + w01 * (f32::from(p01[ch]) * LEVEL)
            + w11 * (f32::from(p11[ch]) * LEVEL))
            * opacity;
        over[ch] = if cover_u8 == 255 { v } else { v * cover };
    }
    if *pixel == [0; 4] {
        for ch in 0..4 {
            let color = over[ch].max(0.).min(1.);
            pixel[ch] = ((color * 255. + WHOLE_FLOATS).to_bits() & 255) as u8;
        }
        return;
    }
    let clear = 1. - over[3];
    for ch in 0..4 {
        let under = f32::from(pixel[ch]) * LEVEL;
        let color = (under * clear + over[ch]).max(0.).min(1.);
        pixel[ch] = ((color * 255. + WHOLE_FLOATS).to_bits() & 255) as u8;
    }
}

#[inline(always)]
fn combine_cover(c: u8, m: Option<u8>) -> u8 {
    match m {
        None | Some(255) => c,
        Some(0) => 0,
        Some(mv) => ((u16::from(c) * u16::from(mv) + 127) / 255) as u8,
    }
}

fn fill_upright_box(
    dst: &mut [[u8; 4]],
    dst_w: usize,
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    from: Flat,
    [x0, y0, x1, y1]: [i32; 4],
    opacity: f32,
    mask: Option<&[u8]>,
) {
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let plan = Bilinear::new(i64::from(x0)..i64::from(x1), i64::from(y0)..i64::from(y1), [sw, sh], [from.sx, from.sy], [from.tx, from.ty]);
    let source = |y: usize| &src[y * sw..][..sw];
    let mut lines = Lines::default();
    let cols = x0 as usize..x1 as usize;
    for y in y0..y1 {
        let base = y as usize * dst_w;
        let covers = mask.map(|m| &m[base + cols.start..base + cols.end]);
        plan.paint(&mut lines, i64::from(y), source, &mut dst[base + cols.start..base + cols.end], opacity, covers);
    }
}

fn paint_upright_runs(
    dst: &mut [[u8; 4]],
    dst_w: usize,
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    from: Flat,
    [x0, y0, x1, y1]: [i32; 4],
    runs: &Runs,
    opacity: f32,
    mask: Option<&[u8]>,
) {
    if x0 >= x1 || y0 >= y1 || runs.is_empty() {
        return;
    }
    let span = (x1 - x0) as usize;
    let plan = Bilinear::new(i64::from(x0)..i64::from(x1), i64::from(y0)..i64::from(y1), [sw, sh], [from.sx, from.sy], [from.tx, from.ty]);
    let source = |y: usize| &src[y * sw..][..sw];
    let mut lines = Lines::default();
    let mut cover = vec![0u8; span];
    for y in y0..y1 {
        let row_runs = runs.row(i64::from(y));
        if row_runs.is_empty() {
            continue;
        }
        cover.fill(0);
        let mut any = false;
        for run in row_runs {
            let s = (run.start.clamp(i64::from(x0), i64::from(x1)) - i64::from(x0)) as usize;
            let e = (run.end.clamp(i64::from(x0), i64::from(x1)) - i64::from(x0)) as usize;
            if s < e {
                let c = round_channel((run.value.clamp(0., 1.) * 255.).min(255.));
                if c > 0 {
                    cover[s..e].fill(c);
                    any = true;
                }
            }
        }
        if !any {
            continue;
        }
        let base = y as usize * dst_w + x0 as usize;
        if let Some(m) = mask {
            let mrow = &m[base..base + span];
            let mut nonzero = false;
            for (c, &mv) in cover.iter_mut().zip(mrow) {
                match mv {
                    0 => *c = 0,
                    255 => nonzero |= *c > 0,
                    mv if *c > 0 => {
                        let v = ((u16::from(*c) * u16::from(mv) + 127) / 255) as u8;
                        *c = v;
                        nonzero |= v > 0;
                    }
                    _ => {}
                }
            }
            if !nonzero {
                continue;
            }
        }
        plan.paint(&mut lines, i64::from(y), source, &mut dst[base..base + span], opacity, Some(&cover));
    }
}

fn paint_upright_rounded_band(
    dst: &mut [[u8; 4]],
    dst_w: usize,
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    from: Flat,
    [dl, dt, dr, db]: [f32; 4],
    radii: [f32; 4],
    [abs_sx, abs_sy]: [f32; 2],
    [x0, y0, x1, y1]: [i32; 4],
    opacity: f32,
    mask: Option<&[u8]>,
) {
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let isotropic = (abs_sx - abs_sy).abs() <= 1e-2 * abs_sx.max(abs_sy);
    if !isotropic {
        let local = [dl / abs_sx, dt / abs_sy, dr / abs_sx, db / abs_sy];
        let place = PixelPlace { a: f64::from(abs_sx), b: 0., c: 0., d: f64::from(abs_sy), tx: 0., ty: 0. };
        let area = Area { columns: i64::from(x0)..i64::from(x1), rows: i64::from(y0)..i64::from(y1) };
        let runs = path_coverage(&rounded_elements(local, radii), false, &place, f64::from(abs_sx.max(abs_sy)), &area);
        paint_upright_runs(dst, dst_w, src, [sw, sh], from, [x0, y0, x1, y1], &runs, opacity, mask);
        return;
    }
    let scale = f64::from((abs_sx + abs_sy) * 0.5);
    let middle = [(f64::from(dl) + f64::from(dr)) * 0.5, (f64::from(dt) + f64::from(db)) * 0.5];
    let outer_size = [f64::from(dr) - f64::from(dl), f64::from(db) - f64::from(dt)];
    let identity = PixelPlace { a: 1., b: 0., c: 0., d: 1., tx: 0., ty: 0. };
    let dev_radii = radii.map(|v| f64::from(v) * scale);
    if dev_radii == [dev_radii[0]; 4] {
        let area = Area { columns: i64::from(x0)..i64::from(x1), rows: i64::from(y0)..i64::from(y1) };
        let outer = Round { middle, size: outer_size, radius: dev_radii[0], corners: [dev_radii[0] > 0.; 4], unit: 1., continuous: false };
        let runs = round_coverage(&area, &identity, &outer, None);
        paint_upright_runs(dst, dst_w, src, [sw, sh], from, [x0, y0, x1, y1], &runs, opacity, mask);
        return;
    }
    let mx = ((middle[0] - 0.5).ceil() as i32).clamp(x0, x1);
    let my = ((middle[1] - 0.5).ceil() as i32).clamp(y0, y1);
    for (ql, qr, qt, qb, corner) in [(x0, mx, y0, my, 0), (mx, x1, y0, my, 1), (x0, mx, my, y1, 3), (mx, x1, my, y1, 2)] {
        if ql >= qr || qt >= qb {
            continue;
        }
        let area = Area { columns: i64::from(ql)..i64::from(qr), rows: i64::from(qt)..i64::from(qb) };
        let radius = dev_radii[corner];
        let outer = Round { middle, size: outer_size, radius, corners: [radius > 0.; 4], unit: 1., continuous: false };
        let runs = round_coverage(&area, &identity, &outer, None);
        paint_upright_runs(dst, dst_w, src, [sw, sh], from, [ql, qt, qr, qb], &runs, opacity, mask);
    }
}

fn paint_rect_row_partial(
    dst: &mut [[u8; 4]],
    dst_w: usize,
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    from: Flat,
    y: i32,
    [x0, x1]: [i32; 2],
    [dl, dr]: [f32; 2],
    cov_y: f32,
    opacity: f32,
    mask: Option<&[u8]>,
) {
    if x0 >= x1 || !(cov_y > 0.) {
        return;
    }
    let span = (x1 - x0) as usize;
    let mut cover = vec![0u8; span];
    if span == 1 {
        let cov_x = (((x0 + 1) as f32).min(dr) - (x0 as f32).max(dl)).clamp(0., 1.);
        cover[0] = round_channel((cov_x * cov_y * 255.).min(255.));
    } else {
        let cov_l = ((x0 + 1) as f32 - dl).clamp(0., 1.) * cov_y;
        let mid = round_channel((cov_y * 255.).min(255.));
        let cov_r = (dr - (x1 - 1) as f32).clamp(0., 1.) * cov_y;
        cover[0] = round_channel((cov_l * 255.).min(255.));
        cover[1..span - 1].fill(mid);
        cover[span - 1] = round_channel((cov_r * 255.).min(255.));
    }
    let base = y as usize * dst_w + x0 as usize;
    if let Some(m) = mask {
        let mrow = &m[base..base + span];
        for (c, &mv) in cover.iter_mut().zip(mrow) {
            *c = combine_cover(*c, Some(mv));
        }
    }
    let plan = Bilinear::new(i64::from(x0)..i64::from(x1), i64::from(y)..i64::from(y + 1), [sw, sh], [from.sx, from.sy], [from.tx, from.ty]);
    let source = |r: usize| &src[r * sw..][..sw];
    let mut lines = Lines::default();
    plan.paint(&mut lines, i64::from(y), source, &mut dst[base..base + span], opacity, Some(&cover));
}

fn stamp_upright(
    dst: &mut [[u8; 4]],
    [dw, dh]: [usize; 2],
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    from: Flat,
    [dl, dt, dr, db]: [f32; 4],
    radii: [f32; 4],
    [abs_sx, abs_sy]: [f32; 2],
    opacity: f32,
    mask: Option<&[u8]>,
    cells: &[[i32; 4]],
) {
    if !(dl < dr && dt < db) || !dl.is_finite() || !dt.is_finite() || !dr.is_finite() || !db.is_finite() {
        return;
    }
    let bx0 = (dl.floor() as i32).clamp(0, dw as i32);
    let by0 = (dt.floor() as i32).clamp(0, dh as i32);
    let bx1 = (dr.ceil() as i32).clamp(0, dw as i32);
    let by1 = (db.ceil() as i32).clamp(0, dh as i32);
    if bx0 >= bx1 || by0 >= by1 {
        return;
    }
    let last_x = (sw as f32).next_down();
    let last_y = (sh as f32).next_down();
    let has_radii = radii.iter().any(|&r| r > 0.);
    let top_rad = radii[0].max(radii[1]) * abs_sy;
    let bot_rad = radii[2].max(radii[3]) * abs_sy;
    let whole = [[bx0, by0, bx1, by1]];
    let boxes = if cells.is_empty() { &whole[..] } else { cells };
    for &[cl, ct, cr, cb] in boxes {
        let x0 = cl.max(bx0);
        let y0 = ct.max(by0);
        let x1 = cr.min(bx1);
        let y1 = cb.min(by1);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let ix0 = (dl.ceil() as i32).clamp(x0, x1);
        let ix1 = (dr.floor() as i32).clamp(ix0, x1);
        let iy0 = (dt.ceil() as i32).clamp(y0, y1);
        let iy1 = (db.floor() as i32).clamp(iy0, y1);
        if !has_radii {
            if x0 == ix0 && x1 == ix1 && y0 == iy0 && y1 == iy1 {
                fill_upright_box(dst, dw, src, [sw, sh], from, [x0, y0, x1, y1], opacity, mask);
                continue;
            }
            for y in y0..iy0 {
                let cov_y = (((y + 1) as f32).min(db) - (y as f32).max(dt)).clamp(0., 1.);
                paint_rect_row_partial(dst, dw, src, [sw, sh], from, y, [x0, x1], [dl, dr], cov_y, opacity, mask);
            }
            if iy0 < iy1 {
                if ix0 < ix1 {
                    fill_upright_box(dst, dw, src, [sw, sh], from, [ix0, iy0, ix1, iy1], opacity, mask);
                }
                if x0 < ix0 || ix1 < x1 {
                    for y in iy0..iy1 {
                        let base = y as usize * dw;
                        for x in x0..ix0 {
                            let cov_x = (((x + 1) as f32).min(dr) - (x as f32).max(dl)).clamp(0., 1.);
                            let c = combine_cover(round_channel((cov_x * 255.).min(255.)), mask.map(|m| m[base + x as usize]));
                            paint_bilinear_pixel(&mut dst[base + x as usize], src, sw, last_x, last_y, from, x, y, opacity, c);
                        }
                        for x in ix1..x1 {
                            let cov_x = (((x + 1) as f32).min(dr) - (x as f32).max(dl)).clamp(0., 1.);
                            let c = combine_cover(round_channel((cov_x * 255.).min(255.)), mask.map(|m| m[base + x as usize]));
                            paint_bilinear_pixel(&mut dst[base + x as usize], src, sw, last_x, last_y, from, x, y, opacity, c);
                        }
                    }
                }
            }
            for y in iy1..y1 {
                let cov_y = (((y + 1) as f32).min(db) - (y as f32).max(dt)).clamp(0., 1.);
                paint_rect_row_partial(dst, dw, src, [sw, sh], from, y, [x0, x1], [dl, dr], cov_y, opacity, mask);
            }
            continue;
        }
        let top_cut = ((dt + top_rad).ceil() as i32).clamp(iy0, y1);
        let bot_cut = ((db - bot_rad).floor() as i32).clamp(top_cut, iy1.max(top_cut));
        if dr - dl < 1. || top_cut >= bot_cut {
            paint_upright_rounded_band(dst, dw, src, [sw, sh], from, [dl, dt, dr, db], radii, [abs_sx, abs_sy], [x0, y0, x1, y1], opacity, mask);
            continue;
        }
        if y0 < top_cut {
            paint_upright_rounded_band(dst, dw, src, [sw, sh], from, [dl, dt, dr, db], radii, [abs_sx, abs_sy], [x0, y0, x1, top_cut], opacity, mask);
        }
        if ix0 < ix1 {
            fill_upright_box(dst, dw, src, [sw, sh], from, [ix0, top_cut, ix1, bot_cut], opacity, mask);
        }
        if x0 < ix0 || ix1 < x1 {
            for y in top_cut..bot_cut {
                let base = y as usize * dw;
                for x in x0..ix0 {
                    let cov_x = (((x + 1) as f32).min(dr) - (x as f32).max(dl)).clamp(0., 1.);
                    let c = combine_cover(round_channel((cov_x * 255.).min(255.)), mask.map(|m| m[base + x as usize]));
                    paint_bilinear_pixel(&mut dst[base + x as usize], src, sw, last_x, last_y, from, x, y, opacity, c);
                }
                for x in ix1..x1 {
                    let cov_x = (((x + 1) as f32).min(dr) - (x as f32).max(dl)).clamp(0., 1.);
                    let c = combine_cover(round_channel((cov_x * 255.).min(255.)), mask.map(|m| m[base + x as usize]));
                    paint_bilinear_pixel(&mut dst[base + x as usize], src, sw, last_x, last_y, from, x, y, opacity, c);
                }
            }
        }
        if bot_cut < y1 {
            paint_upright_rounded_band(dst, dw, src, [sw, sh], from, [dl, dt, dr, db], radii, [abs_sx, abs_sy], [x0, bot_cut, x1, y1], opacity, mask);
        }
    }
}

fn stamp_affine_runs(
    dst: &mut [[u8; 4]],
    [dw, dh]: [usize; 2],
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    from: Flat,
    runs: &Runs,
    opacity: f32,
    mask: Option<&[u8]>,
    cells: &[[i32; 4]],
) {
    if runs.is_empty() {
        return;
    }
    let last_x = (sw as f32).next_down();
    let last_y = (sh as f32).next_down();
    let max_x = (sw - 1) as f32;
    let max_y = (sh - 1) as f32;
    let all = [[0, 0, dw as i32, dh as i32]];
    let boxes = if cells.is_empty() { &all[..] } else { cells };
    let rows = runs.rows();
    for &[cl, ct, cr, cb] in boxes {
        let bx0 = cl.clamp(0, dw as i32) as i64;
        let bx1 = cr.clamp(0, dw as i32) as i64;
        let r0 = rows.start.max(i64::from(ct.max(0)));
        let r1 = rows.end.min(i64::from(cb.min(dh as i32)));
        if bx0 >= bx1 || r0 >= r1 {
            continue;
        }
        for row in r0..r1 {
            let row_runs = runs.row(row);
            if row_runs.is_empty() {
                continue;
            }
            let y_mid = row as f32 + 0.5;
            let row_u = y_mid * from.kx + from.tx;
            let row_v = y_mid * from.sy + from.ty;
            let row_base = row as usize * dw;
            let dst_row = &mut dst[row_base..row_base + dw];
            let mask_row = mask.map(|m| &m[row_base..row_base + dw]);
            for run in row_runs {
                let start = run.start.clamp(bx0, bx1) as usize;
                let end = run.end.clamp(bx0, bx1) as usize;
                if start >= end {
                    continue;
                }
                let eff = run.value * opacity;
                if !(eff > 0.) {
                    continue;
                }
                match mask_row {
                    None if eff >= 1. => {
                        for x in start..end {
                            let xf = x as f32 + 0.5;
                            let over = sample_bilinear(src, sw, max_x, max_y, last_x, last_y, xf * from.sx + row_u, xf * from.ky + row_v);
                            let pixel = &mut dst_row[x];
                            if over[3] >= 254.999 || *pixel == [0; 4] {
                                *pixel = over.map(round_channel);
                            } else if over[3] > 0. {
                                let inv = 1. - over[3] * LEVEL;
                                pixel[0] = round_channel((over[0] + f32::from(pixel[0]) * inv).min(255.));
                                pixel[1] = round_channel((over[1] + f32::from(pixel[1]) * inv).min(255.));
                                pixel[2] = round_channel((over[2] + f32::from(pixel[2]) * inv).min(255.));
                                pixel[3] = round_channel((over[3] + f32::from(pixel[3]) * inv).min(255.));
                            }
                        }
                    }
                    None => {
                        for x in start..end {
                            let xf = x as f32 + 0.5;
                            let over = sample_bilinear(src, sw, max_x, max_y, last_x, last_y, xf * from.sx + row_u, xf * from.ky + row_v);
                            let oa = over[3] * eff;
                            if !(oa > 0.) {
                                continue;
                            }
                            let pixel = &mut dst_row[x];
                            if *pixel == [0; 4] {
                                *pixel = over.map(|c| round_channel((c * eff).min(255.)));
                            } else {
                                let inv = 1. - oa * LEVEL;
                                pixel[0] = round_channel((over[0] * eff + f32::from(pixel[0]) * inv).min(255.));
                                pixel[1] = round_channel((over[1] * eff + f32::from(pixel[1]) * inv).min(255.));
                                pixel[2] = round_channel((over[2] * eff + f32::from(pixel[2]) * inv).min(255.));
                                pixel[3] = round_channel((oa + f32::from(pixel[3]) * inv).min(255.));
                            }
                        }
                    }
                    Some(mrow) => {
                        for x in start..end {
                            let mv = mrow[x];
                            if mv == 0 {
                                continue;
                            }
                            let scale = if mv == 255 { eff } else { eff * BYTE_PART[usize::from(mv)] };
                            let xf = x as f32 + 0.5;
                            let over = sample_bilinear(src, sw, max_x, max_y, last_x, last_y, xf * from.sx + row_u, xf * from.ky + row_v);
                            let oa = over[3] * scale;
                            if !(oa > 0.) {
                                continue;
                            }
                            let pixel = &mut dst_row[x];
                            if scale >= 1. && (over[3] >= 254.999 || *pixel == [0; 4]) {
                                *pixel = over.map(round_channel);
                            } else if *pixel == [0; 4] {
                                *pixel = over.map(|c| round_channel((c * scale).min(255.)));
                            } else {
                                let inv = 1. - oa * LEVEL;
                                pixel[0] = round_channel((over[0] * scale + f32::from(pixel[0]) * inv).min(255.));
                                pixel[1] = round_channel((over[1] * scale + f32::from(pixel[1]) * inv).min(255.));
                                pixel[2] = round_channel((over[2] * scale + f32::from(pixel[2]) * inv).min(255.));
                                pixel[3] = round_channel((oa + f32::from(pixel[3]) * inv).min(255.));
                            }
                        }
                    }
                }
            }
        }
    }
}

fn stamp_affine_elements(
    dst: &mut [[u8; 4]],
    [dw, dh]: [usize; 2],
    src: &[[u8; 4]],
    [sw, sh]: [usize; 2],
    place: Flat,
    elements: &[Element],
    clip_view: Flat,
    [cl, ct, cr, cb]: [f32; 4],
    opacity: f32,
    mask: Option<&[u8]>,
    cells: &[[i32; 4]],
) {
    let Some(from) = place.invert() else { return };
    let corners = [[cl, ct], [cr, ct], [cr, cb], [cl, cb]]
        .map(|[x, y]| [clip_view.sx * x + clip_view.kx * y + clip_view.tx, clip_view.ky * x + clip_view.sy * y + clip_view.ty]);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for [x, y] in corners {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let x0 = ((min_x.floor() as i64) - 1).clamp(0, dw as i64);
    let y0 = ((min_y.floor() as i64) - 1).clamp(0, dh as i64);
    let x1 = ((max_x.ceil() as i64) + 1).clamp(x0, dw as i64);
    let y1 = ((max_y.ceil() as i64) + 1).clamp(y0, dh as i64);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let unit = f64::from(clip_view.sx.hypot(clip_view.ky).max(clip_view.kx.hypot(clip_view.sy)));
    let runs = path_coverage(elements, false, &pixel_place(clip_view), unit, &Area { columns: x0..x1, rows: y0..y1 });
    stamp_affine_runs(dst, [dw, dh], src, [sw, sh], from, &runs, opacity, mask, cells);
}

pub(super) fn stamp_rect(
    dst: &mut [[u8; 4]],
    dst_size: [usize; 2],
    src: &[[u8; 4]],
    src_size: [usize; 2],
    [l, t, r, b]: [f32; 4],
    area: [f32; 4],
    radii: [f32; 4],
    opacity: f32,
    view: Flat,
    mask: Option<&[u8]>,
    cells: &[[i32; 4]],
) {
    if !(opacity > 0.) || src_size[0] == 0 || src_size[1] == 0 || dst_size[0] == 0 || dst_size[1] == 0 || r == l || b == t || area[2] == area[0] || area[3] == area[1] {
        return;
    }
    let across = (r - l) / src_size[0] as f32;
    let down = (b - t) / src_size[1] as f32;
    let place = Flat::from_row(across, 0., 0., down, l, t).post_concat(view);
    if place.kx == 0. && place.ky == 0. && view.kx == 0. && view.ky == 0. {
        let Some(from) = place.invert() else { return };
        let reversed = area[2] < area[0] || area[3] < area[1];
        let [al, at, ar, ab] = [area[0].min(area[2]), area[1].min(area[3]), area[0].max(area[2]), area[1].max(area[3])];
        let most = ((ar - al).min(ab - at) / 2.).max(0.);
        let mut rad = if reversed { [0.; 4] } else { radii.map(|v| v.clamp(0., most)) };
        let x_a = al * view.sx + view.tx;
        let x_b = ar * view.sx + view.tx;
        let y_a = at * view.sy + view.ty;
        let y_b = ab * view.sy + view.ty;
        let [dl, dr] = if x_a <= x_b {
            [x_a, x_b]
        } else {
            rad = [rad[1], rad[0], rad[3], rad[2]];
            [x_b, x_a]
        };
        let [dt, db] = if y_a <= y_b {
            [y_a, y_b]
        } else {
            rad = [rad[3], rad[2], rad[1], rad[0]];
            [y_b, y_a]
        };
        stamp_upright(dst, dst_size, src, src_size, from, [dl, dt, dr, db], rad, [view.sx.abs(), view.sy.abs()], opacity, mask, cells);
        return;
    }
    let elements = rounded_elements(area, radii);
    stamp_affine_elements(dst, dst_size, src, src_size, place, &elements, view, area, opacity, mask, cells);
}

pub(super) fn stamp_transformed(
    dst: &mut [[u8; 4]],
    dst_size: [usize; 2],
    src: &[[u8; 4]],
    src_size: [usize; 2],
    place: Flat,
    opacity: f32,
    mask: Option<&[u8]>,
) {
    if !(opacity > 0.) || src_size[0] == 0 || src_size[1] == 0 || dst_size[0] == 0 || dst_size[1] == 0 {
        return;
    }
    if place.kx == 0. && place.ky == 0. {
        let Some(from) = place.invert() else { return };
        let x_a = place.tx;
        let x_b = place.sx * src_size[0] as f32 + place.tx;
        let y_a = place.ty;
        let y_b = place.sy * src_size[1] as f32 + place.ty;
        let [dl, dr] = if x_a <= x_b { [x_a, x_b] } else { [x_b, x_a] };
        let [dt, db] = if y_a <= y_b { [y_a, y_b] } else { [y_b, y_a] };
        stamp_upright(dst, dst_size, src, src_size, from, [dl, dt, dr, db], [0.; 4], [1., 1.], opacity, mask, &[]);
        return;
    }
    let rect = [0., 0., src_size[0] as f32, src_size[1] as f32];
    let elements = rounded_elements(rect, [0.; 4]);
    stamp_affine_elements(dst, dst_size, src, src_size, place, &elements, place, rect, opacity, mask, &[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::stamp;
    use loom_render::pixels::{AlphaMask, bilinear::{Colors, LANES, LEVEL as BILINEAR_LEVEL, blend_opaque}};
    use std::array;
    use tiny_skia::{IntSize, Pixmap, Transform};

    struct Random(u32);

    impl Random {
        fn below(&mut self, count: u32) -> u32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) % count
        }

        fn between(&mut self, low: f32, high: f32) -> f32 {
            low + (high - low) * self.below(1 << 16) as f32 / 65_536.
        }

        fn pick<T: Copy>(&mut self, values: &[T]) -> T {
            values[self.below(values.len() as u32) as usize]
        }

        fn picture(&mut self, width: u32, height: u32) -> Pixmap {
            let opaque = self.below(2) == 0;
            let gray = self.below(4) == 0;
            let pixels = (0..width * height).flat_map(|_| {
                let alpha = if opaque { 255 } else { self.below(256) };
                let color = [(); 3].map(|()| if gray { 0 } else { self.below(alpha + 1) as u8 });
                [color[0], color[1], color[2], alpha as u8]
            }).collect();
            Pixmap::from_vec(pixels, IntSize::from_wh(width, height).unwrap()).unwrap()
        }
    }

    fn reference(map: &mut Pixmap, picture: &Pixmap, [l, t, r, b]: [f32; 4], area: [f32; 4], radii: [f32; 4], opacity: f32, view: Flat, mask: Option<&[u8]>) {
        let [dw, dh] = [map.width() as usize, map.height() as usize];
        let [sw, sh] = [picture.width() as usize, picture.height() as usize];
        if !(opacity > 0.) || sw == 0 || sh == 0 || r == l || b == t || area[2] == area[0] || area[3] == area[1] {
            return;
        }
        let place = Flat::from_row((r - l) / sw as f32, 0., 0., (b - t) / sh as f32, l, t).post_concat(view);
        let Some(from) = place.invert() else { return };
        let dst = map.data_mut().as_chunks_mut::<4>().0;
        let src = picture.data().as_chunks::<4>().0;
        if place.kx == 0. && place.ky == 0. && view.kx == 0. && view.ky == 0. {
            let reversed = area[2] < area[0] || area[3] < area[1];
            let [al, at, ar, ab] = [area[0].min(area[2]), area[1].min(area[3]), area[0].max(area[2]), area[1].max(area[3])];
            let most = ((ar - al).min(ab - at) / 2.).max(0.);
            let mut rad = if reversed { [0.; 4] } else { radii.map(|v| v.clamp(0., most)) };
            let x_a = al * view.sx + view.tx;
            let x_b = ar * view.sx + view.tx;
            let y_a = at * view.sy + view.ty;
            let y_b = ab * view.sy + view.ty;
            let [dl, dr] = if x_a <= x_b {
                [x_a, x_b]
            } else {
                rad = [rad[1], rad[0], rad[3], rad[2]];
                [x_b, x_a]
            };
            let [dt, db] = if y_a <= y_b {
                [y_a, y_b]
            } else {
                rad = [rad[3], rad[2], rad[1], rad[0]];
                [y_b, y_a]
            };
            if rad.iter().any(|&v| v > 0.) {
                paint_upright_rounded_band(dst, dw, src, [sw, sh], from, [dl, dt, dr, db], rad, [view.sx.abs(), view.sy.abs()], [0, 0, dw as i32, dh as i32], opacity, mask);
            } else {
                let mut cover = AlphaMask::filled(dw, dh).unwrap();
                cover.intersect_rect(dl, dt, dr, db);
                if let Some(m) = mask {
                    for (c, &mv) in cover.data_mut().iter_mut().zip(m) {
                        *c = combine_cover(*c, Some(mv));
                    }
                }
                let plan = Bilinear::new(0..dw as i64, 0..dh as i64, [sw, sh], [from.sx, from.sy], [from.tx, from.ty]);
                let source = |y: usize| &src[y * sw..][..sw];
                let mut lines = Lines::default();
                for y in 0..dh {
                    let row = y * dw;
                    plan.paint(&mut lines, y as i64, source, &mut dst[row..row + dw], opacity, Some(&cover.data()[row..row + dw]));
                }
            }
            return;
        }
        let elements = rounded_elements(area, radii);
        stamp_affine_elements(dst, [dw, dh], src, [sw, sh], place, &elements, view, area, opacity, mask, &[]);
    }

    #[test]
    fn random_pictures_are_stretched_to_the_same_bytes() {
        let mut random = Random(11);
        for round in 0..3000 {
            let size = [(); 2].map(|()| 1 + random.below(90));
            let sides = [(); 2].map(|()| { let most = random.pick(&[1, 3, 20, 200]); 1 + random.below(most) });
            let picture = random.picture(sides[0], sides[1]);
            let scale = random.pick(&[1., 0.755, 2., 0.3, 1.25]);
            let (dx, dy) = (random.pick(&[3., -7.3, 0.25]), random.pick(&[-20., 1.7]));
            let view = random.pick(&[
                Transform::from_scale(scale, scale),
                Transform::from_row(scale, 0., 0., scale, dx, dy),
                Transform::from_row(scale, 0.2, -0.3, scale, 4., 5.),
                Transform::from_row(-scale, 0., 0., scale, 60., 0.),
                Transform::identity(),
            ]);
            let view_flat = Flat::from_row(view.sx, view.ky, view.kx, view.sy, view.tx, view.ty);
            let (x, y) = (random.between(-60., 60.), random.between(-60., 60.));
            let stretched = random.pick(&[4., 90., 300., 6000.]);
            let place = match random.below(6) {
                0 => [x.round(), y.round(), x.round() + sides[0] as f32, y.round() + sides[1] as f32],
                1 => [x, y, x + sides[0] as f32, y + sides[1] as f32],
                2 => [x.round(), y.round(), x.round() + 64., y.round() + 32.],
                _ => [x, y, x + random.between(0.5, stretched), y + random.between(0.5, stretched)],
            };
            let area = if random.below(2) == 0 { place } else {
                [place[0] + random.between(0., 9.), place[1] + random.between(0., 9.), place[2] - random.between(-5., 9.), place[3] - random.between(-5., 9.)]
            };
            let radii = if random.below(2) == 0 { [0.; 4] } else { [(); 4].map(|()| random.between(0., 40.)) };
            let opacity = if random.below(2) == 0 { 1. } else { random.between(0., 1.) };
            let mask = (random.below(2) == 0).then(|| {
                let mut mask = AlphaMask::filled(size[0] as usize, size[1] as usize).unwrap();
                let (l, t) = (random.between(-9., 50.), random.between(-9., 50.));
                mask.intersect_rect(l, t, l + random.between(1., 90.), t + random.between(1., 90.));
                mask
            });
            let mut expected = random.picture(size[0], size[1]);
            let mut made = expected.clone();
            reference(&mut expected, &picture, place, area, radii, opacity, view_flat, mask.as_ref().map(AlphaMask::data));
            stamp(&mut made, &picture, place, area, radii, opacity, view, mask.as_ref().map(AlphaMask::data), &[]);
            assert!(made == expected, "{round} {size:?} {sides:?} {place:?} {area:?} {radii:?} {opacity} {view:?} {}", mask.is_some());
        }
    }

    #[test]
    fn a_picture_is_stretched_only_where_it_is_asked_for() {
        let mut random = Random(5);
        for round in 0..400 {
            let picture = random.picture(17, 23);
            let place = [random.between(-20., 10.), random.between(-20., 10.), random.between(80., 300.), random.between(80., 300.)];
            let radii = if round % 2 == 0 { [0.; 4] } else { [random.between(0., 30.); 4] };
            let opacity = if round % 3 == 0 { 1. } else { random.between(0., 1.) };
            let mask = (round % 5 == 0).then(|| {
                let mut mask = AlphaMask::filled(90, 70).unwrap();
                mask.intersect_rect(7.5, 9.25, 60., 66.);
                mask
            });
            let under = random.picture(90, 70);
            let draw = |cells: &[[i32; 4]]| {
                let mut map = under.clone();
                stamp(&mut map, &picture, place, place, radii, opacity, Transform::identity(), mask.as_ref().map(AlphaMask::data), cells);
                map
            };
            let [left, top] = [random.below(40) as i32, random.below(30) as i32];
            let cells = [[left, top, left + 1 + random.below(20) as i32, top + 1 + random.below(15) as i32], [70, 50, 95, 80]];
            let (whole, made) = (draw(&[]), draw(&cells));
            let holds = |x: i32, y: i32| cells.iter().any(|[l, t, r, b]| (*l..*r).contains(&x) && (*t..*b).contains(&y));
            let pixels = |map: &Pixmap, x: i32, y: i32| map.pixels()[(y * 90 + x) as usize];
            for (x, y) in (0..70).flat_map(|y| (0..90).map(move |x| (x, y))) {
                assert!(!holds(x, y) || pixels(&whole, x, y) == pixels(&made, x, y), "{round} {x} {y}");
            }
            assert_eq!(pixels(&under, 45, 48), pixels(&made, 45, 48));
        }
    }

    #[test]
    fn opaque_rows_keep_the_trace_of_the_target_that_rounded_weights_leave() {
        for (across, down, colors, under, expected) in [
            ([0.80656433, 0.19343567], [0.8027649, 0.1972351], [131, 169, 209, 136], 241, 150),
            ([0.9915085, 0.008491516], [0.67736816, 0.32263184], [13, 35, 66, 166], 151, 31),
        ] {
            let sides = |colors: &[u32]| -> [Colors; 2] {
                array::from_fn(|side| array::from_fn(|channel| [if channel == 3 { 1. } else { colors[side] as f32 * BILINEAR_LEVEL }; LANES]))
            };
            let (above, below) = (sides(&colors[..2]), sides(&colors[2..]));
            let mut pixels = [[under, under, under, 255]; LANES];
            blend_opaque(&mut pixels, [&above, &below], &across.map(|weight| [weight; LANES]), down);
            assert_eq!(pixels, [[expected, expected, expected, 255]; LANES]);
        }
    }

    #[test]
    fn upright_and_rotated_stamps_handle_edge_sizes() {
        let picture = Random(3).picture(14, 18);
        for (size, view, place, radii) in [
            ([200u32, 100], Flat::identity(), [-10.5f32, 20.5, 139.5, 80.5], [0.; 4]),
            ([200, 100], Flat::identity(), [5., 5., 19., 23.], [4.; 4]),
            ([200, 100], Flat::from_row(1., 0.1, -0.1, 1., 10., 10.), [0., 0., 40., 30.], [6.; 4]),
            ([9000, 2], Flat::identity(), [0., 0., 9000., 2.], [0.; 4]),
        ] {
            let mut expected = Pixmap::new(size[0], size[1]).unwrap();
            let mut made = Pixmap::new(size[0], size[1]).unwrap();
            reference(&mut expected, &picture, place, place, radii, 1., view, None);
            stamp(&mut made, &picture, place, place, radii, 1., Transform::from_row(view.sx, view.ky, view.kx, view.sy, view.tx, view.ty), None, &[]);
            assert_eq!(made.data(), expected.data(), "{size:?} {view:?}");
        }
    }
}
