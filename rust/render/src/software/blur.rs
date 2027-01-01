use crate::{Frame, geometry::Edges, list::Error, picture_layer::PictureLayer};
use loom_pixels::{Area, Image, bytes, bytes_into, convolve, floats, kernel, polygon_coverage, share, workers};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChannelMode {
    Rgba,
    AlphaOnly,
    Uniform,
}

pub(super) struct BlurOptions {
    pub interpolate: bool,
    pub mode: ChannelMode,
    pub alpha_scale: f32,
}

struct Convolution<'a> {
    h_cols: &'a Range<i64>,
    out_cols: &'a Range<i64>,
    drawn_rows: &'a Range<i64>,
    out_rows: &'a Range<i64>,
    across: &'a [f32],
    down: &'a [f32],
}

pub(super) struct Soft {
    bgra: Vec<u8>,
    size: [usize; 2],
    area: Area,
    pub frame: Frame,
}

pub(super) fn axis_sigma(whole: &Range<i64>, sigma: f32, scale: f64) -> f32 {
    let size = (whole.end - whole.start) as f64;
    let side = ((size / scale) * scale).ceil().max(1.) as f32;
    sigma * scale as f32 * size as f32 / side
}

pub(super) fn axis_kernel(whole: &Range<i64>, sigma: f32, scale: f64) -> Vec<f32> {
    kernel(axis_sigma(whole, sigma, scale))
}

#[inline(always)]
fn round_byte(color: f32) -> u8 {
    const WHOLE: f32 = 12_582_912.0;
    let value = color * 255.0;
    let below = if value < 255.0 { value } else { 255.0 };
    let inside = if below >= 0.0 { below } else { 0.0 };
    if cfg!(target_arch = "aarch64") {
        inside.round() as i32 as u8
    } else {
        let near = inside + WHOLE;
        near.to_bits()
            .wrapping_add(u32::from(inside - (near - WHOLE) >= 0.5)) as u8
    }
}

struct RowDedup {
    unique_rows: Vec<i64>,
    row_map: Vec<usize>,
    run_len: Vec<usize>,
}

fn dedup_rows(
    layer: &PictureLayer,
    drawn_rows: &Range<i64>,
    read_start: i64,
    read_count: usize,
    max_unique: usize,
) -> Option<RowDedup> {
    let layer_whole = layer.area();
    let layer_stride = (layer_whole.columns.end - layer_whole.columns.start) as usize * 4;
    let layer_bgra = layer.bgra();
    let read_off = (read_start - layer_whole.columns.start).max(0) as usize * 4;
    let read_bytes = read_count * 4;
    let drawn_height = (drawn_rows.end - drawn_rows.start) as usize;
    let mut unique_rows = Vec::with_capacity(drawn_height.min(64));
    let mut row_map = Vec::with_capacity(drawn_height);
    let mut run_len = Vec::with_capacity(drawn_height);
    let slice_at = |y: i64| -> Option<&[u8]> {
        if read_bytes == 0 || y < layer_whole.rows.start || y >= layer_whole.rows.end {
            None
        } else {
            let start = (y - layer_whole.rows.start) as usize * layer_stride + read_off;
            Some(&layer_bgra[start..start + read_bytes])
        }
    };
    let mut prev: Option<Option<&[u8]>> = None;
    let mut cur_id = 0usize;
    let mut cur_run = 0usize;
    for y in drawn_rows.clone() {
        let cur = slice_at(y);
        if prev == Some(cur) {
            cur_run += 1;
            row_map.push(cur_id);
            run_len.push(cur_run);
        } else {
            if unique_rows.len() >= max_unique {
                return None;
            }
            cur_id = unique_rows.len();
            unique_rows.push(y);
            cur_run = 1;
            row_map.push(cur_id);
            run_len.push(1);
            prev = Some(cur);
        }
    }
    Some(RowDedup {
        unique_rows,
        row_map,
        run_len,
    })
}

const SINGLE_LANES: usize = 16;

fn convolve_1ch_strip(mut strip: &mut [[f32; SINGLE_LANES]], length: usize, weights: &[f32]) {
    for _ in 0..length / 4 {
        let mut sums = [[0.0_f32; SINGLE_LANES]; 4];
        for (blocks, &weight) in strip.windows(4).zip(weights) {
            for (sum, block) in sums.iter_mut().zip(blocks) {
                for (s, &v) in sum.iter_mut().zip(block) {
                    *s += v * weight;
                }
            }
        }
        strip[..4].copy_from_slice(&sums);
        strip = &mut strip[4..];
    }
    for _ in 0..length % 4 {
        let mut sum = [0.0_f32; SINGLE_LANES];
        for (block, &weight) in strip.iter().zip(weights) {
            for (s, &v) in sum.iter_mut().zip(block) {
                *s += v * weight;
            }
        }
        strip[0] = sum;
        strip = &mut strip[1..];
    }
}

