use crate::number::{least, most};
use std::f64::consts::PI;

pub type Point = [f64; 2];

const MOST_DASHES: f64 = 1_000_000.0;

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
    fn walk(&self) -> Vec<Point> {
        let mut walk = self.points.clone();
        if self.is_closed {
            walk.extend(self.points.first());
        }
        walk
    }

    fn length(&self) -> f64 {
        self.walk().windows(2).fold(0.0, |sum, pair| sum + span(pair[0], pair[1]))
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
        if line.points.len() > 1 {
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
    let walks: Vec<Vec<Point>> = lines.iter().map(Line::walk).collect();
    let total = walks.iter().flat_map(|walk| walk.windows(2)).fold(0.0, |sum, pair| sum + span(pair[0], pair[1]));
    let (begin, end) = (low * total, high * total);
    let (mut result, mut travelled) = (Vec::new(), 0.0);
    for walk in walks {
        let mut kept = Vec::new();
        for pair in walk.windows(2) {
            let length = span(pair[0], pair[1]);
            let (first, last) = (most(0.0, begin - travelled), least(length, end - travelled));
            if length > 0.0 && last > first {
                if kept.is_empty() {
                    kept.push(between(pair[0], pair[1], first, length));
                }
                kept.push(between(pair[0], pair[1], last, length));
            }
            travelled += length;
        }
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

pub(crate) fn dashed(lines: Vec<Line>, pattern: &[f64], measured: &[Line]) -> Vec<Line> {
    let lengths = if pattern.len().is_multiple_of(2) { pattern.to_vec() } else { [pattern, pattern].concat() };
    let total = lengths.iter().fold(0.0, |sum, length| sum + length);
    if !(total > 0.001 && total.is_finite() && lengths.iter().all(|&length| length >= 0.0)) {
        return lines;
    }
    let periods = lines.iter().map(Line::length).sum::<f64>() / total;
    if periods * (lengths.len() / 2) as f64 > MOST_DASHES {
        return lines;
    }
    let mut result = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let chords = measured.get(number).map_or(0.0, Line::length);
        let stretch = if chords > 0.0 { least(1.05, most(1.0, line.length() / chords)) } else { 1.0 };
        let (mut index, mut left, mut dash) = (0, lengths[0] * stretch, Vec::new());
        for pair in line.walk().windows(2) {
            let (a, b, length) = (pair[0], pair[1], span(pair[0], pair[1]));
            if !(length > 0.0 && length < 100_000.0) {
                continue;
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
                    dash.push(between(a, b, travelled, length));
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
        }
        if !dash.is_empty() {
            result.push(Line { points: dash, is_closed: false });
        }
    }
    result
}

fn disk(center: Point, radius: f64, unit: f64) -> Vec<Point> {
    let steps = most(8.0, least(64.0, radius * unit * 3.0)) as usize;
    (0..steps)
        .map(|step| {
            let angle = step as f64 / steps as f64 * 2.0 * PI;
            [center[0] + angle.cos() * radius, center[1] + angle.sin() * radius]
        })
        .collect()
}

fn plus(a: Point, b: Point, k: f64) -> Point {
    std::array::from_fn(|axis| a[axis] + b[axis] * k)
}

pub(crate) fn outline(lines: &[Line], pen: &Pen, unit: f64) -> Vec<Vec<Point>> {
    let half = pen.width / 2.0;
    let mut result = Vec::new();
    for line in lines {
        let mut points: Vec<Point> = Vec::with_capacity(line.points.len());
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
                result.push(disk(only, half, unit));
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
                [(pair[1][0] - pair[0][0]) / length, (pair[1][1] - pair[0][1]) / length]
            })
            .collect();
        let sides: Vec<Point> = ways.iter().map(|way| [-way[1] * half, way[0] * half]).collect();
        for (pair, &side) in points.windows(2).zip(&sides) {
            let (a, b) = (pair[0], pair[1]);
            result.push(vec![plus(a, side, 1.0), plus(b, side, 1.0), plus(b, side, -1.0), plus(a, side, -1.0)]);
        }
        for joint in usize::from(!line.is_closed)..sides.len() {
            let (before, at) = ((joint + sides.len() - 1) % sides.len(), points[joint]);
            if pen.join == Join::Round {
                result.push(disk(at, half, unit));
                continue;
            }
            let (way, next) = (ways[before], ways[joint]);
            let cross = way[0] * next[1] - way[1] * next[0];
            for sign in [1.0, -1.0] {
                let (a, b) = (plus(at, sides[before], sign), plus(at, sides[joint], sign));
                let mut corner = vec![at, a, b];
                if pen.join == Join::Miter && cross.abs() > 1e-6 {
                    let reach = ((b[0] - a[0]) * next[1] - (b[1] - a[1]) * next[0]) / cross;
                    let tip = plus(a, way, reach);
                    if reach > 0.0 && span(at, tip) <= half * pen.miter_limit {
                        corner = vec![at, a, tip, b];
                    }
                }
                result.push(corner);
            }
        }
        if line.is_closed {
            continue;
        }
        let last = sides.len() - 1;
        match pen.cap {
            Cap::Butt => {}
            Cap::Round => result.extend([disk(head, half, unit), disk(tail, half, unit)]),
            Cap::Square => {
                let (back, ahead) = (plus(head, ways[0], -half), plus(tail, ways[last], half));
                let quad = |a: Point, b: Point, side: Point| {
                    vec![plus(a, side, 1.0), plus(b, side, 1.0), plus(b, side, -1.0), plus(a, side, -1.0)]
                };
                result.extend([quad(back, head, sides[0]), quad(tail, ahead, sides[last])]);
            }
        }
    }
    result
}

pub(crate) fn oriented(mut polygon: Vec<Point>) -> Vec<Point> {
    let mut area = 0.0;
    for (index, a) in polygon.iter().enumerate() {
        let b = polygon[if index + 1 < polygon.len() { index + 1 } else { 0 }];
        area += a[0] * b[1] - b[0] * a[1];
    }
    if area < 0.0 {
        polygon.reverse();
    }
    polygon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_with_more_than_a_million_dashes_stays_whole() {
        let line = |end| Line { points: vec![[0.0, 0.0], [end, 0.0]], is_closed: false };
        let count = |lines: &[f64], pattern: &[f64]| {
            let lines = || lines.iter().map(|&end| line(end)).collect::<Vec<_>>();
            dashed(lines(), pattern, &lines()).len()
        };
        assert_eq!(count(&[90_000.0], &[0.5, 0.5]), 90_000);
        assert_eq!(count(&[90_000.0], &[0.04, 0.04]), 1);
        assert_eq!(count(&[90_000.0], &[0.06, 0.06, 0.02, 0.02]), 1);
        assert_eq!(count(&[60_000.0, 60_000.0], &[0.05, 0.05]), 2);
    }
}
