use crate::number::{least, most};
use std::f64::consts::PI;

pub type Point = [f64; 2];

const MOST_DASHES: f64 = 1_000_000.0;
const DOT: f64 = 1e-3;

#[derive(Clone, Copy, Debug)]
pub enum Element {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Line {
    pub points: Vec<Point>,
    pub is_closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Copy, Debug)]
pub struct Pen {
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter_limit: f64,
}

impl Line {
    #[inline]
    fn for_each_segment(&self, mut visit: impl FnMut(Point, Point)) {
        for pair in self.points.windows(2) {
            visit(pair[0], pair[1]);
        }
        if self.is_closed
            && let (Some(&last), Some(&first)) = (self.points.last(), self.points.first())
        {
            visit(last, first);
        }
    }

    fn length(&self) -> f64 {
        let mut sum = 0.0;
        self.for_each_segment(|a, b| sum += span(a, b));
        sum
    }
}

fn span(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn between(a: Point, b: Point, at: f64, length: f64) -> Point {
    std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * at / length)
}

pub(crate) fn polylines(elements: &[Element], unit: f64) -> Vec<Line> {
    let (mut lines, mut current) = (Vec::new(), Line::default());
    let finish = |lines: &mut Vec<Line>, current: &mut Line| {
        let line = std::mem::take(current);
        if line.points.len() > 1 || line.is_closed {
            lines.push(line);
        }
    };
    for element in elements {
        match *element {
            Element::Move(point) => {
                finish(&mut lines, &mut current);
                current.points.push(point);
            }
            Element::Line(point) => current.points.push(point),
            Element::Curve(first, second, end) => {
                let Some(&start) = current.points.last() else { continue };
                let bend = span(start, first) + span(first, second) + span(second, end);
                let steps =
                    if bend.is_finite() { most(4.0, least(96.0, (bend * unit).sqrt() * 2.0)) as usize } else { 4 };
                for step in 1..=steps {
                    let t = step as f64 / steps as f64;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    current.points.push(std::array::from_fn(|axis| {
                        (a * start[axis] + b * first[axis]) + (c * second[axis] + d * end[axis])
                    }));
                }
            }
            Element::Close => {
                let Some(&start) = current.points.first() else { continue };
                current.is_closed = true;
                finish(&mut lines, &mut current);
                current.points.push(start);
            }
        }
    }
    finish(&mut lines, &mut current);
    lines
}

pub(crate) fn trimmed(lines: Vec<Line>, from: f64, to: f64) -> Vec<Line> {
    let (low, high) = (most(0.0, least(1.0, from)), most(0.0, least(1.0, to)));
    if low <= 0.0 && high >= 1.0 {
        return lines;
    }
    if high.partial_cmp(&low) != Some(std::cmp::Ordering::Greater) {
        return Vec::new();
    }
    let mut total = 0.0;
    for line in &lines {
        line.for_each_segment(|a, b| total += span(a, b));
    }
    let (begin, end) = (low * total, high * total);
    let (mut result, mut travelled) = (Vec::new(), 0.0);
    for line in &lines {
        let mut kept = Vec::new();
        line.for_each_segment(|a, b| {
            let length = span(a, b);
            let (first, last) = (most(0.0, begin - travelled), least(length, end - travelled));
            if length > 0.0 && last > first {
                if kept.is_empty() {
                    kept.push(between(a, b, first, length));
                }
                kept.push(between(a, b, last, length));
            }
            travelled += length;
        });
        if kept.len() > 1 {
            result.push(Line { points: kept, is_closed: false });
        }
    }
    result
}

pub(crate) fn chorded(elements: &[Element]) -> Vec<Element> {
    let (mut result, mut start, mut last) = (Vec::new(), [0.0; 2], [0.0; 2]);
    for element in elements {
        match *element {
            Element::Move(point) => (start, last) = (point, point),
            Element::Line(point) => last = point,
            Element::Curve(first, second, end) => {
                split(&mut result, last, first, second, end, 0);
                last = end;
                continue;
            }
            Element::Close => last = start,
        }
        result.push(*element);
    }
    result
}

fn split(result: &mut Vec<Element>, a: Point, b: Point, c: Point, d: Point, depth: usize) {
    let (across, down) = (d[0] - a[0], d[1] - a[1]);
    let chord = across.hypot(down);
    let off = |p: Point| {
        if chord > 0.0 { ((p[0] - a[0]) * down - (p[1] - a[1]) * across).abs() / chord } else { span(a, p) }
    };
    if depth >= 8 || !(off(b) > 0.6 || off(c) > 0.6) {
        return result.push(Element::Line(d));
    }
    let middle = |p: Point, q: Point| -> Point { std::array::from_fn(|axis| (p[axis] + q[axis]) / 2.0) };
    let (ab, bc, cd) = (middle(a, b), middle(b, c), middle(c, d));
    let (abc, bcd) = (middle(ab, bc), middle(bc, cd));
    let half = middle(abc, bcd);
    split(result, a, ab, abc, half, depth + 1);
    split(result, half, bcd, cd, d, depth + 1);
}

pub(crate) fn dashed(lines: Vec<Line>, pattern: &[f64], offset: f64, measured: &[Line]) -> Vec<Line> {
    let doubled;
    let lengths: &[f64] = if pattern.len().is_multiple_of(2) {
        pattern
    } else {
        doubled = [pattern, pattern].concat();
        &doubled
    };
    let total = lengths.iter().fold(0.0, |sum, length| sum + length);
    if !(total > 0.001 && total.is_finite() && lengths.iter().all(|&length| length >= 0.0)) {
        return lines;
    }
    let periods = lines.iter().map(Line::length).sum::<f64>() / total;
    if periods * (lengths.len() / 2) as f64 > MOST_DASHES {
        return lines;
    }
    let phase = if offset.is_finite() && offset != 0.0 {
        let p = offset.rem_euclid(total);
        if p >= total { 0.0 } else { p }
    } else {
        0.0
    };
    let mut result = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let chords = measured.get(number).map_or(0.0, Line::length);
        let stretch = if chords > 0.0 { least(1.05, most(1.0, line.length() / chords)) } else { 1.0 };
        let (mut index, mut left) = (0, lengths[0] * stretch);
        if phase > 0.0 {
            let mut skip = phase * stretch;
            while skip > 0.0 {
                if skip < left {
                    left -= skip;
                    break;
                }
                skip -= left;
                index = (index + 1) % lengths.len();
                left = lengths[index] * stretch;
            }
        }
        let mut dash = Vec::new();
        line.for_each_segment(|a, b| {
            let length = span(a, b);
            if !(length > 0.0 && length < 100_000.0) {
                return;
            }
            let mut travelled = 0.0;
            while travelled < length {
                let (step, is_on) = (least(left, length - travelled), index % 2 == 0);
                if is_on && dash.is_empty() {
                    dash.push(between(a, b, travelled, length));
                }
                travelled += step;
                left -= step;
                if is_on {
                    let end = if step == 0.0 { travelled + DOT } else { travelled };
                    dash.push(between(a, b, end, length));
                }
                if left > 0.0 {
                    continue;
                }
                if !dash.is_empty() {
                    result.push(Line { points: std::mem::take(&mut dash), is_closed: false });
                }
                index = (index + 1) % lengths.len();
                left = lengths[index] * stretch;
            }
        });
        if !dash.is_empty() {
            result.push(Line { points: dash, is_closed: false });
        }
    }
    result
}