fn convolve_single_channel(
    layer: &PictureLayer,
    pass: Convolution<'_>,
    mode: ChannelMode,
    alpha_scale: f32,
) -> Vec<u8> {
    let Convolution { h_cols, out_cols, drawn_rows, out_rows, across, down } = pass;
    let layer_whole = layer.area();
    let layer_stride = (layer_whole.columns.end - layer_whole.columns.start) as usize * 4;
    let layer_bgra = layer.bgra();
    let h_width = (h_cols.end - h_cols.start) as usize;
    let out_width = (out_cols.end - out_cols.start) as usize;
    let out_height = (out_rows.end - out_rows.start) as usize;
    let col_offset = (out_cols.start - h_cols.start) as usize;
    let read_start = h_cols.start.max(layer_whole.columns.start);
    let read_end = h_cols.end.min(layer_whole.columns.end);
    let read_count = (read_end - read_start).max(0) as usize;
    let read_h_offset = (read_start - h_cols.start) as usize;
    let read_layer_offset = (read_start - layer_whole.columns.start).max(0) as usize * 4;
    let reach_x = across.len() / 2;
    let reach_y = down.len() / 2;
    let dedup = dedup_rows(layer, drawn_rows, read_start, read_count, usize::MAX).unwrap();
    let unique_count = dedup.unique_rows.len();
    let mut v_buf = vec![0.0_f32; unique_count * out_width];
    let h_work = unique_count
        .saturating_mul(h_width)
        .saturating_mul(2 + across.len() / 8);
    let h_workers = workers(h_work, unique_count.div_ceil(SINGLE_LANES));
    let h_chunk_rows = unique_count
        .div_ceil(SINGLE_LANES)
        .div_ceil(h_workers)
        .max(1)
        * SINGLE_LANES;
    let do_h = across.len() > 1;
    let scale_alpha = alpha_scale != 1.0;
    share(
        v_buf.chunks_mut(h_chunk_rows * out_width).enumerate(),
        h_workers,
        |(part_idx, v_part)| {
            let base_idx = part_idx * h_chunk_rows;
            let part_rows = v_part.len() / out_width;
            if !do_h {
                for r in 0..part_rows {
                    let y = dedup.unique_rows[base_idx + r];
                    if y < layer_whole.rows.start || y >= layer_whole.rows.end {
                        continue;
                    }
                    let src_row_start = (y - layer_whole.rows.start) as usize * layer_stride;
                    let src_row = &layer_bgra[src_row_start..src_row_start + layer_stride];
                    let dst_row = &mut v_part[r * out_width..(r + 1) * out_width];
                    let copy_start = out_cols.start.max(layer_whole.columns.start);
                    let copy_end = out_cols.end.min(layer_whole.columns.end);
                    if copy_start < copy_end {
                        let count = (copy_end - copy_start) as usize;
                        let dst_off = (copy_start - out_cols.start) as usize;
                        let src_off = (copy_start - layer_whole.columns.start) as usize * 4;
                        let src_px = src_row[src_off..src_off + count * 4].as_chunks::<4>().0;
                        if scale_alpha {
                            for (dst, px) in dst_row[dst_off..dst_off + count].iter_mut().zip(src_px)
                            {
                                *dst = (f32::from(px[3]) / 255.0) * alpha_scale;
                            }
                        } else {
                            for (dst, px) in dst_row[dst_off..dst_off + count].iter_mut().zip(src_px)
                            {
                                *dst = f32::from(px[3]) / 255.0;
                            }
                        }
                    }
                }
                return;
            }
            let mut strip = vec![[0.0_f32; SINGLE_LANES]; reach_x + h_width + reach_x];
            let full_read = read_count == h_width && read_h_offset == 0;
            for (chunk_idx, v_chunk) in v_part.chunks_mut(SINGLE_LANES * out_width).enumerate() {
                let lanes = v_chunk.len() / out_width;
                let chunk_u0 = base_idx + chunk_idx * SINGLE_LANES;
                if full_read && lanes == SINGLE_LANES {
                    strip[..reach_x].fill([0.0; SINGLE_LANES]);
                    strip[reach_x + h_width..].fill([0.0; SINGLE_LANES]);
                } else {
                    strip.fill([0.0; SINGLE_LANES]);
                }
                for lane in 0..lanes {
                    let y = dedup.unique_rows[chunk_u0 + lane];
                    if y < layer_whole.rows.start || y >= layer_whole.rows.end || read_count == 0 {
                        if full_read && lanes == SINGLE_LANES {
                            for slot in &mut strip[reach_x..reach_x + h_width] {
                                slot[lane] = 0.0;
                            }
                        }
                        continue;
                    }
                    let src_row_start = (y - layer_whole.rows.start) as usize * layer_stride;
                    let src_px = layer_bgra[src_row_start + read_layer_offset
                        ..src_row_start + read_layer_offset + read_count * 4]
                        .as_chunks::<4>()
                        .0;
                    let dst_slice = &mut strip[reach_x + read_h_offset..][..read_count];
                    if scale_alpha {
                        for (slot, px) in dst_slice.iter_mut().zip(src_px) {
                            slot[lane] = (f32::from(px[3]) / 255.0) * alpha_scale;
                        }
                    } else {
                        for (slot, px) in dst_slice.iter_mut().zip(src_px) {
                            slot[lane] = f32::from(px[3]) / 255.0;
                        }
                    }
                }
                convolve_1ch_strip(&mut strip, h_width, across);
                let kept = &strip[col_offset..col_offset + out_width];
                for lane in 0..lanes {
                    let dst_row = &mut v_chunk[lane * out_width..(lane + 1) * out_width];
                    for (dst, slot) in dst_row.iter_mut().zip(kept) {
                        *dst = slot[lane];
                    }
                }
            }
        },
    );
    let mut bgra = vec![0u8; out_width * out_height * 4];
    let v_work = out_height
        .saturating_mul(out_width)
        .saturating_mul(2 + down.len() / 8);
    let v_workers = workers(v_work, out_height);
    let v_chunk_rows = out_height.div_ceil(v_workers).max(1);
    let do_v = down.len() > 1;
    let is_uniform = mode == ChannelMode::Uniform;
    let row_bytes = out_width * 4;
    share(
        bgra.chunks_mut(v_chunk_rows * row_bytes).enumerate(),
        v_workers,
        |(part_idx, out_part)| {
            let base_y = out_rows.start + (part_idx * v_chunk_rows) as i64;
            let part_rows = out_part.len() / row_bytes;
            let mut row_buf = vec![0.0_f32; out_width];
            for local_y in 0..part_rows {
                let y = base_y + local_y as i64;
                if local_y > 0 {
                    let can_copy = if !do_v {
                        y >= drawn_rows.start
                            && y < drawn_rows.end
                            && y > drawn_rows.start
                            && dedup.run_len[(y - drawn_rows.start) as usize] >= 2
                    } else {
                        let lo = y - 1 - reach_y as i64;
                        let hi = y + reach_y as i64;
                        lo >= drawn_rows.start
                            && hi < drawn_rows.end
                            && dedup.run_len[(hi - drawn_rows.start) as usize] > down.len()
                    };
                    if can_copy {
                        let prev_start = (local_y - 1) * row_bytes;
                        out_part.copy_within(prev_start..prev_start + row_bytes, local_y * row_bytes);
                        continue;
                    }
                }
                let out_line = &mut out_part[local_y * row_bytes..(local_y + 1) * row_bytes];
                if !do_v {
                    if y < drawn_rows.start || y >= drawn_rows.end {
                        continue;
                    }
                    let u = dedup.row_map[(y - drawn_rows.start) as usize];
                    let src = &v_buf[u * out_width..][..out_width];
                    let out_px = out_line.as_chunks_mut::<4>().0;
                    if is_uniform {
                        for (dst, &val) in out_px.iter_mut().zip(src) {
                            let b = round_byte(val);
                            *dst = [b, b, b, b];
                        }
                    } else {
                        for (dst, &val) in out_px.iter_mut().zip(src) {
                            *dst = [0, 0, 0, round_byte(val)];
                        }
                    }
                    continue;
                }
                let y0 = y - reach_y as i64;
                let k_start = (drawn_rows.start - y0).max(0) as usize;
                let k_end = (drawn_rows.end - y0).clamp(0, down.len() as i64) as usize;
                if k_start >= k_end {
                    continue;
                }
                row_buf.fill(0.0);
                let mut k = k_start;
                while k + 3 < k_end {
                    let (w0, w1, w2, w3) = (down[k], down[k + 1], down[k + 2], down[k + 3]);
                    let r0_idx = (y0 + k as i64 - drawn_rows.start) as usize;
                    let r0 = &v_buf[dedup.row_map[r0_idx] * out_width..][..out_width];
                    let r1 = &v_buf[dedup.row_map[r0_idx + 1] * out_width..][..out_width];
                    let r2 = &v_buf[dedup.row_map[r0_idx + 2] * out_width..][..out_width];
                    let r3 = &v_buf[dedup.row_map[r0_idx + 3] * out_width..][..out_width];
                    for i in 0..out_width {
                        let mut s = row_buf[i];
                        s += r0[i] * w0;
                        s += r1[i] * w1;
                        s += r2[i] * w2;
                        s += r3[i] * w3;
                        row_buf[i] = s;
                    }
                    k += 4;
                }
                while k < k_end {
                    let w = down[k];
                    let r_idx = (y0 + k as i64 - drawn_rows.start) as usize;
                    let r = &v_buf[dedup.row_map[r_idx] * out_width..][..out_width];
                    for i in 0..out_width {
                        row_buf[i] += r[i] * w;
                    }
                    k += 1;
                }
                let out_px = out_line.as_chunks_mut::<4>().0;
                if is_uniform {
                    for (dst, &val) in out_px.iter_mut().zip(&row_buf) {
                        let b = round_byte(val);
                        *dst = [b, b, b, b];
                    }
                } else {
                    for (dst, &val) in out_px.iter_mut().zip(&row_buf) {
                        *dst = [0, 0, 0, round_byte(val)];
                    }
                }
            }
        },
    );
    bgra
}

