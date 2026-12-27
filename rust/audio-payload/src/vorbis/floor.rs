use super::book::{Bits, Book, width};
use crate::Error;
use std::{f64::consts::PI, sync::LazyLock};

pub(super) enum Floor {
    Curve(Curve),
    Lines(Lines),
}
pub(super) enum Shape {
    Curve(Vec<f32>),
    Lines(Vec<i32>),
}
pub(super) struct Curve {
    order: usize,
    amp: usize,
    loudest: usize,
    choices: Vec<usize>,
    maps: [(Vec<usize>, Vec<f64>); 2],
}
#[derive(Clone)]
struct Group {
    count: usize,
    width: usize,
    master: usize,
    books: Vec<Option<usize>>,
}
pub(super) struct Lines {
    parts: Vec<Group>,
    step: i32,
    range: i32,
    points: Vec<i32>,
    order: Vec<usize>,
    neighbors: Vec<(usize, usize)>,
}
static LEVELS: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| 10.0f64.powf((i as f64 - 255.0) * 140.0 / 256.0 / 20.0) as f32)
});
impl Floor {
    pub fn new(b: &mut Bits<'_>, books: &[Book], sizes: [usize; 2]) -> Result<Self, Error> {
        match b.read(16) {
            0 => {
                let order = b.read(8);
                let rate = b.read(16);
                let map_size = b.read(16);
                let amp = b.read(6);
                let loudest = b.read(8);
                let choices: Vec<_> = (0..b.read(4) + 1).map(|_| b.read(8)).collect();
                if order == 0
                    || rate == 0
                    || map_size == 0
                    || !(1..=32).contains(&amp)
                    || choices
                        .iter()
                        .any(|&i| !books.get(i).is_some_and(|s| s.has_values))
                {
                    return Err(Error::BadFormat);
                }
                fn bark(x: f64) -> f64 {
                    13.1 * (0.00074 * x).atan() + 2.24 * (0.0000000185 * x * x).atan() + 0.0001 * x
                }
                let scale = map_size as f64 / bark(rate as f64 / 2.0);
                let maps = sizes.map(|size| {
                    let mut places = Vec::with_capacity(size / 2);
                    let mut cosines = Vec::new();
                    let mut last = None;
                    for i in 0..size / 2 {
                        let p = (map_size - 1)
                            .min((bark(rate as f64 * i as f64 / size as f64) * scale) as usize);
                        if Some(p) != last {
                            cosines.push((PI * p as f64 / map_size as f64).cos());
                            last = Some(p);
                        }
                        places.push(cosines.len() - 1);
                    }
                    (places, cosines)
                });
                Ok(Self::Curve(Curve {
                    order,
                    amp,
                    loudest,
                    choices,
                    maps,
                }))
            }
            1 => {
                let kinds: Vec<_> = (0..b.read(5)).map(|_| b.read(4)).collect();
                let mut groups = Vec::new();
                for _ in 0..kinds.iter().max().map_or(0, |i| i + 1) {
                    let count = b.read(3) + 1;
                    let width = b.read(2);
                    let master = if width > 0 { b.read(8) } else { 0 };
                    let choices: Vec<_> =
                        (0..1 << width).map(|_| b.read(8).checked_sub(1)).collect();
                    if width > 0 && master >= books.len()
                        || choices.iter().flatten().any(|&i| i >= books.len())
                    {
                        return Err(Error::BadFormat);
                    }
                    groups.push(Group {
                        count,
                        width,
                        master,
                        books: choices,
                    });
                }
                let parts: Vec<_> = kinds.into_iter().map(|k| groups[k].clone()).collect();
                let step = b.read(2) + 1;
                let range = [256, 128, 86, 64][step - 1];
                let width = b.read(4);
                let mut points = vec![0, 1 << width];
                for part in &parts {
                    for _ in 0..part.count {
                        points.push(b.read(width) as i32);
                    }
                }
                if points.len() > 65 || !b.has(0) {
                    return Err(Error::BadFormat);
                }
                let mut order: Vec<_> = (0..points.len()).collect();
                order.sort_unstable_by_key(|&i| points[i]);
                if order.windows(2).any(|p| points[p[0]] == points[p[1]]) {
                    return Err(Error::BadFormat);
                }
                let neighbors = (0..points.len())
                    .map(|i| {
                        (
                            (0..i)
                                .filter(|&j| points[j] < points[i])
                                .max_by_key(|&j| points[j])
                                .unwrap_or(0),
                            (0..i)
                                .filter(|&j| points[j] > points[i])
                                .min_by_key(|&j| points[j])
                                .unwrap_or(0),
                        )
                    })
                    .collect();
                Ok(Self::Lines(Lines {
                    parts,
                    step: step as i32,
                    range,
                    points,
                    order,
                    neighbors,
                }))
            }
            _ => Err(Error::BadFormat),
        }
    }
    pub fn decode(
        &self,
        b: &mut Bits<'_>,
        books: &[Book],
        previous: Option<Shape>,
    ) -> Option<Shape> {
        match self {
            Self::Curve(c) => {
                let amplitude = b.read(c.amp);
                if amplitude == 0 || !b.has(0) {
                    return None;
                }
                let book = books.get(*c.choices.get(b.read(width(c.choices.len())))?)?;
                let mut shape = match previous {
                    Some(Shape::Curve(values)) => values,
                    _ => Vec::with_capacity(c.order + 1),
                };
                shape.clear();
                shape.push(amplitude as f32 * c.loudest as f32 / ((1u64 << c.amp) - 1) as f32);
                let mut last = 0.0;
                while shape.len() <= c.order {
                    let start = book.place(b)? * book.dimensions;
                    let n = book.dimensions.min(c.order + 1 - shape.len());
                    for &v in book.values.get(start..start + n)? {
                        shape.push(v + last);
                    }
                    last = *shape.last()?;
                }
                Some(Shape::Curve(shape))
            }
            Self::Lines(l) => {
                if !b.flag() {
                    return None;
                }
                let w = width(l.range as usize - 1);
                let mut values = match previous {
                    Some(Shape::Lines(values)) => values,
                    _ => Vec::with_capacity(l.points.len()),
                };
                values.clear();
                values.extend([b.read(w) as i32, b.read(w) as i32]);
                for g in &l.parts {
                    let mut choice = if g.width > 0 {
                        books[g.master].decode(b)?
                    } else {
                        0
                    };
                    for _ in 0..g.count {
                        let which = g.books[choice & ((1 << g.width) - 1)];
                        choice >>= g.width;
                        values.push(if let Some(j) = which {
                            books[j].decode(b)? as i32
                        } else {
                            0
                        });
                    }
                }
                if !b.has(0) {
                    return None;
                }
                let mut used = [false; 65];
                used[..2].fill(true);
                for i in 2..values.len() {
                    let (low, high) = l.neighbors[i];
                    let change = values[i];
                    let diff = values[high] - values[low];
                    let rise = diff.abs() * (l.points[i] - l.points[low])
                        / (l.points[high] - l.points[low]);
                    let expected = values[low] + if diff < 0 { -rise } else { rise };
                    if change <= 0 {
                        values[i] = expected;
                        continue;
                    }
                    used[low] = true;
                    used[high] = true;
                    used[i] = true;
                    let above = l.range - expected;
                    let room = 2 * above.min(expected);
                    values[i] = (if change >= room {
                        if above > expected {
                            change
                        } else {
                            l.range - 1 - change
                        }
                    } else if change & 1 == 0 {
                        expected + (change >> 1)
                    } else {
                        expected - ((change + 1) >> 1)
                    }) & 0x7fff;
                }
                for (i, v) in values.iter_mut().enumerate() {
                    *v = if used[i] { (*v * l.step).min(255) } else { -1 };
                }
                Some(Shape::Lines(values))
            }
        }
    }
    pub fn apply(&self, shape: &Shape, plane: &mut [f32]) {
        match (self, shape) {
            (Self::Curve(c), Shape::Curve(shape)) => {
                let Some((places, cosines)) = c.maps.iter().find(|m| m.0.len() == plane.len())
                else {
                    return;
                };
                let roots: Vec<_> = shape[1..].iter().map(|&v| f64::from(v).cos()).collect();
                let gains: Vec<_> = cosines
                    .iter()
                    .map(|&v| {
                        let (mut a, mut b) = (0.25, 0.25);
                        for pair in roots.chunks_exact(2) {
                            let even = pair[0] - v;
                            let odd = pair[1] - v;
                            a = a * even * even * 4.0;
                            b = b * odd * odd * 4.0;
                        }
                        if c.order % 2 == 0 {
                            a = a * (1.0 + v) * 2.0;
                            b = b * (1.0 - v) * 2.0;
                        } else {
                            let e = roots[c.order - 1] - v;
                            a = a * e * e * 4.0;
                            b = b * (1.0 - v * v) * 4.0;
                        }
                        (0.11512925 * (f64::from(shape[0]) / (a + b).sqrt() - c.loudest as f64))
                            .exp() as f32
                    })
                    .collect();
                for (i, s) in plane.iter_mut().enumerate() {
                    *s *= gains[places[i]];
                }
            }
            (Self::Lines(l), Shape::Lines(shape)) => {
                let (mut x, mut y) = (0usize, shape[0]);
                for &i in &l.order[1..] {
                    let next = l.points[i] as usize;
                    let h = shape[i];
                    if h < 0 {
                        continue;
                    }
                    let end = next.min(plane.len());
                    let part = plane.get_mut(x..end).unwrap_or_default();
                    if h == y {
                        let gain = LEVELS[y as usize];
                        for v in part {
                            *v *= gain;
                        }
                        x = next;
                        continue;
                    }
                    let levels = &*LEVELS;
                    let step = i64::from(h - y) * (1u64 << 40).div_ceil((next - x) as u64) as i64;
                    let mut level = (i64::from(y) << 40) | if h < y { 0xff_ffff_ffff } else { 0 };
                    for v in part {
                        *v *= levels[usize::from((level >> 40) as u8)];
                        level += step;
                    }
                    x = next;
                    y = h;
                }
                let gain = LEVELS[y as usize];
                for v in plane.iter_mut().skip(x) {
                    *v *= gain;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(from: i32, to: i32, width: i32, plane: &mut [f32]) {
        let base = (to - from) / width;
        let rest = (to - from).abs() - base.abs() * width;
        let (mut level, mut error) = (from, 0);
        for gain in plane {
            *gain = LEVELS[level as usize];
            level += base;
            error += rest;
            if error >= width {
                error -= width;
                level += if to < from { -1 } else { 1 };
            }
        }
    }

    #[test]
    fn a_new_floor_reuses_the_buffer_but_not_its_levels() {
        let floor = Floor::Lines(Lines {
            parts: Vec::new(),
            step: 1,
            range: 256,
            points: vec![0, 8],
            order: vec![0, 1],
            neighbors: Vec::new(),
        });
        let read =
            |bytes: &[u8], previous| floor.decode(&mut Bits::new(bytes).unwrap(), &[], previous);
        let old = vec![255; 65];
        let storage = old.as_ptr();
        let shape = read(&[7, 10, 0], Some(Shape::Lines(old)));
        let Some(Shape::Lines(values)) = &shape else {
            panic!()
        };
        assert_eq!(values.as_ptr(), storage);
        assert_eq!(values, &[3, 5]);
        assert!(read(&[0], shape).is_none());
        let next = read(&[11, 6, 0], Some(Shape::Curve(vec![1.0])));
        assert!(matches!(&next, Some(Shape::Lines(v)) if v == &[5, 3]));
        assert!(read(&[1], next).is_none());
    }

    #[test]
    fn a_line_goes_through_the_same_levels_as_step_by_step() {
        for width in [
            1, 2, 3, 7, 64, 255, 256, 1000, 4095, 4096, 20_011, 32_767, 32_768,
        ] {
            let floor = Floor::Lines(Lines {
                parts: Vec::new(),
                step: 1,
                range: 256,
                points: vec![0, width],
                order: vec![0, 1],
                neighbors: Vec::new(),
            });
            let count = 4096.min(width as usize);
            for from in (0..=255).step_by(15) {
                for to in (0..=255).step_by(17).chain([1, 2, 254]) {
                    let (mut found, mut expected) = (vec![1.0; count], vec![1.0; count]);
                    floor.apply(&Shape::Lines(vec![from, to]), &mut found);
                    plain(from, to, width, &mut expected);
                    assert_eq!(found, expected, "{from} {to} {width}");
                }
            }
        }
    }
}