impl Pen {
    pub(crate) fn vertices_per_point(&self, _unit: f64) -> usize {
        match self.join {
            Join::Round => 6,
            Join::Miter => 4,
            Join::Bevel => 4,
        }
    }
}

pub(crate) fn stroke_buffer<T>(points: usize, per_point: usize) -> Vec<T> {
    const MAX_INITIAL_BYTES: usize = 1 << 20;
    let limit = MAX_INITIAL_BYTES / size_of::<T>().max(1);
    Vec::with_capacity(points.saturating_mul(per_point).min(limit))
}

fn disk_steps(radius: f64, unit: f64) -> usize {
    most(8.0, least(64.0, radius * unit * 3.0)) as usize
}

struct DiskTemplate {
    steps: usize,
    offsets: [Point; 64],
    upright: bool,
}

impl DiskTemplate {
    fn new(radius: f64, unit: f64, place: &crate::shape::Place) -> Self {
        let steps = disk_steps(radius, unit);
        let mut offsets = [[0.0; 2]; 64];
        let upright = place.is_upright() && place.a.is_finite() && place.d.is_finite();
        for (step, slot) in offsets[..steps].iter_mut().enumerate() {
            let angle = step as f64 / steps as f64 * 2.0 * PI;
            *slot = [angle.cos() * radius, angle.sin() * radius];
        }
        if upright {
            let mut probe = [[0.0; 2]; 64];
            for (dst, &[ox, oy]) in probe[..steps].iter_mut().zip(&offsets[..steps]) {
                *dst = [place.a * ox, place.d * oy];
            }
            let mut area = 0.0;
            for i in 0..steps {
                let a = probe[i];
                let b = probe[if i + 1 < steps { i + 1 } else { 0 }];
                area += a[0] * b[1] - b[0] * a[1];
            }
            if area < 0.0 {
                offsets[..steps].reverse();
            }
        }
        Self { steps, offsets, upright }
    }

    fn emit(&self, center: Point, place: &crate::shape::Place, buf: &mut [Point; 64], emit: &mut impl FnMut(&[Point])) {
        let slice = &mut buf[..self.steps];
        if self.upright {
            let a = place.a;
            let d = place.d;
            let tx = place.tx;
            let ty = place.ty;
            let cx = center[0];
            let cy = center[1];
            for (dst, &[ox, oy]) in slice.iter_mut().zip(&self.offsets[..self.steps]) {
                *dst = [a * (cx + ox) + tx, d * (cy + oy) + ty];
            }
            emit(slice);
        } else {
            for (dst, &[ox, oy]) in slice.iter_mut().zip(&self.offsets[..self.steps]) {
                *dst = place.point(center[0] + ox, center[1] + oy);
            }
            oriented_slice(slice);
            emit(slice);
        }
    }
}

#[inline(always)]
fn plus(a: Point, b: Point, k: f64) -> Point {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}

#[inline(always)]
fn oriented_slice(polygon: &mut [Point]) {
    let n = polygon.len();
    let mut area = 0.0;
    for index in 0..n {
        let a = polygon[index];
        let b = polygon[if index + 1 < n { index + 1 } else { 0 }];
        area += a[0] * b[1] - b[0] * a[1];
    }
    if area < 0.0 {
        polygon.reverse();
    }
}

#[inline(always)]
fn emit_oriented(polygon: &mut [Point], fixed_flip: Option<bool>, emit: &mut impl FnMut(&[Point])) {
    if polygon.len() < 3 {
        return;
    }
    match fixed_flip {
        Some(true) => polygon.reverse(),
        Some(false) => {}
        None => oriented_slice(polygon),
    }
    emit(polygon);
}

#[inline(always)]
fn ray_chord(v: Point, a: Point, b: Point) -> Point {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let denom = v[0] * dy - v[1] * dx;
    let num = a[0] * b[1] - a[1] * b[0];
    if denom.abs() > 1e-18 {
        let t = num / denom;
        if t > 0.0 && t.is_finite() {
            return [v[0] * t, v[1] * t];
        }
    }
    a
}

#[inline(always)]
fn push_disk_arc(
    at: Point,
    v0: Point,
    v1: Point,
    dot: f64,
    ccw: bool,
    offsets: &[Point],
    inv_step: f64,
    out: &mut Vec<Point>,
) {
    let steps = offsets.len();
    let tau = 2.0 * PI;
    let start_ang = v0[1].atan2(v0[0]).rem_euclid(tau);
    let end_ang = v1[1].atan2(v1[0]).rem_euclid(tau);
    let s_lo = (start_ang * inv_step).floor() as usize % steps;
    let s_hi = (s_lo + 1) % steps;
    let e_lo = (end_ang * inv_step).floor() as usize % steps;
    let e_hi = (e_lo + 1) % steps;
    let p0 = ray_chord(v0, offsets[s_lo], offsets[s_hi]);
    let p1 = ray_chord(v1, offsets[e_lo], offsets[e_hi]);
    out.push([at[0] + p0[0], at[1] + p0[1]]);
    let wrap = s_lo == e_lo && dot < 0.0;
    if ccw {
        let mut k = s_hi;
        if wrap {
            for _ in 0..steps {
                let o = offsets[k];
                out.push([at[0] + o[0], at[1] + o[1]]);
                k = (k + 1) % steps;
            }
        } else {
            let mut guard = 0usize;
            while k != e_hi && guard < steps {
                let o = offsets[k];
                out.push([at[0] + o[0], at[1] + o[1]]);
                k = (k + 1) % steps;
                guard += 1;
            }
        }
    } else {
        let mut k = s_lo;
        if wrap {
            for _ in 0..steps {
                let o = offsets[k];
                out.push([at[0] + o[0], at[1] + o[1]]);
                k = (k + steps - 1) % steps;
            }
        } else {
            let mut guard = 0usize;
            while k != e_lo && guard < steps {
                let o = offsets[k];
                out.push([at[0] + o[0], at[1] + o[1]]);
                k = (k + steps - 1) % steps;
                guard += 1;
            }
        }
    }
    out.push([at[0] + p1[0], at[1] + p1[1]]);
}