fn convolve_rgba(
    layer: &PictureLayer,
    pass: Convolution<'_>,
    tint: impl Fn(&mut [f32; 4]),
) -> Vec<u8> {
    let Convolution { h_cols, out_cols, drawn_rows, out_rows, across, down } = pass;
    let layer_whole = layer.area();
    let layer_stride = (layer_whole.columns.end - layer_whole.columns.start) as usize * 4;
    let layer_bgra = layer.bgra();
    let h_width = (h_cols.end - h_cols.start) as usize;
    let out_width = (out_cols.end - out_cols.start) as usize;
    let drawn_height = (drawn_rows.end - drawn_rows.start) as usize;
    let out_height = (out_rows.end - out_rows.start) as usize;
    let copy_cols_start = h_cols.start.max(layer_whole.columns.start);
    let copy_cols_end = h_cols.end.min(layer_whole.columns.end);
    let read_count = (copy_cols_end - copy_cols_start).max(0) as usize;
    let copy_bytes = read_count * 4;
    let dst_col_off = (copy_cols_start - h_cols.start) as usize * 4;
    let src_col_off = (copy_cols_start - layer_whole.columns.start).max(0) as usize * 4;
    let max_unique = (drawn_height * 3) / 4;
    if max_unique > 0
        && let Some(dedup) = dedup_rows(layer, drawn_rows, copy_cols_start, read_count, max_unique)
    {
        let unique_count = dedup.unique_rows.len();
        let mut h_pixels = vec![0.0_f32; h_width * unique_count * 4];
        let h_row_floats = h_width * 4;
        for (r, &y) in dedup.unique_rows.iter().enumerate() {
            if y < layer_whole.rows.start || y >= layer_whole.rows.end || copy_bytes == 0 {
                continue;
            }
            let src_start = (y - layer_whole.rows.start) as usize * layer_stride + src_col_off;
            let dst_start = r * h_row_floats + dst_col_off;
            for (out, &byte) in h_pixels[dst_start..dst_start + copy_bytes]
                .iter_mut()
                .zip(&layer_bgra[src_start..src_start + copy_bytes])
            {
                *out = f32::from(byte) / 255.0;
            }
        }
        h_pixels.as_chunks_mut::<4>().0.iter_mut().for_each(&tint);
        convolve(&mut h_pixels, h_width, unique_count, true, across, false);
        let row_floats = out_width * 4;
        let v_buf = if h_cols == out_cols {
            h_pixels
        } else {
            let mut v_buf = vec![0.0_f32; unique_count * row_floats];
            let col_off = (out_cols.start - h_cols.start) as usize * 4;
            for r in 0..unique_count {
                let src = &h_pixels[r * h_row_floats + col_off..][..row_floats];
                v_buf[r * row_floats..(r + 1) * row_floats].copy_from_slice(src);
            }
            v_buf
        };
        let mut bgra = vec![0u8; out_width * out_height * 4];
        let reach_y = down.len() / 2;
        let do_v = down.len() > 1;
        let v_work = out_height
            .saturating_mul(out_width)
            .saturating_mul(2 + down.len() / 8);
        let v_workers = workers(v_work, out_height);
        let v_chunk_rows = out_height.div_ceil(v_workers).max(1);
        share(
            bgra.chunks_mut(v_chunk_rows * row_floats).enumerate(),
            v_workers,
            |(part_idx, out_part)| {
                let base_y = out_rows.start + (part_idx * v_chunk_rows) as i64;
                let part_rows = out_part.len() / row_floats;
                let mut row_buf = vec![0.0_f32; row_floats];
                for local_y in 0..part_rows {
                    let y = base_y + local_y as i64;
                    if local_y > 0 {
                        let can_copy = if !do_v {
                            y >= drawn_rows.start
                                && y < drawn_rows.end
                                && y > drawn_rows.start
                                && dedup.run_len[(y - drawn_rows.start) as usize] >= 2
                        } else {
                            let lo = y - 1 - reach_y as i64;
                            let hi = y + reach_y as i64;
                            lo >= drawn_rows.start
                                && hi < drawn_rows.end
                                && dedup.run_len[(hi - drawn_rows.start) as usize] > down.len()
                        };
                        if can_copy {
                            let prev_start = (local_y - 1) * row_floats;
                            out_part.copy_within(
                                prev_start..prev_start + row_floats,
                                local_y * row_floats,
                            );
                            continue;
                        }
                    }
                    let out_line = &mut out_part[local_y * row_floats..(local_y + 1) * row_floats];
                    if !do_v {
                        if y < drawn_rows.start || y >= drawn_rows.end {
                            continue;
                        }
                        let u = dedup.row_map[(y - drawn_rows.start) as usize];
                        bytes_into(&v_buf[u * row_floats..][..row_floats], out_line);
                        continue;
                    }
                    let y0 = y - reach_y as i64;
                    let k_start = (drawn_rows.start - y0).max(0) as usize;
                    let k_end = (drawn_rows.end - y0).clamp(0, down.len() as i64) as usize;
                    if k_start >= k_end {
                        continue;
                    }
                    row_buf.fill(0.0);
                    let mut k = k_start;
                    while k + 3 < k_end {
                        let (w0, w1, w2, w3) = (down[k], down[k + 1], down[k + 2], down[k + 3]);
                        let r0_idx = (y0 + k as i64 - drawn_rows.start) as usize;
                        let r0 = &v_buf[dedup.row_map[r0_idx] * row_floats..][..row_floats];
                        let r1 = &v_buf[dedup.row_map[r0_idx + 1] * row_floats..][..row_floats];
                        let r2 = &v_buf[dedup.row_map[r0_idx + 2] * row_floats..][..row_floats];
                        let r3 = &v_buf[dedup.row_map[r0_idx + 3] * row_floats..][..row_floats];
                        for i in 0..row_floats {
                            let mut s = row_buf[i];
                            s += r0[i] * w0;
                            s += r1[i] * w1;
                            s += r2[i] * w2;
                            s += r3[i] * w3;
                            row_buf[i] = s;
                        }
                        k += 4;
                    }
                    while k < k_end {
                        let w = down[k];
                        let r_idx = (y0 + k as i64 - drawn_rows.start) as usize;
                        let r = &v_buf[dedup.row_map[r_idx] * row_floats..][..row_floats];
                        for i in 0..row_floats {
                            row_buf[i] += r[i] * w;
                        }
                        k += 1;
                    }
                    bytes_into(&row_buf, out_line);
                }
            },
        );
        return bgra;
    }
    let v_rows = out_rows.start.min(drawn_rows.start)..out_rows.end.max(drawn_rows.end);
    let v_height = (v_rows.end - v_rows.start) as usize;
    let read_into = |dst: &mut [f32], row_width: usize| {
        let row_floats = row_width * 4;
        for r in 0..drawn_height {
            let y = drawn_rows.start + r as i64;
            if y < layer_whole.rows.start || y >= layer_whole.rows.end || copy_bytes == 0 {
                continue;
            }
            let src_start = (y - layer_whole.rows.start) as usize * layer_stride + src_col_off;
            let dst_start = r * row_floats + dst_col_off;
            for (out, &byte) in dst[dst_start..dst_start + copy_bytes]
                .iter_mut()
                .zip(&layer_bgra[src_start..src_start + copy_bytes])
            {
                *out = f32::from(byte) / 255.0;
            }
        }
        dst.as_chunks_mut::<4>().0.iter_mut().for_each(&tint);
    };
    let mut pixels = if h_cols == out_cols {
        if out_cols.start >= layer_whole.columns.start
            && out_cols.end <= layer_whole.columns.end
            && v_rows.start >= layer_whole.rows.start
            && v_rows.end <= layer_whole.rows.end
        {
            let first = (v_rows.start - layer_whole.rows.start) as usize * layer_stride
                + (out_cols.start - layer_whole.columns.start) as usize * 4;
            let mut pixels = floats(&layer_bgra[first..], out_width, v_height, layer_stride).unwrap();
            let drawn_start = (drawn_rows.start - v_rows.start) as usize * out_width * 4;
            let drawn_end = (drawn_rows.end - v_rows.start) as usize * out_width * 4;
            let lines = &mut pixels[drawn_start..drawn_end];
            lines.as_chunks_mut::<4>().0.iter_mut().for_each(&tint);
            convolve(lines, out_width, drawn_height, true, across, false);
            pixels
        } else {
            let mut pixels = vec![0.0_f32; out_width * v_height * 4];
            let drawn_start = (drawn_rows.start - v_rows.start) as usize * out_width * 4;
            let drawn_end = (drawn_rows.end - v_rows.start) as usize * out_width * 4;
            let lines = &mut pixels[drawn_start..drawn_end];
            read_into(lines, out_width);
            convolve(lines, out_width, drawn_height, true, across, false);
            pixels
        }
    } else {
        let mut h_pixels = vec![0.0_f32; h_width * drawn_height * 4];
        read_into(&mut h_pixels, h_width);
        convolve(&mut h_pixels, h_width, drawn_height, true, across, false);
        let mut pixels = vec![0.0_f32; out_width * v_height * 4];
        let col_off = (out_cols.start - h_cols.start) as usize * 4;
        let row_off = (drawn_rows.start - v_rows.start) as usize;
        for r in 0..drawn_height {
            let src = &h_pixels[r * h_width * 4 + col_off..][..out_width * 4];
            let dst = &mut pixels[(row_off + r) * out_width * 4..][..out_width * 4];
            dst.copy_from_slice(src);
        }
        pixels
    };
    convolve(&mut pixels, out_width, v_height, false, down, false);
    let out_start = (out_rows.start - v_rows.start) as usize * out_width * 4;
    let out_end = (out_rows.end - v_rows.start) as usize * out_width * 4;
    bytes(&pixels[out_start..out_end])
}