#[inline(always)]
fn push_disk_arc_buf(
    at: Point,
    v0: Point,
    v1: Point,
    dot: f64,
    ccw: bool,
    offsets: &[Point],
    inv_step: f64,
    out: &mut [Point; 70],
) -> usize {
    let steps = offsets.len();
    let tau = 2.0 * PI;
    let start_ang = v0[1].atan2(v0[0]).rem_euclid(tau);
    let end_ang = v1[1].atan2(v1[0]).rem_euclid(tau);
    let s_lo = (start_ang * inv_step).floor() as usize % steps;
    let s_hi = (s_lo + 1) % steps;
    let e_lo = (end_ang * inv_step).floor() as usize % steps;
    let e_hi = (e_lo + 1) % steps;
    let p0 = ray_chord(v0, offsets[s_lo], offsets[s_hi]);
    let p1 = ray_chord(v1, offsets[e_lo], offsets[e_hi]);
    let mut n = 0usize;
    out[n] = [at[0] + p0[0], at[1] + p0[1]];
    n += 1;
    let wrap = s_lo == e_lo && dot < 0.0;
    if ccw {
        let mut k = s_hi;
        if wrap {
            for _ in 0..steps {
                let o = offsets[k];
                out[n] = [at[0] + o[0], at[1] + o[1]];
                n += 1;
                k = (k + 1) % steps;
            }
        } else {
            let mut guard = 0usize;
            while k != e_hi && guard < steps {
                let o = offsets[k];
                out[n] = [at[0] + o[0], at[1] + o[1]];
                n += 1;
                k = (k + 1) % steps;
                guard += 1;
            }
        }
    } else {
        let mut k = s_lo;
        if wrap {
            for _ in 0..steps {
                let o = offsets[k];
                out[n] = [at[0] + o[0], at[1] + o[1]];
                n += 1;
                k = (k + steps - 1) % steps;
            }
        } else {
            let mut guard = 0usize;
            while k != e_lo && guard < steps {
                let o = offsets[k];
                out[n] = [at[0] + o[0], at[1] + o[1]];
                n += 1;
                k = (k + steps - 1) % steps;
                guard += 1;
            }
        }
    }
    out[n] = [at[0] + p1[0], at[1] + p1[1]];
    n + 1
}

#[allow(clippy::too_many_arguments)]
fn emit_outer_join(
    at: Point,
    way: Point,
    next: Point,
    prev_side: Point,
    next_side: Point,
    pen: &Pen,
    half: f64,
    steps: usize,
    offsets: &[Point],
    inv_step: f64,
    use_disk_join: bool,
    fixed_flip: Option<bool>,
    buf: &mut [Point; 70],
    arc_buf: &mut [Point; 70],
    place: &crate::shape::Place,
    emit: &mut impl FnMut(&[Point]),
) {
    let cross = way[0] * next[1] - way[1] * next[0];
    let dot = way[0] * next[0] + way[1] * next[1];
    if cross == 0.0 && dot > 0.0 {
        return;
    }
    if pen.join == Join::Round {
        if use_disk_join {
            if cross == 0.0 && dot < 0.0 {
                let v0 = [-prev_side[0], -prev_side[1]];
                let v1 = [prev_side[0], prev_side[1]];
                let arc_len = push_disk_arc_buf(at, v0, v1, dot, true, offsets, inv_step, arc_buf);
                let total = arc_len + 3;
                let wedge = &mut buf[..total];
                wedge[0] = place.point(at[0], at[1]);
                wedge[1] = place.point(at[0] + v0[0], at[1] + v0[1]);
                for (dst, p) in wedge[2..2 + arc_len].iter_mut().zip(&arc_buf[..arc_len]) {
                    *dst = place.point(p[0], p[1]);
                }
                wedge[2 + arc_len] = place.point(at[0] + v1[0], at[1] + v1[1]);
                emit_oriented(wedge, fixed_flip, emit);
                return;
            }
            let outer = if cross > 0.0 { -1.0 } else { 1.0 };
            let v0 = [prev_side[0] * outer, prev_side[1] * outer];
            let v1 = [next_side[0] * outer, next_side[1] * outer];
            let ccw = cross > 0.0;
            let arc_len = push_disk_arc_buf(at, v0, v1, dot, ccw, offsets, inv_step, arc_buf);
            let total = arc_len + 3;
            let wedge = &mut buf[..total];
            wedge[0] = place.point(at[0], at[1]);
            if ccw {
                wedge[1] = place.point(at[0] + v0[0], at[1] + v0[1]);
                for (dst, p) in wedge[2..2 + arc_len].iter_mut().zip(&arc_buf[..arc_len]) {
                    *dst = place.point(p[0], p[1]);
                }
                wedge[2 + arc_len] = place.point(at[0] + v1[0], at[1] + v1[1]);
            } else {
                wedge[1] = place.point(at[0] + v1[0], at[1] + v1[1]);
                for (dst, p) in wedge[2..2 + arc_len].iter_mut().zip(arc_buf[..arc_len].iter().rev()) {
                    *dst = place.point(p[0], p[1]);
                }
                wedge[2 + arc_len] = place.point(at[0] + v0[0], at[1] + v0[1]);
            }
            emit_oriented(wedge, fixed_flip, emit);
            return;
        }
        if cross == 0.0 && dot < 0.0 {
            let parts = most(4.0, (steps as f64 * 0.5).ceil()) as usize;
            let wedge = &mut buf[..parts + 2];
            wedge[0] = place.point(at[0], at[1]);
            for (part, corner) in wedge[1..].iter_mut().enumerate() {
                let (sin, cos) = (PI * part as f64 / parts as f64).sin_cos();
                let [x, y] =
                    plus(at, [prev_side[0] * cos - prev_side[1] * sin, prev_side[0] * sin + prev_side[1] * cos], -1.0);
                *corner = place.point(x, y);
            }
            emit_oriented(wedge, fixed_flip, emit);
            return;
        }
        let turn = cross.atan2(dot);
        let outer = if turn > 0.0 { -1.0 } else { 1.0 };
        let parts = most(1.0, (turn.abs() / (2.0 * PI) * steps as f64).ceil()) as usize;
        let wedge = &mut buf[..parts + 2];
        wedge[0] = place.point(at[0], at[1]);
        if turn > 0.0 {
            for (part, corner) in wedge[1..].iter_mut().enumerate() {
                let (sin, cos) = (turn * part as f64 / parts as f64).sin_cos();
                let [x, y] = plus(
                    at,
                    [prev_side[0] * cos - prev_side[1] * sin, prev_side[0] * sin + prev_side[1] * cos],
                    outer,
                );
                *corner = place.point(x, y);
            }
        } else {
            for (slot, part) in (0..=parts).rev().enumerate() {
                let (sin, cos) = (turn * part as f64 / parts as f64).sin_cos();
                let [x, y] = plus(
                    at,
                    [prev_side[0] * cos - prev_side[1] * sin, prev_side[0] * sin + prev_side[1] * cos],
                    outer,
                );
                wedge[1 + slot] = place.point(x, y);
            }
        }
        emit_oriented(wedge, fixed_flip, emit);
        return;
    }
    if cross == 0.0 {
        return;
    }
    let outer = if cross > 0.0 { -1.0 } else { 1.0 };
    let inner = -outer;
    let (ai, bi) = (plus(at, prev_side, inner), plus(at, next_side, inner));
    let mut inner_tri = if cross > 0.0 {
        [place.point(at[0], at[1]), place.point(ai[0], ai[1]), place.point(bi[0], bi[1])]
    } else {
        [place.point(at[0], at[1]), place.point(bi[0], bi[1]), place.point(ai[0], ai[1])]
    };
    emit_oriented(&mut inner_tri, fixed_flip, emit);
    let (a, b) = (plus(at, prev_side, outer), plus(at, next_side, outer));
    if pen.join == Join::Miter && cross.abs() > 1e-6 {
        let reach = ((b[0] - a[0]) * next[1] - (b[1] - a[1]) * next[0]) / cross;
        let tip = plus(a, way, reach);
        if reach > 0.0 && span(at, tip) <= half * pen.miter_limit {
            let mut corner = if cross > 0.0 {
                [place.point(at[0], at[1]), place.point(a[0], a[1]), place.point(tip[0], tip[1]), place.point(b[0], b[1])]
            } else {
                [place.point(at[0], at[1]), place.point(b[0], b[1]), place.point(tip[0], tip[1]), place.point(a[0], a[1])]
            };
            emit_oriented(&mut corner, fixed_flip, emit);
            return;
        }
    }
    let mut corner = if cross > 0.0 {
        [place.point(at[0], at[1]), place.point(a[0], a[1]), place.point(b[0], b[1])]
    } else {
        [place.point(at[0], at[1]), place.point(b[0], b[1]), place.point(a[0], a[1])]
    };
    emit_oriented(&mut corner, fixed_flip, emit);
}

#[allow(clippy::too_many_arguments)]
fn flush_ribbon(
    left: &mut Vec<Point>,
    right: &mut Vec<Point>,
    place: &crate::shape::Place,
    fixed_flip: Option<bool>,
    poly: &mut Vec<Point>,
    emit: &mut impl FnMut(&[Point]),
) {
    poly.clear();
    poly.reserve(left.len() + right.len());
    for &[x, y] in right.iter() {
        poly.push(place.point(x, y));
    }
    for &[x, y] in left.iter().rev() {
        poly.push(place.point(x, y));
    }
    emit_oriented(poly, fixed_flip, emit);
    left.clear();
    right.clear();
}

pub(crate) fn outline_placed(
    lines: &[Line],
    pen: &Pen,
    unit: f64,
    place: &crate::shape::Place,
    mut emit: impl FnMut(&[Point]),
) {
    let half = pen.width / 2.0;
    let has_round = pen.join == Join::Round || pen.cap == Cap::Round;
    let steps = if has_round { disk_steps(half, unit) } else { 0 };
    let inv_step = if has_round { steps as f64 / (2.0 * PI) } else { 0.0 };
    let mut raw_offsets = [[0.0; 2]; 64];
    if has_round {
        for (step, slot) in raw_offsets[..steps].iter_mut().enumerate() {
            let angle = step as f64 / steps as f64 * 2.0 * PI;
            *slot = [angle.cos() * half, angle.sin() * half];
        }
    }
    let offsets = &raw_offsets[..steps];
    let det = place.a * place.d - place.b * place.c;
    let fixed_flip = (det.is_finite() && det != 0.0).then_some(det < 0.0);
    let disk_template = (pen.cap == Cap::Round).then(|| DiskTemplate::new(half, unit, place));
    let mut disk_buf = [[0.0; 2]; 64];
    let mut wedge_buf = [[0.0; 2]; 70];
    let mut arc_buf = [[0.0; 2]; 70];
    let mut points: Vec<Point> = Vec::new();
    let mut ways: Vec<Point> = Vec::new();
    let mut sides: Vec<Point> = Vec::new();
    let mut lengths: Vec<f64> = Vec::new();
    let mut left: Vec<Point> = Vec::new();
    let mut right: Vec<Point> = Vec::new();
    let mut poly: Vec<Point> = Vec::new();
    let margin = 1e-9 * half;
    for line in lines {
        points.clear();
        for &point in &line.points {
            if points.last() != Some(&point) {
                points.push(point);
            }
        }
        if line.is_closed && points.len() > 1 && points.last() == points.first() {
            points.pop();
        }
        if points.len() < 2 {
            if let (Cap::Round, Some(&only), Some(disk)) = (pen.cap, points.first(), &disk_template) {
                disk.emit(only, place, &mut disk_buf, &mut emit);
            }
            if let (Cap::Square, Some(&only)) = (pen.cap, points.first()) {
                let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
                let mut square = corners.map(|corner| place.point(only[0] + corner[0], only[1] + corner[1]));
                emit_oriented(&mut square, fixed_flip, &mut emit);
            }
            continue;
        }
        let (head, line_tail) = (points[0], points[points.len() - 1]);
        let has_flat_ends = pen.cap == Cap::Butt && !line.is_closed;
        if line.is_closed {
            points.push(head);
        }
        ways.clear();
        sides.clear();
        lengths.clear();
        for pair in points.windows(2) {
            let length = span(pair[0], pair[1]);
            let way = [(pair[1][0] - pair[0][0]) / length, (pair[1][1] - pair[0][1]) / length];
            ways.push(way);
            sides.push([-way[1] * half, way[0] * half]);
            lengths.push(length);
        }
        let seg_count = sides.len();
        let line_start_cap = if line.is_closed || pen.cap == Cap::Round { Cap::Butt } else { pen.cap };
        let line_end_cap = if line.is_closed || pen.cap == Cap::Round { Cap::Butt } else { pen.cap };
        let mut prev_pull = 0.0;
        let first_pt = if line_start_cap == Cap::Square {
            plus(points[0], ways[0], -half)
        } else {
            points[0]
        };
        left.clear();
        right.clear();
        left.push(plus(first_pt, sides[0], 1.0));
        right.push(plus(first_pt, sides[0], -1.0));
        for joint in 1..seg_count {
            let before = joint - 1;
            let at = points[joint];
            let (way, next) = (ways[before], ways[joint]);
            let (prev_side, next_side) = (sides[before], sides[joint]);
            let cross = way[0] * next[1] - way[1] * next[0];
            let dot = way[0] * next[0] + way[1] * next[1];
            let t = if dot > 0.0 { cross.abs() / (1.0 + dot) } else { f64::INFINITY };
            let pull = half * t;
            let avail_prev = lengths[before] - prev_pull + if before == 0 && line_start_cap == Cap::Square { half } else { 0.0 };
            let avail_next = lengths[joint] + if joint == seg_count - 1 && line_end_cap == Cap::Square { half } else { 0.0 };
            let is_near_end = has_flat_ends && least(span(at, head), span(at, line_tail)) < pen.width;
            if dot > 0.0 && pull.is_finite() && pull + margin < avail_prev && pull + margin < avail_next {
                if cross == 0.0 {
                    continue;
                }
                let outer = if cross > 0.0 { -1.0 } else { 1.0 };
                let inner_pt = plus(plus(at, prev_side, -outer), way, -pull);
                let (outer_rail, inner_rail) = if outer > 0.0 {
                    (&mut left, &mut right)
                } else {
                    (&mut right, &mut left)
                };
                inner_rail.push(inner_pt);
                match pen.join {
                    Join::Round => {
                        let v0 = [prev_side[0] * outer, prev_side[1] * outer];
                        let v1 = [next_side[0] * outer, next_side[1] * outer];
                        outer_rail.push([at[0] + v0[0], at[1] + v0[1]]);
                        if !is_near_end {
                            push_disk_arc(at, v0, v1, dot, cross > 0.0, offsets, inv_step, outer_rail);
                        } else {
                            let turn = cross.atan2(dot);
                            let parts = most(1.0, (turn.abs() / (2.0 * PI) * steps as f64).ceil()) as usize;
                            for part in 1..parts {
                                let (sin, cos) = (turn * part as f64 / parts as f64).sin_cos();
                                let [x, y] = plus(
                                    at,
                                    [prev_side[0] * cos - prev_side[1] * sin, prev_side[0] * sin + prev_side[1] * cos],
                                    outer,
                                );
                                outer_rail.push([x, y]);
                            }
                        }
                        outer_rail.push([at[0] + v1[0], at[1] + v1[1]]);
                    }
                    Join::Miter => {
                        let a = plus(at, prev_side, outer);
                        let tip = plus(a, way, pull);
                        if cross.abs() > 1e-6 && pull > 0.0 && span(at, tip) <= half * pen.miter_limit {
                            outer_rail.push(tip);
                        } else {
                            outer_rail.push(a);
                            outer_rail.push(plus(at, next_side, outer));
                        }
                    }
                    Join::Bevel => {
                        outer_rail.push(plus(at, prev_side, outer));
                        outer_rail.push(plus(at, next_side, outer));
                    }
                }
                prev_pull = pull;
            } else {
                left.push(plus(at, prev_side, 1.0));
                right.push(plus(at, prev_side, -1.0));
                flush_ribbon(&mut left, &mut right, place, fixed_flip, &mut poly, &mut emit);
                emit_outer_join(
                    at,
                    way,
                    next,
                    prev_side,
                    next_side,
                    pen,
                    half,
                    steps,
                    offsets,
                    inv_step,
                    !is_near_end,
                    fixed_flip,
                    &mut wedge_buf,
                    &mut arc_buf,
                    place,
                    &mut emit,
                );
                prev_pull = 0.0;
                left.push(plus(at, next_side, 1.0));
                right.push(plus(at, next_side, -1.0));
            }
        }
        let last = seg_count - 1;
        let tail = points[seg_count];
        let last_pt = if line_end_cap == Cap::Square {
            plus(tail, ways[last], half)
        } else {
            tail
        };
        left.push(plus(last_pt, sides[last], 1.0));
        right.push(plus(last_pt, sides[last], -1.0));
        flush_ribbon(&mut left, &mut right, place, fixed_flip, &mut poly, &mut emit);
        if !line.is_closed && pen.cap == Cap::Round {
            if let Some(disk) = &disk_template {
                disk.emit(head, place, &mut disk_buf, &mut emit);
                disk.emit(tail, place, &mut disk_buf, &mut emit);
            }
        }
        if line.is_closed {
            emit_outer_join(
                head,
                ways[last],
                ways[0],
                sides[last],
                sides[0],
                pen,
                half,
                steps,
                offsets,
                inv_step,
                true,
                fixed_flip,
                &mut wedge_buf,
                &mut arc_buf,
                place,
                &mut emit,
            );
        }
    }
}