const DOWNSAMPLE_MIN_SIGMA: f32 = 8.0;
const DOWNSAMPLE_MIN_SIDE: usize = 128;
const DOWNSAMPLE_MIN_AREA: usize = 16_384;
const CELLS_PER_SIGMA: f32 = 4.0;
const MAX_DOWNSAMPLE: usize = 16;

struct AxisPlan {
    d: usize,
    origin: i64,
    out_len: usize,
    g: Range<i64>,
    g_out: Range<i64>,
    g_src: Range<i64>,
    src: Range<i64>,
    weights: Vec<f32>,
}

fn downsample_factor(sigma: f32) -> usize {
    if !sigma.is_finite() || sigma < DOWNSAMPLE_MIN_SIGMA - 1e-3 {
        return 1;
    }
    (((sigma + 1e-3) / CELLS_PER_SIGMA).floor() as usize).clamp(2, MAX_DOWNSAMPLE)
}

fn variance_subtracted(d: usize) -> f32 {
    if d <= 1 {
        return 0.0;
    }
    let df = d as f32;
    let interp: f32 = (0..d)
        .map(|i| { let u = (i as f32 + 0.5) / df - 0.5; let t = u - u.floor(); t * (1.0 - t) })
        .sum();
    (df * df - 1.0) / 12.0 + interp * df
}

fn cell_coord(i: usize, d: usize) -> (i64, f32) {
    if d <= 1 {
        return (i as i64, 0.0);
    }
    let (num, den) = (2 * i as i64 + 1 - d as i64, 2 * d as i64);
    (num.div_euclid(den), num.rem_euclid(den) as f32 / den as f32)
}

fn build_axis_plan(
    out_range: &Range<i64>,
    used_range: &Range<i64>,
    layer_range: &Range<i64>,
    sigma: f32,
    d: usize,
) -> AxisPlan {
    let (origin, out_len) = (out_range.start, (out_range.end - out_range.start) as usize);
    let (g_out, weights) = if d <= 1 {
        (0..out_len as i64, kernel(sigma))
    } else {
        let sigma_lo = (sigma * sigma - variance_subtracted(d)).max(0.0).sqrt() / d as f32;
        (cell_coord(0, d).0..cell_coord(out_len - 1, d).0 + 2, kernel(sigma_lo))
    };
    let reach = (weights.len() / 2) as i64;
    let (active_lo, active_hi) = (used_range.start.max(layer_range.start), used_range.end.min(layer_range.end));
    let di = d as i64;
    let g_src_lo = ((active_lo - origin).div_euclid(di)).max(g_out.start - reach);
    let g_src_hi = ((active_hi - 1 - origin).div_euclid(di) + 1).min(g_out.end + reach);
    if active_lo >= active_hi || g_src_lo >= g_src_hi {
        return AxisPlan { d, origin, out_len, g: 0..0, g_out, g_src: 0..0, src: 0..0, weights: Vec::new() };
    }
    let g = g_out.start.min(g_src_lo)..g_out.end.max(g_src_hi);
    let src = (origin + g_src_lo * di).max(active_lo)..(origin + g_src_hi * di).min(active_hi);
    AxisPlan { d, origin, out_len, g, g_out, g_src: g_src_lo..g_src_hi, src, weights }
}

fn upsample_table(plan: &AxisPlan, out_grid_len: usize) -> Vec<(usize, f32, f32)> {
    (0..plan.out_len)
        .map(|i| {
            let (j, t) = cell_coord(i, plan.d);
            let idx = (j - plan.g_out.start) as usize;
            if idx + 1 < out_grid_len { (idx, 1.0 - t, t) }
            else if out_grid_len >= 2 { (out_grid_len - 2, 0.0, 1.0) }
            else { (0, 1.0, 0.0) }
        })
        .collect()
}

fn convolve_downsampled_rgba(
    layer: &PictureLayer,
    ax: &AxisPlan,
    ay: &AxisPlan,
    tint: impl Fn(&mut [f32; 4]) + Sync,
) -> Vec<u8> {
    let (out_w, out_h) = (ax.out_len, ay.out_len);
    let mut bgra = vec![0u8; out_w * out_h * 4];
    if ax.g_src.is_empty() || ay.g_src.is_empty() {
        return bgra;
    }
    let (gw, gh) = ((ax.g.end - ax.g.start) as usize, (ay.g.end - ay.g.start) as usize);
    let (src_gw, src_gh) = ((ax.g_src.end - ax.g_src.start) as usize, (ay.g_src.end - ay.g_src.start) as usize);
    let (out_gw, out_gh) = ((ax.g_out.end - ax.g_out.start) as usize, (ay.g_out.end - ay.g_out.start) as usize);
    let (src_x0, src_y0) = ((ax.g_src.start - ax.g.start) as usize, (ay.g_src.start - ay.g.start) as usize);
    let (out_x_off, out_y0) = ((ax.g_out.start - ax.g.start) as usize * 4, (ay.g_out.start - ay.g.start) as usize);
    let (grid_row, out_row, row_bytes) = (gw * 4, out_gw * 4, out_w * 4);
    let mut grid = vec![0.0_f32; gh * grid_row];
    let whole = layer.area();
    let stride = (whole.columns.end - whole.columns.start) as usize * 4;
    let layer_bgra = layer.bgra();
    let (dx, dy) = (ax.d, ay.d);
    let src_col_off = (ax.src.start - whole.columns.start) as usize * 4;
    let src_w = (ax.src.end - ax.src.start) as usize;
    let first_rem = (ax.src.start - ax.origin).rem_euclid(dx as i64) as usize;
    let inv_area = 1.0 / (dx * dy) as f32;
    let ds_workers = workers(((ay.src.end - ay.src.start) as usize).saturating_mul(src_w) * 6, src_gh);
    let ds_chunk = src_gh.div_ceil(ds_workers).max(1);
    share(
        grid[src_y0 * grid_row..(src_y0 + src_gh) * grid_row].chunks_mut(ds_chunk * grid_row).enumerate(),
        ds_workers,
        |(part_idx, part)| {
            let gy0 = ay.g_src.start + (part_idx * ds_chunk) as i64;
            for lgy in 0..part.len() / grid_row {
                let gy = gy0 + lgy as i64;
                let y_lo = (ay.origin + gy * dy as i64).max(ay.src.start);
                let y_hi = (ay.origin + (gy + 1) * dy as i64).min(ay.src.end);
                let dst_row = &mut part[lgy * grid_row..(lgy + 1) * grid_row].as_chunks_mut::<4>().0[src_x0..src_x0 + src_gw];
                for y in y_lo..y_hi {
                    let start = (y - whole.rows.start) as usize * stride + src_col_off;
                    let src_px = layer_bgra[start..start + src_w * 4].as_chunks::<4>().0;
                    let (mut col, mut gx, mut step) = (0, 0, if first_rem > 0 { dx - first_rem } else { dx });
                    while col < src_w {
                        let take = step.min(src_w - col);
                        let mut acc = [0.0_f32; 4];
                        for px in &src_px[col..col + take] {
                            let mut c = px.map(|b| f32::from(b) * (1.0 / 255.0));
                            tint(&mut c);
                            for k in 0..4 { acc[k] += c[k]; }
                        }
                        for k in 0..4 { dst_row[gx][k] += acc[k]; }
                        col += take;
                        gx += 1;
                        step = dx;
                    }
                }
                for dst in dst_row.iter_mut() {
                    for c in dst.iter_mut() { *c *= inv_area; }
                }
            }
        },
    );
    convolve(&mut grid, gw, gh, true, &ax.weights, false);
    convolve(&mut grid, gw, gh, false, &ay.weights, false);
    let x_table = upsample_table(ax, out_gw);
    let up_workers = workers(out_w.saturating_mul(out_h).saturating_mul(6), out_h);
    let up_chunk = out_h.div_ceil(up_workers).max(1);
    share(bgra.chunks_mut(up_chunk * row_bytes).enumerate(), up_workers, |(part_idx, out_part)| {
        let y0 = part_idx * up_chunk;
        let (mut row_tmp, mut out_floats) = (vec![0.0_f32; out_gw.max(2) * 4], vec![0.0_f32; row_bytes]);
        for ly in 0..out_part.len() / row_bytes {
            let (jy, ty) = cell_coord(y0 + ly, dy);
            let y_idx = (jy - ay.g_out.start) as usize;
            if y_idx + 1 < out_gh {
                let wy0 = 1.0 - ty;
                let r0 = &grid[(out_y0 + y_idx) * grid_row + out_x_off..][..out_row];
                let r1 = &grid[(out_y0 + y_idx + 1) * grid_row + out_x_off..][..out_row];
                for i in 0..out_row { row_tmp[i] = r0[i] * wy0 + r1[i] * ty; }
            } else {
                row_tmp[..out_row].copy_from_slice(&grid[(out_y0 + out_gh - 1) * grid_row + out_x_off..][..out_row]);
            }
            let tmp_px = row_tmp.as_chunks::<4>().0;
            for (dst, &(jx, wx0, wx1)) in out_floats.as_chunks_mut::<4>().0.iter_mut().zip(&x_table) {
                let (p0, p1) = (tmp_px[jx], tmp_px[jx + 1]);
                for k in 0..4 { dst[k] = p0[k] * wx0 + p1[k] * wx1; }
            }
            bytes_into(&out_floats, &mut out_part[ly * row_bytes..(ly + 1) * row_bytes]);
        }
    });
    bgra
}