pub fn path_coverage(
    elements: &[Element],
    even_odd: bool,
    place: &crate::shape::Place,
    unit: f64,
    area: &crate::canvas::Area,
) -> crate::runs::Runs {
    if !(unit > 0.0 && unit.is_finite()) || area.is_empty() {
        return crate::runs::Runs::new(area.rows.start);
    }
    let lines = polylines(elements, unit);
    let (left, top) = (area.columns.start as f64, area.rows.start as f64);
    let total_edges: usize = lines.iter().map(|line| line.points.len()).sum();
    let mut edges = Vec::with_capacity(total_edges);
    for line in &lines {
        crate::runs::push_placed_polygon_edges(&line.points, place, left, top, &mut edges);
    }
    crate::runs::fill_edges(edges, even_odd, area)
}

pub fn stroke_coverage(
    elements: &[Element],
    pen: &Pen,
    dash: &[f64],
    offset: f64,
    place: &crate::shape::Place,
    unit: f64,
    area: &crate::canvas::Area,
) -> crate::runs::Runs {
    if !(pen.width > 0.0 && pen.width.is_finite() && unit > 0.0 && unit.is_finite()) || area.is_empty() {
        return crate::runs::Runs::new(area.rows.start);
    }
    let mut lines = polylines(elements, unit);
    if !dash.is_empty() {
        lines = dashed(lines, dash, offset, &polylines(&chorded(elements), 1.0));
    }
    let (left, top) = (area.columns.start as f64, area.rows.start as f64);
    let total_pts: usize = lines.iter().map(|line| line.points.len()).sum();
    let mut edges = stroke_buffer(total_pts, pen.vertices_per_point(unit));
    outline_placed(&lines, pen, unit, place, |polygon| {
        crate::runs::push_polygon_edges(polygon, left, top, &mut edges);
    });
    crate::runs::fill_edges(edges, false, area)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_buffers_limit_the_estimate_but_keep_every_vertex() {
        use crate::runs::Edge;
        let pen = Pen { width: 48., cap: Cap::Round, join: Join::Round, miter_limit: 1. };
        let per_point = pen.vertices_per_point(1.);
        let mut vertices = stroke_buffer::<Point>(2048, per_point);
        assert!(vertices.capacity() * size_of::<Point>() <= 1 << 20);
        assert!(stroke_buffer::<Edge>(usize::MAX, per_point).capacity() * size_of::<Edge>() <= 1 << 20);
        assert!(stroke_buffer::<usize>(100_000, 3).capacity() * size_of::<usize>() <= 1 << 20);
        assert_eq!(stroke_buffer::<Point>(2, per_point).capacity(), 2 * per_point);
        let place = crate::shape::Place { a: 1., b: 0., c: 0., d: 1., tx: 0., ty: 0. };
        let points = (0..2048).map(|i| [i as f64, (i % 2) as f64]).collect();
        let line = Line { points, is_closed: true };
        let mut polys = 0usize;
        outline_placed(&[line], &pen, 1., &place, |polygon| {
            polys += 1;
            vertices.extend_from_slice(polygon);
        });
        assert!(polys > 0);
        assert!(vertices.len() >= 2048);
        assert!(vertices.len() < 2048 * (4 + disk_steps(pen.width * 0.5, 1.)));
    }

    #[test]
    fn a_line_with_more_than_a_million_dashes_stays_whole() {
        let line = |end| Line { points: vec![[0.0, 0.0], [end, 0.0]], is_closed: false };
        let count = |lines: &[f64], pattern: &[f64]| {
            let lines = || lines.iter().map(|&end| line(end)).collect::<Vec<_>>();
            dashed(lines(), pattern, 0.0, &lines()).len()
        };
        assert_eq!(count(&[90_000.0], &[0.5, 0.5]), 90_000);
        assert_eq!(count(&[90_000.0], &[0.04, 0.04]), 1);
        assert_eq!(count(&[90_000.0], &[0.06, 0.06, 0.02, 0.02]), 1);
        assert_eq!(count(&[60_000.0, 60_000.0], &[0.05, 0.05]), 2);
    }

    fn strokes(elements: &[Element], cap: Cap, dash: &[f64]) -> Vec<[f64; 4]> {
        let mut lines = polylines(elements, 1.);
        if !dash.is_empty() {
            lines = dashed(lines, dash, 0.0, &polylines(&chorded(elements), 1.));
        }
        let pen = Pen { width: 4., cap, join: Join::Miter, miter_limit: 4. };
        let place = crate::shape::Place { a: 1., b: 0., c: 0., d: 1., tx: 0., ty: 0. };
        let mut boxes = Vec::new();
        outline_placed(&lines, &pen, 1., &place, |polygon| {
            let edge = |axis: usize, pick: fn(f64, f64) -> f64| polygon.iter().map(|point| point[axis]).reduce(pick).unwrap();
            boxes.push([edge(0, f64::min), edge(1, f64::min), edge(0, f64::max), edge(1, f64::max)].map(|side| (side * 10.).round() / 10.));
        });
        boxes
    }

    #[test]
    fn dashes_without_a_length_show_their_square_ends() {
        let across = [Element::Move([10., 10.]), Element::Line([40., 10.])];
        assert_eq!(strokes(&across, Cap::Square, &[0., 12.]), [10., 22., 34.].map(|x| [x - 2., 8., x + 2., 12.]));
        let slanted = [Element::Move([10., 10.]), Element::Line([18., 18.])];
        assert_eq!(strokes(&slanted, Cap::Square, &[0., 20.]), [[7.2, 7.2, 12.8, 12.8]]);
    }

    #[test]
    fn a_path_without_a_length_shows_its_ends() {
        let dot = [Element::Move([10., 10.]), Element::Line([10., 10.])];
        let closed = [Element::Move([10., 10.]), Element::Close];
        for path in [&dot, &closed] {
            for cap in [Cap::Square, Cap::Round] {
                assert_eq!(strokes(path, cap, &[]), [[8., 8., 12., 12.]], "{path:?} {cap:?}");
            }
            assert!(strokes(path, Cap::Butt, &[]).is_empty());
        }
    }

    fn oriented_ref(mut polygon: Vec<Point>) -> Vec<Point> {
        let mut area = 0.0;
        for (index, &a) in polygon.iter().enumerate() {
            let b = polygon[(index + 1) % polygon.len()];
            area += a[0] * b[1] - b[0] * a[1];
        }
        if area < 0.0 {
            polygon.reverse();
        }
        polygon
    }

    fn disk_ref(center: Point, radius: f64, unit: f64) -> Vec<Point> {
        let steps = most(8.0, least(64.0, radius * unit * 3.0)) as usize;
        (0..steps)
            .map(|step| {
                let angle = step as f64 / steps as f64 * 2.0 * PI;
                [center[0] + angle.cos() * radius, center[1] + angle.sin() * radius]
            })
            .collect()
    }

    fn wedge_ref(center: Point, [way, next]: [Point; 2], side: Point, radius: f64, unit: f64) -> Vec<Point> {
        let steps = most(8.0, least(64.0, radius * unit * 3.0)).floor();
        let turn = (way[0] * next[1] - way[1] * next[0]).atan2(way[0] * next[0] + way[1] * next[1]);
        let parts = most(1.0, (turn.abs() / (2.0 * PI) * steps).ceil()) as usize;
        let arc = (0..=parts).map(|part| {
            let (sin, cos) = (turn * part as f64 / parts as f64).sin_cos();
            let arm = [side[0] * cos - side[1] * sin, side[0] * sin + side[1] * cos];
            plus(center, arm, if turn > 0.0 { -1.0 } else { 1.0 })
        });
        std::iter::once(center).chain(arc).collect()
    }

    fn outline_placed_ref(lines: &[Line], pen: &Pen, unit: f64, place: &crate::shape::Place) -> Vec<Vec<Point>> {
        let half = pen.width / 2.0;
        let mut raw: Vec<Vec<Point>> = Vec::new();
        for line in lines {
            let mut points: Vec<Point> = Vec::new();
            for &point in &line.points {
                if points.last() != Some(&point) {
                    points.push(point);
                }
            }
            if line.is_closed && points.len() > 1 && points.last() == points.first() {
                points.pop();
            }
            if points.len() < 2 {
                if let (Cap::Round, Some(&only)) = (pen.cap, points.first()) {
                    raw.push(disk_ref(only, half, unit));
                }
                if let (Cap::Square, Some(&only)) = (pen.cap, points.first()) {
                    raw.push([[-half, -half], [half, -half], [half, half], [-half, half]].map(|corner| plus(only, corner, 1.0)).to_vec());
                }
                continue;
            }
            let (head, tail) = (points[0], points[points.len() - 1]);
            if line.is_closed {
                points.push(head);
            }
            let ways: Vec<Point> = points
                .windows(2)
                .map(|pair| {
                    let length = span(pair[0], pair[1]);
                    std::array::from_fn(|axis| (pair[1][axis] - pair[0][axis]) / length)
                })
                .collect();
            let sides: Vec<Point> = ways.iter().map(|way| [-way[1] * half, way[0] * half]).collect();
            for (pair, &side) in points.windows(2).zip(&sides) {
                raw.push(vec![
                    plus(pair[0], side, 1.0),
                    plus(pair[1], side, 1.0),
                    plus(pair[1], side, -1.0),
                    plus(pair[0], side, -1.0),
                ]);
            }
            for joint in usize::from(!line.is_closed)..sides.len() {
                let (before, at) = ((joint + sides.len() - 1) % sides.len(), points[joint]);
                if pen.join == Join::Round {
                    let is_near_an_end = span(at, head) < pen.width || span(at, tail) < pen.width;
                    raw.push(if pen.cap == Cap::Butt && !line.is_closed && is_near_an_end {
                        wedge_ref(at, [ways[before], ways[joint]], sides[before], half, unit)
                    } else {
                        disk_ref(at, half, unit)
                    });
                    continue;
                }
                let (way, next) = (ways[before], ways[joint]);
                let cross = way[0] * next[1] - way[1] * next[0];
                for sign in [1.0, -1.0] {
                    let (a, b) = (plus(at, sides[before], sign), plus(at, sides[joint], sign));
                    if pen.join == Join::Miter && cross.abs() > 1e-6 {
                        let reach = ((b[0] - a[0]) * next[1] - (b[1] - a[1]) * next[0]) / cross;
                        let tip = plus(a, way, reach);
                        if reach > 0.0 && span(at, tip) <= half * pen.miter_limit {
                            raw.push(vec![at, a, tip, b]);
                            continue;
                        }
                    }
                    raw.push(vec![at, a, b]);
                }
            }
            if line.is_closed {
                continue;
            }
            let last = sides.len() - 1;
            match pen.cap {
                Cap::Butt => {}
                Cap::Round => raw.extend([disk_ref(head, half, unit), disk_ref(tail, half, unit)]),
                Cap::Square => {
                    let (back, ahead) = (plus(head, ways[0], -half), plus(tail, ways[last], half));
                    raw.extend([
                        vec![
                            plus(back, sides[0], 1.0),
                            plus(head, sides[0], 1.0),
                            plus(head, sides[0], -1.0),
                            plus(back, sides[0], -1.0),
                        ],
                        vec![
                            plus(tail, sides[last], 1.0),
                            plus(ahead, sides[last], 1.0),
                            plus(ahead, sides[last], -1.0),
                            plus(tail, sides[last], -1.0),
                        ],
                    ]);
                }
            }
        }
        raw.into_iter()
            .map(|polygon| oriented_ref(polygon.into_iter().map(|[x, y]| place.point(x, y)).collect()))
            .collect()
    }

    #[test]
    fn randomized_outline_placed_matches_scalar_reference() {
        struct Rng(u64);
        impl Rng {
            fn u64(&mut self) -> u64 {
                self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                self.0
            }
            fn f64(&mut self) -> f64 {
                ((self.u64() >> 40) as f64) / ((1u32 << 24) as f64)
            }
        }
        let mut rng = Rng(0x517c_c1b7_2722_0a95);
        let caps = [Cap::Butt, Cap::Round, Cap::Square];
        let joins = [Join::Miter, Join::Round, Join::Bevel];
        let raster_area = crate::canvas::Area { columns: -40..140, rows: -40..140 };
        let to_grid = |runs: &crate::runs::Runs| -> Vec<f32> {
            let w = (raster_area.columns.end - raster_area.columns.start) as usize;
            let h = (raster_area.rows.end - raster_area.rows.start) as usize;
            let mut grid = vec![0.0_f32; w * h];
            for y in raster_area.rows.clone() {
                for r in runs.row(y) {
                    let row_off = (y - raster_area.rows.start) as usize * w;
                    for x in r.start.max(raster_area.columns.start)..r.end.min(raster_area.columns.end) {
                        grid[row_off + (x - raster_area.columns.start) as usize] = r.value;
                    }
                }
            }
            grid
        };
        let w = (raster_area.columns.end - raster_area.columns.start) as usize;
        let h = (raster_area.rows.end - raster_area.rows.start) as usize;
        let check_case = |label: &str, lines: &[Line], pen: &Pen, unit: f64, place: &crate::shape::Place| {
            let mut got_polys = Vec::new();
            outline_placed(lines, pen, unit, place, |poly| got_polys.push(poly.to_vec()));
            let want_polys = outline_placed_ref(lines, pen, unit, place);
            let got = to_grid(&crate::runs::fill(&got_polys, false, &raster_area));
            let want = to_grid(&crate::runs::fill(&want_polys, false, &raster_area));
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let idx = y * w + x;
                    let gv = got[idx];
                    let wv = want[idx];
                    if wv == 1.0 && gv < 0.99 {
                        let interior = want[idx - 1] == 1.0
                            && want[idx + 1] == 1.0
                            && want[idx - w] == 1.0
                            && want[idx + w] == 1.0;
                        assert!(
                            !interior,
                            "interior pinhole on {label} at ({}, {}): got={gv} want={wv}",
                            x as i64 + raster_area.columns.start,
                            y as i64 + raster_area.rows.start
                        );
                    }
                }
            }
        };
        let identity = crate::shape::Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };
        for cap in caps {
            for join in joins {
                for width in [1.5, 6.0, 14.0, 28.0] {
                    let pen = Pen { width, cap, join, miter_limit: 4.0 };
                    for angle_deg in [175.0_f64, 177.0, 179.0, 180.0] {
                        let rad = (180.0 - angle_deg).to_radians();
                        let hairpin = vec![Line {
                            points: vec![[10.0, 50.0], [80.0, 50.0], [80.0 - 70.0 * rad.cos(), 50.0 + 70.0 * rad.sin()]],
                            is_closed: false,
                        }];
                        check_case(&format!("hairpin_{angle_deg}_{cap:?}_{join:?}_{width}"), &hairpin, &pen, 1.0, &identity);
                    }
                    let fig8 = vec![Line {
                        points: vec![[20.0, 20.0], [80.0, 80.0], [80.0, 20.0], [20.0, 80.0]],
                        is_closed: true,
                    }];
                    check_case(&format!("fig8_{cap:?}_{join:?}_{width}"), &fig8, &pen, 1.0, &identity);
                    let star_pts: Vec<Point> = (0..10)
                        .map(|i| {
                            let r = if i % 2 == 0 { 42.0 } else { 14.0 };
                            let a = i as f64 / 10.0 * 2.0 * PI;
                            [50.0 + r * a.cos(), 50.0 + r * a.sin()]
                        })
                        .collect();
                    let star = vec![Line { points: star_pts, is_closed: true }];
                    check_case(&format!("star_{cap:?}_{join:?}_{width}"), &star, &pen, 1.0, &identity);
                    let tiny_sq = vec![Line {
                        points: vec![[48.0, 48.0], [52.0, 48.0], [52.0, 52.0], [48.0, 52.0]],
                        is_closed: true,
                    }];
                    check_case(&format!("tiny_sq_{cap:?}_{join:?}_{width}"), &tiny_sq, &pen, 1.0, &identity);
                    let tiny_segs = vec![Line {
                        points: vec![
                            [10.0, 50.0],
                            [10.0 + 0.04 * width, 50.0],
                            [10.0 + 0.08 * width, 50.0 + 0.04 * width],
                            [50.0, 50.0 + 0.04 * width],
                            [50.0 + 0.03 * width, 50.0],
                            [90.0, 80.0],
                        ],
                        is_closed: false,
                    }];
                    check_case(&format!("tiny_segs_{cap:?}_{join:?}_{width}"), &tiny_segs, &pen, 1.0, &identity);
                    let tight_circle: Vec<Point> = (0..16)
                        .map(|i| {
                            let a = i as f64 / 16.0 * 2.0 * PI;
                            [50.0 + 3.0 * a.cos(), 50.0 + 3.0 * a.sin()]
                        })
                        .collect();
                    check_case(
                        &format!("tight_circle_{cap:?}_{join:?}_{width}"),
                        &[Line { points: tight_circle, is_closed: true }],
                        &pen,
                        1.0,
                        &identity,
                    );
                }
            }
        }
        for case in 0..560 {
            let cap = caps[case % 3];
            let join = joins[(case / 3) % 3];
            let pen = Pen {
                width: 0.5 + rng.f64() * 14.0,
                cap,
                join,
                miter_limit: 1.0 + rng.f64() * 14.0,
            };
            let unit = 0.5 + rng.f64() * 3.0;
            let place = match case % 5 {
                0 => crate::shape::Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: rng.f64() * 20.0 - 10.0, ty: rng.f64() * 20.0 - 10.0 },
                1 => crate::shape::Place { a: -1.5, b: 0.0, c: 0.0, d: 2.0, tx: 100.0, ty: -12.0 },
                2 => crate::shape::Place { a: 2.0, b: 0.0, c: 0.0, d: -1.25, tx: -5.0, ty: 100.0 },
                3 => {
                    let (s, c) = (rng.f64() * 2.0 * PI).sin_cos();
                    crate::shape::Place { a: c * 1.1, b: s * 1.1, c: -s * 1.1, d: c * 1.1, tx: 30.0, ty: 20.0 }
                }
                _ => crate::shape::Place { a: 1.0, b: 0.25, c: -0.35, d: 0.9, tx: 10.0, ty: 10.0 },
            };
            let mut elems = Vec::new();
            let contours = 1 + (rng.u64() % 3) as usize;
            for c in 0..contours {
                let p0 = [rng.f64() * 70.0 + 10.0, rng.f64() * 70.0 + 10.0];
                elems.push(Element::Move(p0));
                if case % 17 == 0 && c == 0 {
                    elems.push(Element::Line(p0));
                    continue;
                }
                let segs = 2 + (rng.u64() % 8) as usize;
                for _ in 0..segs {
                    if rng.u64().is_multiple_of(3) {
                        let c1 = [rng.f64() * 70.0 + 10.0, rng.f64() * 70.0 + 10.0];
                        let c2 = [rng.f64() * 70.0 + 10.0, rng.f64() * 70.0 + 10.0];
                        let end = [rng.f64() * 70.0 + 10.0, rng.f64() * 70.0 + 10.0];
                        elems.push(Element::Curve(c1, c2, end));
                    } else if rng.u64().is_multiple_of(7) {
                        let prev = [rng.f64() * 70.0 + 10.0, rng.f64() * 70.0 + 10.0];
                        let len = rng.f64() * 0.08 * pen.width;
                        let ang = rng.f64() * 2.0 * PI;
                        elems.push(Element::Line([prev[0] + len * ang.cos(), prev[1] + len * ang.sin()]));
                    } else {
                        elems.push(Element::Line([rng.f64() * 70.0 + 10.0, rng.f64() * 70.0 + 10.0]));
                    }
                }
                if rng.u64().is_multiple_of(2) {
                    elems.push(Element::Close);
                }
            }
            let mut lines = polylines(&elems, unit);
            if case % 4 == 1 {
                let a = rng.f64() * 0.4;
                let b = a + 0.15 + rng.f64() * 0.45;
                lines = trimmed(lines, a, b);
            }
            if case % 4 == 2 {
                let pat = if case % 8 == 2 { vec![4.0, 2.5, 1.5] } else { vec![5.0, 3.0] };
                lines = dashed(lines, &pat, 0.0, &polylines(&chorded(&elems), 1.0));
            }
            check_case(&format!("rand_{case}_{cap:?}_{join:?}"), &lines, &pen, unit, &place);
        }
    }

    #[test]
    fn dashed_supports_positive_and_negative_offsets() {
        let base = vec![Line { points: vec![[0.0, 0.0], [30.0, 0.0]], is_closed: false }];
        let spans = |offset: f64| -> Vec<(i64, i64)> {
            dashed(base.clone(), &[10.0, 5.0], offset, &base)
                .into_iter()
                .map(|l| (l.points.first().unwrap()[0].round() as i64, l.points.last().unwrap()[0].round() as i64))
                .collect()
        };
        assert_eq!(spans(0.0), vec![(0, 10), (15, 25)]);
        assert_eq!(spans(3.0), vec![(0, 7), (12, 22), (27, 30)]);
        assert_eq!(spans(10.0), vec![(5, 15), (20, 30)]);
        assert_eq!(spans(12.0), vec![(3, 13), (18, 28)]);
        assert_eq!(spans(-3.0), spans(12.0));
        assert_eq!(spans(15.0), spans(0.0));
        assert_eq!(spans(-15.0), spans(0.0));
        assert_eq!(spans(f64::NAN), spans(0.0));
    }

    #[test]
    fn path_and_stroke_coverage_match_canvas_rasterization() {
        use crate::canvas::{Area, Canvas};
        use crate::shape::Place;

        let elements = [
            Element::Move([4.0, 4.0]),
            Element::Line([20.0, 4.0]),
            Element::Line([20.0, 16.0]),
            Element::Line([4.0, 16.0]),
            Element::Close,
        ];
        let place = Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };
        let area = Area { columns: 0..24, rows: 0..20 };
        let color = [0.2, 0.5, 0.8, 1.0];

        let cov = path_coverage(&elements, false, &place, 1.0, &area);
        let mut from_cov = Canvas::new(0, 0, 24, 20).unwrap();
        from_cov.fill(color, &cov);
        let mut direct = Canvas::new(0, 0, 24, 20).unwrap();
        direct.fill_path(&elements, color, false, &place, 1.0);
        assert_eq!(from_cov.bytes(), direct.bytes());

        let pen = Pen { width: 2.0, cap: Cap::Butt, join: Join::Miter, miter_limit: 4.0 };
        let scov = stroke_coverage(&elements, &pen, &[6.0, 4.0], 2.0, &place, 1.0, &area);
        let mut from_scov = Canvas::new(0, 0, 24, 20).unwrap();
        from_scov.fill(color, &scov);
        let mut direct_s = Canvas::new(0, 0, 24, 20).unwrap();
        direct_s.stroke_path_offset(&elements, color, &pen, 0.0..1.0, &[6.0, 4.0], 2.0, &place, 1.0);
        assert_eq!(from_scov.bytes(), direct_s.bytes());

        let empty_area = Area { columns: 0..0, rows: 0..0 };
        assert!(path_coverage(&elements, false, &place, 1.0, &empty_area).is_empty());
        assert!(stroke_coverage(&elements, &pen, &[], 0.0, &place, 0.0, &area).is_empty());
    }
}