impl Soft {
    #[cfg(test)]
    pub fn new(
        layer: &PictureLayer,
        sigma: f32,
        scale: f64,
        interpolate: bool,
        tint: impl Fn(&mut [f32; 4]) + Sync,
    ) -> Result<Option<Self>, Error> {
        Self::new_in(
            layer,
            layer.area(),
            sigma,
            scale,
            None,
            BlurOptions { interpolate, mode: ChannelMode::Rgba, alpha_scale: 1.0 },
            tint,
        )
    }

    pub fn new_in(
        layer: &PictureLayer,
        canvas_whole: &Area,
        sigma: f32,
        scale: f64,
        limit: Option<&Area>,
        options: BlurOptions,
        tint: impl Fn(&mut [f32; 4]) + Sync,
    ) -> Result<Option<Self>, Error> {
        let used = layer.used();
        if used.columns.is_empty() || used.rows.is_empty() {
            return Ok(None);
        }
        let across = axis_kernel(&canvas_whole.columns, sigma, scale);
        let down = axis_kernel(&canvas_whole.rows, sigma, scale);
        let sigmas = (
            axis_sigma(&canvas_whole.columns, sigma, scale),
            axis_sigma(&canvas_whole.rows, sigma, scale),
        );
        Self::convolve_in(
            layer,
            canvas_whole,
            limit,
            &across,
            &down,
            sigmas,
            options,
            tint,
        )
    }

    pub fn convolve_in(
        layer: &PictureLayer,
        canvas_whole: &Area,
        limit: Option<&Area>,
        across: &[f32],
        down: &[f32],
        sigmas: (f32, f32),
        options: BlurOptions,
        tint: impl Fn(&mut [f32; 4]) + Sync,
    ) -> Result<Option<Self>, Error> {
        let used = layer.used();
        if used.columns.is_empty() || used.rows.is_empty() {
            return Ok(None);
        }
        let BlurOptions { interpolate, mode, alpha_scale } = options;
        let reach_x = (across.len() / 2) as i64;
        let reach_y = (down.len() / 2) as i64;
        let pad_x = reach_x + i64::from(interpolate);
        let pad_y = reach_y + i64::from(interpolate);
        let full_cols = used.columns.start.saturating_sub(pad_x).max(canvas_whole.columns.start)
            ..used.columns.end.saturating_add(pad_x).min(canvas_whole.columns.end);
        let full_rows = used.rows.start.saturating_sub(pad_y).max(canvas_whole.rows.start)
            ..used.rows.end.saturating_add(pad_y).min(canvas_whole.rows.end);
        let (out_cols, out_rows) = match limit {
            Some(limit) => (
                full_cols.start.max(limit.columns.start)..full_cols.end.min(limit.columns.end),
                full_rows.start.max(limit.rows.start)..full_rows.end.min(limit.rows.end),
            ),
            None => (full_cols, full_rows),
        };
        if out_cols.start >= out_cols.end || out_rows.start >= out_rows.end {
            return Ok(None);
        }
        let drawn_rows = out_rows.start.saturating_sub(reach_y).max(used.rows.start)
            ..out_rows.end.saturating_add(reach_y).min(used.rows.end);
        if drawn_rows.start >= drawn_rows.end {
            return Ok(None);
        }
        let h_cols = out_cols
            .start
            .min(out_cols.start.saturating_sub(reach_x).max(used.columns.start))
            ..out_cols
                .end
                .max(out_cols.end.saturating_add(reach_x).min(used.columns.end));
        let width = (out_cols.end - out_cols.start) as usize;
        let height = (out_rows.end - out_rows.start) as usize;
        let (sx, sy) = sigmas;
        let dx = downsample_factor(sx);
        let dy = downsample_factor(sy);
        let bgra = if mode == ChannelMode::Rgba
            && width.max(height) >= DOWNSAMPLE_MIN_SIDE
            && width.saturating_mul(height) >= DOWNSAMPLE_MIN_AREA
            && dx > 1
            && dy > 1
        {
            let layer_whole = layer.area();
            let ax = build_axis_plan(&out_cols, &used.columns, &layer_whole.columns, sx, dx);
            let ay = build_axis_plan(&out_rows, &used.rows, &layer_whole.rows, sy, dy);
            convolve_downsampled_rgba(layer, &ax, &ay, tint)
        } else {
            let pass = Convolution {
                h_cols: &h_cols,
                out_cols: &out_cols,
                drawn_rows: &drawn_rows,
                out_rows: &out_rows,
                across,
                down,
            };
            match mode {
                ChannelMode::Rgba => convolve_rgba(layer, pass, tint),
                ChannelMode::AlphaOnly | ChannelMode::Uniform => {
                    convolve_single_channel(layer, pass, mode, alpha_scale)
                }
            }
        };
        let frame = Frame {
            x: out_cols.start as f64,
            y: out_rows.start as f64,
            width: width as f64,
            height: height as f64,
        };
        Ok(Some(Self {
            bgra,
            size: [width, height],
            area: Area {
                columns: out_cols,
                rows: out_rows,
            },
            frame,
        }))
    }

    pub fn area(&self) -> &Area {
        &self.area
    }

    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    pub fn image(&self) -> Result<Image<'_>, Error> {
        let [width, height] = self.size;
        Image::new(&self.bgra, width, height, width * 4).ok_or(Error::Geometry)
    }
}

pub(super) fn composite_soft(
    image: &mut PictureLayer,
    soft: &Soft,
    clip: Edges,
) -> Result<(), Error> {
    let area = soft.area();
    let soft_edges = Edges {
        left: area.columns.start as f64,
        top: area.rows.start as f64,
        right: area.columns.end as f64,
        bottom: area.rows.end as f64,
    };
    let part = clip.intersect(soft_edges);
    if !part.positive() {
        return Ok(());
    }
    if part == soft_edges {
        image
            .ink()
            .composite(&soft.image()?, area.columns.start, area.rows.start);
        return Ok(());
    }
    composite_buffer(image, soft.bgra(), area, clip)
}

pub(super) fn composite_buffer(
    image: &mut PictureLayer,
    bytes: &[u8],
    source_area: &Area,
    clip: Edges,
) -> Result<(), Error> {
    let whole_area = image.area().clone();
    let src_edges = Edges {
        left: source_area.columns.start as f64,
        top: source_area.rows.start as f64,
        right: source_area.columns.end as f64,
        bottom: source_area.rows.end as f64,
    };
    let dst_edges = Edges {
        left: whole_area.columns.start as f64,
        top: whole_area.rows.start as f64,
        right: whole_area.columns.end as f64,
        bottom: whole_area.rows.end as f64,
    };
    let part = clip.intersect(src_edges).intersect(dst_edges);
    if !part.positive() {
        return Ok(());
    }
    let width = (source_area.columns.end - source_area.columns.start) as usize;
    let height = (source_area.rows.end - source_area.rows.start) as usize;
    let source = Image::new(bytes, width, height, width * 4).ok_or(Error::Geometry)?;
    if super::integral(part) {
        let c0 = (part.left as i64 - source_area.columns.start) as usize;
        let c1 = (part.right as i64 - source_area.columns.start) as usize;
        let r0 = (part.top as i64 - source_area.rows.start) as usize;
        let r1 = (part.bottom as i64 - source_area.rows.start) as usize;
        if let Some(cropped) = source.part(c0..c1, r0..r1) {
            image
                .ink()
                .composite(&cropped, part.left as i64, part.top as i64);
        }
        return Ok(());
    }
    let lo_x = (part.left.floor() as i64).clamp(source_area.columns.start, source_area.columns.end);
    let hi_x = (part.right.ceil() as i64).clamp(lo_x, source_area.columns.end);
    let lo_y = (part.top.floor() as i64).clamp(source_area.rows.start, source_area.rows.end);
    let hi_y = (part.bottom.ceil() as i64).clamp(lo_y, source_area.rows.end);
    if lo_x >= hi_x || lo_y >= hi_y {
        return Ok(());
    }
    let tile_w = (hi_x - lo_x) as usize;
    let tile_h = (hi_y - lo_y) as usize;
    let mut layer = PictureLayer::covering(Frame {
        x: lo_x as f64,
        y: lo_y as f64,
        width: tile_w as f64,
        height: tile_h as f64,
    })?;
    if tile_w == width && tile_h == height {
        if !layer.ink().canvas_mut().replace_bytes(bytes) {
            return Err(Error::Geometry);
        }
    } else {
        let c0 = (lo_x - source_area.columns.start) as usize;
        let r0 = (lo_y - source_area.rows.start) as usize;
        let mut packed = Vec::with_capacity(tile_w * tile_h * 4);
        for row in r0..r0 + tile_h {
            let start = (row * width + c0) * 4;
            packed.extend_from_slice(&bytes[start..start + tile_w * 4]);
        }
        if !layer.ink().canvas_mut().replace_bytes(&packed) {
            return Err(Error::Geometry);
        }
    }
    let coverage = polygon_coverage(&[super::corners(part)], false, layer.area());
    layer.ink().canvas_mut().keep(&coverage);
    image.composite(&layer, 1.)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Affine, picture_layer::CornerClip};
    use loom_pixels::{Blur, blur};

    fn drawn(boxes: &[Frame]) -> PictureLayer {
        let mut layer = PictureLayer::covering(Frame { x: -5., y: 3., width: 48., height: 40. }).unwrap();
        for &frame in boxes {
            let shape = CornerClip { frame, radius: 1.5, corners: [true; 4], smooth: false };
            layer.fill_round(shape, None, Affine::IDENTITY, [0.2, 0.5, 0.1, 0.7]).unwrap();
        }
        layer
    }

    #[test]
    fn a_blur_covers_only_what_is_drawn_and_has_the_pixels_of_the_whole_layer() {
        let small = Frame { x: 18., y: 20., width: 4., height: 3. };
        let corner = Frame { x: -5., y: 3., width: 6., height: 2. };
        let end = Frame { x: 40.5, y: 38.25, width: 9., height: 9. };
        for (boxes, sigma, size) in [
            (&[small][..], 1.5, [4 + 10, 3 + 10]),
            (&[corner], 1.5, [6 + 5, 2 + 5]),
            (&[end], 0.4, [3 + 2, 5 + 2]),
            (&[small, corner], 2., [27 + 6, 20 + 6]),
            (&[small], 0., [4, 3]),
            (&[small], 90., [48, 40]),
        ] {
            let layer = drawn(boxes);
            let mut whole = floats(layer.bgra(), 48, 40, 48 * 4).unwrap();
            let look = Blur {
                radius: sigma,
                radius_y: sigma,
                within: None,
                extends_edges: false,
                linear_light: false,
                size: [48., 40.],
                scale: 1.,
            };
            assert!(blur(&mut whole, 48, 40, &look));
            let soft = Soft::new(&layer, sigma, 1., false, |_| ()).unwrap().unwrap();
            assert_eq!(soft.size, size, "{sigma}");
            let mut shown = layer.empty();
            shown.draw_pixels(soft.image().unwrap(), soft.frame, Affine::IDENTITY, true, None, None).unwrap();
            assert!(shown.bgra() == bytes(&whole), "{sigma}");
        }
        assert!(Soft::new(&drawn(&[]), 4., 1., false, |_| ()).unwrap().is_none());
    }

    #[test]
    fn fractional_shadows_match_a_translated_whole_layer() {
        let layer = drawn(&[Frame { x: 8., y: 17., width: 12., height: 8. }]);
        let moved = Affine { tx: 0.25, ty: -1.5, ..Affine::IDENTITY };
        for (radius, scale) in [(0., 1.), (0.4, 1.25), (1.2, 2.), (1.5, 1.1)] {
            let mut whole = floats(layer.bgra(), 48, 40, 48 * 4).unwrap();
            let look = Blur {
                radius, radius_y: radius, within: None, extends_edges: false, linear_light: false,
                size: [48. / scale, 40. / scale], scale,
            };
            assert!(blur(&mut whole, 48, 40, &look));
            let pixels = bytes(&whole);
            let image = Image::new(&pixels, 48, 40, 48 * 4).unwrap();
            let mut expected = layer.empty();
            let frame = Frame { x: -5., y: 3., width: 48., height: 40. };
            expected.draw_pixels(image, frame, moved, false, None, None).unwrap();
            let soft = Soft::new(&layer, radius, scale, true, |_| ()).unwrap().unwrap();
            let mut shown = layer.empty();
            shown.draw_pixels(soft.image().unwrap(), soft.frame, moved, false, None, None).unwrap();
            assert!(shown.bgra() == expected.bgra(), "{radius} at {scale}");
        }
    }

    #[test]
    fn randomized_clipped_and_single_channel_blur_matches_whole_layer() {
        let mut seed = 0x51a7_9e3d_2b4c_1f09u64;
        let mut next_u64 = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed
        };
        let scales = [1.0, 1.25, 1.5, 2.0, 2.5];
        let sigmas = [0.0_f32, 0.005, 0.25, 0.6, 1.2, 2.7, 5.5, 11.0, 28.0];
        for case in 0..420 {
            let x0 = ((next_u64() % 23) as i64) - 11;
            let y0 = ((next_u64() % 23) as i64) - 11;
            let w = 1 + (next_u64() % 64) as usize;
            let h = 1 + (next_u64() % 64) as usize;
            let scale = scales[(next_u64() as usize) % scales.len()];
            let sigma = sigmas[(next_u64() as usize) % sigmas.len()];
            let interpolate = (next_u64() & 1) != 0;
            let mode = match case % 3 {
                0 => ChannelMode::Rgba,
                1 => ChannelMode::AlphaOnly,
                _ => ChannelMode::Uniform,
            };
            let alpha_scale = match (next_u64() % 4) as usize {
                0 => 1.0_f32,
                1 => 0.5,
                2 => 0.37,
                _ => 0.0,
            };
            let whole_frame = Frame {
                x: x0 as f64,
                y: y0 as f64,
                width: w as f64,
                height: h as f64,
            };
            let mut full_layer = PictureLayer::covering(whole_frame).unwrap();
            let pattern = (next_u64() % 4) as usize;
            let sub_x0 = x0 + (next_u64() % w as u64) as i64;
            let sub_y0 = y0 + (next_u64() % h as u64) as i64;
            let sub_w = 1 + (next_u64() % (w as u64 - (sub_x0 - x0) as u64).max(1)) as usize;
            let sub_h = 1 + (next_u64() % (h as u64 - (sub_y0 - y0) as u64).max(1)) as usize;
            let mut tight_bytes = vec![0u8; sub_w * sub_h * 4];
            let mut full_bytes = vec![0u8; w * h * 4];
            let base_alpha = (1 + next_u64() % 255) as u8;
            for r in 0..sub_h {
                for c in 0..sub_w {
                    let a = match pattern {
                        0 => base_alpha,
                        1 => {
                            if r == 0 || r + 1 == sub_h {
                                ((c * 19 + r * 31) % 256) as u8
                            } else {
                                ((c * 13 + 77) % 256) as u8
                            }
                        }
                        2 => ((r * 37 + c * 53 + case * 7) % 256) as u8,
                        _ => {
                            if (r / 4) % 2 == 0 {
                                base_alpha
                            } else {
                                ((r * 17 + c * 29) % 256) as u8
                            }
                        }
                    };
                    let px = match mode {
                        ChannelMode::AlphaOnly => [0, 0, 0, a],
                        ChannelMode::Uniform => [a, a, a, a],
                        ChannelMode::Rgba => {
                            let r_c = ((c * 11 + r * 5) % (usize::from(a) + 1)) as u8;
                            let g_c = ((c * 7 + r * 13) % (usize::from(a) + 1)) as u8;
                            let b_c = ((c * 23 + r * 3) % (usize::from(a) + 1)) as u8;
                            [b_c, g_c, r_c, a]
                        }
                    };
                    let ti = (r * sub_w + c) * 4;
                    tight_bytes[ti..ti + 4].copy_from_slice(&px);
                    let fy = (sub_y0 - y0) as usize + r;
                    let fx = (sub_x0 - x0) as usize + c;
                    let fi = (fy * w + fx) * 4;
                    full_bytes[fi..fi + 4].copy_from_slice(&px);
                }
            }
            assert!(full_layer.ink().canvas_mut().replace_bytes(&full_bytes));
            let mut tight_layer = PictureLayer::covering(Frame {
                x: sub_x0 as f64,
                y: sub_y0 as f64,
                width: sub_w as f64,
                height: sub_h as f64,
            })
            .unwrap();
            assert!(tight_layer.ink().canvas_mut().replace_bytes(&tight_bytes));
            let lim_x0 = x0 + (next_u64() % (w as u64 + 4)) as i64 - 2;
            let lim_y0 = y0 + (next_u64() % (h as u64 + 4)) as i64 - 2;
            let lim_w = (next_u64() % (w as u64 + 4)) as i64;
            let lim_h = (next_u64() % (h as u64 + 4)) as i64;
            let limit_area = Area {
                columns: lim_x0.clamp(x0, x0 + w as i64)..(lim_x0 + lim_w).clamp(x0, x0 + w as i64),
                rows: lim_y0.clamp(y0, y0 + h as i64)..(lim_y0 + lim_h).clamp(y0, y0 + h as i64),
            };
            let clip_edges = if case % 4 == 0 {
                Edges {
                    left: limit_area.columns.start as f64 + 0.35,
                    top: limit_area.rows.start as f64 + 0.25,
                    right: (limit_area.columns.end as f64 - 0.4).max(limit_area.columns.start as f64),
                    bottom: (limit_area.rows.end as f64 - 0.3).max(limit_area.rows.start as f64),
                }
            } else {
                Edges {
                    left: limit_area.columns.start as f64,
                    top: limit_area.rows.start as f64,
                    right: limit_area.columns.end as f64,
                    bottom: limit_area.rows.end as f64,
                }
            };
            let use_tight = (next_u64() & 1) != 0;
            let src_layer = if use_tight { &tight_layer } else { &full_layer };
            let tint = |p: &mut [f32; 4]| {
                if mode == ChannelMode::AlphaOnly {
                    let a = p[3] * alpha_scale;
                    *p = [0., 0., 0., a];
                } else if mode == ChannelMode::Uniform {
                    let a = p[3] * alpha_scale;
                    *p = [a, a, a, a];
                } else if alpha_scale != 1.0 {
                    for c in p.iter_mut() {
                        *c *= alpha_scale;
                    }
                }
            };
            let mut expected_floats = floats(full_layer.bgra(), w, h, w * 4).unwrap();
            expected_floats.as_chunks_mut::<4>().0.iter_mut().for_each(tint);
            let look = Blur {
                radius: sigma,
                radius_y: sigma,
                within: None,
                extends_edges: false,
                linear_light: false,
                size: [w as f64 / scale, h as f64 / scale],
                scale,
            };
            assert!(blur(&mut expected_floats, w, h, &look));
            let expected_bytes = bytes(&expected_floats);
            let mut expected = PictureLayer::covering(whole_frame).unwrap();
            let bg: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    let a = ((i * 29 + case * 11) % 256) as u8;
                    [
                        ((i * 7) % (usize::from(a) + 1)) as u8,
                        ((i * 13) % (usize::from(a) + 1)) as u8,
                        ((i * 19) % (usize::from(a) + 1)) as u8,
                        a,
                    ]
                })
                .collect();
            assert!(expected.ink().canvas_mut().replace_bytes(&bg));
            let mut actual = expected.clone();
            let mut ref_blurred = expected.empty();
            assert!(ref_blurred.ink().canvas_mut().replace_bytes(&expected_bytes));
            let whole_edges = Edges {
                left: x0 as f64,
                top: y0 as f64,
                right: (x0 + w as i64) as f64,
                bottom: (y0 + h as i64) as f64,
            };
            let cut = clip_edges.intersect(whole_edges);
            if cut != whole_edges {
                let cov = polygon_coverage(&[super::super::corners(cut)], false, ref_blurred.area());
                ref_blurred.ink().canvas_mut().keep(&cov);
            }
            expected.composite(&ref_blurred, 1.).unwrap();
            let soft = Soft::new_in(
                src_layer,
                full_layer.area(),
                sigma,
                scale,
                Some(&limit_area),
                BlurOptions { interpolate, mode, alpha_scale },
                tint,
            )
            .unwrap();
            if let Some(soft) = soft {
                composite_soft(&mut actual, &soft, clip_edges).unwrap();
            }
            assert_eq!(
                actual.bgra(),
                expected.bgra(),
                "case {case} w={w} h={h} scale={scale} sigma={sigma} pattern={pattern} tight={use_tight}"
            );
        }
    }

    #[test]
    fn downsampled_rgba_matches_full_res_and_single_channel_stays_exact() {
        let (x0, y0, w, h) = (-17_i64, 13_i64, 256_usize, 224_usize);
        let whole_frame = Frame { x: x0 as f64, y: y0 as f64, width: w as f64, height: h as f64 };
        let mut layer = PictureLayer::covering(whole_frame).unwrap();
        layer
            .fill_round(
                CornerClip {
                    frame: Frame { x: (x0 + 48) as f64, y: (y0 + 36) as f64, width: 140.0, height: 120.0 },
                    radius: 18.0,
                    corners: [true; 4],
                    smooth: false,
                },
                None,
                Affine::IDENTITY,
                [0.25, 0.55, 0.85, 0.9],
            )
            .unwrap();
        for &(sigma, scale, mode, alpha_scale, interpolate) in &[
            (8.0_f32, 1.0_f64, ChannelMode::Rgba, 1.0_f32, false),
            (12.0, 1.0, ChannelMode::Rgba, 0.65, true),
            (24.0, 1.0, ChannelMode::Rgba, 1.0, false),
            (12.0, 1.0, ChannelMode::AlphaOnly, 1.0, false),
            (12.0, 1.0, ChannelMode::Uniform, 0.5, false),
            (24.0, 1.0, ChannelMode::AlphaOnly, 0.8, true),
            (8.0, 1.5, ChannelMode::Uniform, 1.0, false),
        ] {
            let tint = |p: &mut [f32; 4]| match mode {
                ChannelMode::AlphaOnly => *p = [0., 0., 0., p[3] * alpha_scale],
                ChannelMode::Uniform => {
                    let a = p[3] * alpha_scale;
                    *p = [a, a, a, a];
                }
                ChannelMode::Rgba => {
                    if alpha_scale != 1.0 {
                        for c in p.iter_mut() {
                            *c *= alpha_scale;
                        }
                    }
                }
            };
            let mut ref_floats = floats(layer.bgra(), w, h, w * 4).unwrap();
            ref_floats.as_chunks_mut::<4>().0.iter_mut().for_each(tint);
            let look = Blur {
                radius: sigma, radius_y: sigma, within: None, extends_edges: false,
                linear_light: false, size: [w as f64 / scale, h as f64 / scale], scale,
            };
            assert!(blur(&mut ref_floats, w, h, &look));
            let ref_bytes = bytes(&ref_floats);
            let soft = Soft::new_in(
                &layer, layer.area(), sigma, scale, None,
                BlurOptions { interpolate, mode, alpha_scale }, tint,
            ).unwrap().unwrap();
            let mut actual = layer.empty();
            composite_soft(&mut actual, &soft, Edges::frame(whole_frame)).unwrap();
            if mode == ChannelMode::Rgba {
                let max_diff = actual.bgra().iter().zip(&ref_bytes).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                let mean_diff = actual.bgra().iter().zip(&ref_bytes)
                    .map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>() as f64 / ref_bytes.len() as f64;
                assert!(max_diff <= 2 && mean_diff < 0.25, "sigma={sigma} scale={scale} max={max_diff} mean={mean_diff}");
            } else {
                assert_eq!(actual.bgra(), &ref_bytes, "exact single-channel sigma={sigma} scale={scale}");
            }
        }
        let across = axis_kernel(&layer.area().columns, 12.0, 1.0);
        let down = axis_kernel(&layer.area().rows, 12.0, 1.0);
        let sigmas = (axis_sigma(&layer.area().columns, 12.0, 1.0), axis_sigma(&layer.area().rows, 12.0, 1.0));
        let limit = Area { columns: (x0 + 20)..(x0 + 180), rows: (y0 + 10)..(y0 + 190) };
        let clipped = Soft::convolve_in(
            &layer, layer.area(), Some(&limit), &across, &down, sigmas,
            BlurOptions { interpolate: false, mode: ChannelMode::AlphaOnly, alpha_scale: 1.0 }, |_| (),
        ).unwrap().unwrap();
        assert_eq!(clipped.area(), &limit);
        let empty = layer.empty();
        assert!(Soft::convolve_in(
            &empty, empty.area(), None, &across, &down, sigmas,
            BlurOptions { interpolate: false, mode: ChannelMode::AlphaOnly, alpha_scale: 1.0 }, |_| (),
        ).unwrap().is_none());
        let disjoint = Area { columns: (x0 + 500)..(x0 + 700), rows: (y0 + 500)..(y0 + 700) };
        assert!(Soft::convolve_in(
            &layer, layer.area(), Some(&disjoint), &across, &down, sigmas,
            BlurOptions { interpolate: false, mode: ChannelMode::Rgba, alpha_scale: 1.0 }, |_| (),
        ).unwrap().is_none());
        let mut small = PictureLayer::covering(Frame { x: 0., y: 0., width: 64., height: 64. }).unwrap();
        small.fill_round(
            CornerClip { frame: Frame { x: 16., y: 16., width: 32., height: 32. }, radius: 6., corners: [true; 4], smooth: false },
            None, Affine::IDENTITY, [0.2, 0.4, 0.8, 0.9],
        ).unwrap();
        let mut small_ref = floats(small.bgra(), 64, 64, 64 * 4).unwrap();
        assert!(blur(&mut small_ref, 64, 64, &Blur {
            radius: 3.0, radius_y: 3.0, within: None, extends_edges: false,
            linear_light: false, size: [64., 64.], scale: 1.0,
        }));
        let small_soft = Soft::new(&small, 3.0, 1.0, false, |_| ()).unwrap().unwrap();
        let mut small_out = small.empty();
        composite_soft(&mut small_out, &small_soft, Edges::frame(Frame { x: 0., y: 0., width: 64., height: 64. })).unwrap();
        assert_eq!(small_out.bgra(), &bytes(&small_ref));
    }

    #[test]
    fn downsampled_path_handles_tight_origin_anisotropic_and_one_col() {
        let whole_area = Area { columns: -50..250, rows: -40..240 };
        let mut tight = PictureLayer::covering(Frame { x: 20., y: 10., width: 140., height: 150. }).unwrap();
        let mut pixels = vec![0u8; 140 * 150 * 4];
        for r in 0..150 {
            for c in 0..140 {
                let i = (r * 140 + c) * 4;
                pixels[i] = ((c * 3 + r) % 200) as u8;
                pixels[i + 1] = ((r * 2 + c) % 200) as u8;
                pixels[i + 2] = 180;
                pixels[i + 3] = 200;
            }
        }
        assert!(tight.ink().canvas_mut().replace_bytes(&pixels));
        let soft = Soft::new_in(
            &tight, &whole_area, 12.0, 1.0, None,
            BlurOptions { interpolate: false, mode: ChannelMode::Rgba, alpha_scale: 1.0 }, |_| (),
        ).unwrap().unwrap();
        let mut ref_layer = PictureLayer::covering(Frame { x: -50., y: -40., width: 300., height: 280. }).unwrap();
        ref_layer.composite(&tight, 1.0).unwrap();
        let mut ref_floats = floats(ref_layer.bgra(), 300, 280, 300 * 4).unwrap();
        assert!(blur(&mut ref_floats, 300, 280, &Blur {
            radius: 12.0, radius_y: 12.0, within: None, extends_edges: false,
            linear_light: false, size: [300., 280.], scale: 1.0,
        }));
        let mut actual = ref_layer.empty();
        composite_soft(&mut actual, &soft, Edges::frame(Frame { x: -50., y: -40., width: 300., height: 280. })).unwrap();
        let max_diff = actual.bgra().iter().zip(&bytes(&ref_floats)).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(max_diff <= 2, "tight origin max_diff={max_diff}");
        let (w, h) = (160_usize, 144_usize);
        let mut layer = PictureLayer::covering(Frame { x: 0.0, y: 0.0, width: w as f64, height: h as f64 }).unwrap();
        let mut pixels = vec![0u8; w * h * 4];
        for r in 20..h - 20 {
            for c in 24..w - 24 {
                let i = (r * w + c) * 4;
                pixels[i] = ((c * 5 + r * 3) % 200) as u8;
                pixels[i + 1] = ((r * 7 + c) % 200) as u8;
                pixels[i + 2] = 180;
                pixels[i + 3] = 220;
            }
        }
        assert!(layer.ink().canvas_mut().replace_bytes(&pixels));
        let whole = layer.area().clone();
        for &(sx, sy) in &[(7.938_f32, 8.0_f32), (8.0, 7.938), (1.0, 12.0), (12.0, 1.0)] {
            let (across, down) = (kernel(sx), kernel(sy));
            let mut ref_floats = floats(layer.bgra(), w, h, w * 4).unwrap();
            assert!(loom_pixels::convolve(&mut ref_floats, w, h, true, &across, false));
            assert!(loom_pixels::convolve(&mut ref_floats, w, h, false, &down, false));
            let ref_bytes = bytes(&ref_floats);
            let soft = Soft::convolve_in(
                &layer, &whole, Some(&whole), &across, &down, (sx, sy),
                BlurOptions { interpolate: false, mode: ChannelMode::Rgba, alpha_scale: 1.0 }, |_| (),
            ).unwrap().unwrap();
            assert_eq!(soft.bgra(), &ref_bytes, "exact fallback sx={sx} sy={sy}");
            let ax = build_axis_plan(&whole.columns, &layer.used().columns, &whole.columns, sx, downsample_factor(sx));
            let ay = build_axis_plan(&whole.rows, &layer.used().rows, &whole.rows, sy, downsample_factor(sy));
            let got = convolve_downsampled_rgba(&layer, &ax, &ay, |_| ());
            let max_diff = got.iter().zip(&ref_bytes).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(max_diff <= 2, "direct downsampled sx={sx} sy={sy} max_diff={max_diff}");
        }
        let one_col = Area { columns: 0..1, rows: 0..h as i64 };
        let ax1 = build_axis_plan(&one_col.columns, &layer.used().columns, &whole.columns, 12.0, 1);
        let ay1 = build_axis_plan(&one_col.rows, &layer.used().rows, &whole.rows, 12.0, 3);
        assert_eq!(convolve_downsampled_rgba(&layer, &ax1, &ay1, |_| ()).len(), h * 4);
    }
}
