use std::{f64::consts::PI, sync::OnceLock};

type Four = [f32; 4];

#[derive(Default)]
struct Points {
    real: Vec<Four>,
    imaginary: Vec<Four>,
}

impl Points {
    fn phases(count: usize, scale: f64, angle: impl Fn(usize) -> f64) -> Self {
        let part = |value: fn(f64) -> f64| {
            let lanes = |i| std::array::from_fn(|lane| (value(angle(i * 4 + lane)) * scale) as f32);
            (0..count).map(lanes).collect()
        };
        Self {
            real: part(f64::cos),
            imaginary: part(f64::sin),
        }
    }
}

#[inline(always)]
fn four(value: impl Fn(usize) -> f32) -> Four {
    std::array::from_fn(value)
}

#[inline(always)]
fn turned(a: (Four, Four), b: (Four, Four)) -> (Four, Four) {
    (
        four(|k| a.0[k] * b.0[k] - a.1[k] * b.1[k]),
        four(|k| a.0[k] * b.1[k] + a.1[k] * b.0[k]),
    )
}

#[inline(always)]
fn sum(a: (Four, Four), b: (Four, Four)) -> (Four, Four) {
    (four(|k| a.0[k] + b.0[k]), four(|k| a.1[k] + b.1[k]))
}

#[inline(always)]
fn difference(a: (Four, Four), b: (Four, Four)) -> (Four, Four) {
    (four(|k| a.0[k] - b.0[k]), four(|k| a.1[k] - b.1[k]))
}

fn cross(
    a: &mut [f32],
    b: &mut [f32],
    c: &mut [f32],
    d: &mut [f32],
    real: &[f32],
    imaginary: &[f32],
) {
    let n = a.len();
    let (b, c, d) = (&mut b[..n], &mut c[..n], &mut d[..n]);
    let (real, imaginary) = (&real[..n], &imaginary[..n]);
    for k in 0..n {
        let x = c[k] * real[k] - d[k] * imaginary[k];
        let y = c[k] * imaginary[k] + d[k] * real[k];
        (c[k], d[k]) = (a[k] - x, b[k] - y);
        (a[k], b[k]) = (a[k] + x, b[k] + y);
    }
}

struct Plan {
    twists: Points,
    roots: Vec<Points>,
    order: Vec<usize>,
}

pub(crate) struct Transform {
    plan: &'static Plan,
    points: Points,
}

static PLANS: [[OnceLock<Plan>; 8]; 2] = [const { [const { OnceLock::new() }; 8] }; 2];

impl Plan {
    fn new(size: usize, divisor: f64) -> Self {
        let count = size / 8;
        let scale = 1.0 / divisor.sqrt();
        let twists = Points::phases(count, scale, |i| PI / size as f64 * (i as f64 + 0.125));
        let spans = (0..count.trailing_zeros()).map(|step| 1 << step);
        let roots = spans.map(|span: usize| {
            let step = count / 2 / span;
            Points::phases(span, 1.0, |i| {
                2.0 * PI * (i * step) as f64 / (size / 2) as f64
            })
        });
        let roots = roots.collect();
        let width = count.trailing_zeros();
        let order = (0..count)
            .map(|i| i.reverse_bits() >> (usize::BITS - width))
            .collect();
        Self {
            twists,
            roots,
            order,
        }
    }
}

impl Transform {
    pub(crate) fn new(size: usize, divisor: f64) -> Option<Self> {
        if !(32..=4096).contains(&size) || !size.is_power_of_two() {
            return None;
        }
        let class = if divisor == 1.0 {
            0
        } else if divisor == size as f64 * 32768.0 {
            1
        } else {
            return None;
        };
        let slot = (size.trailing_zeros() - 5) as usize;
        let plan = PLANS[class][slot].get_or_init(|| Plan::new(size, divisor));
        Some(Self {
            plan,
            points: Points {
                real: vec![[0.0; 4]; size / 8],
                imaginary: vec![[0.0; 4]; size / 8],
            },
        })
    }
    pub(crate) fn inverse(&mut self, spectrum: &[f32], output: &mut [f32]) -> Option<()> {
        let count = self.points.real.len();
        let size = count * 8;
        let spectrum = spectrum.get(..size)?;
        let output = output.get_mut(..2 * size)?;
        let twists = &self.plan.twists;
        let front = spectrum.as_chunks::<8>().0;
        for i in 0..count / 4 {
            let point = |index: usize| {
                let (low, high) = (&front[index], &front[count - 1 - index]);
                let value = (four(|k| high[7 - 2 * k]), four(|k| low[2 * k]));
                turned(value, (twists.real[index], twists.imaginary[index]))
            };
            let even = point(i);
            let odd = point(i + count / 2);
            let later = point(i + count / 4);
            let latest = point(i + 3 * count / 4);
            let a = sum(even, odd);
            let b = sum(later, latest);
            let c = difference(even, odd);
            let d = difference(later, latest);
            let d = (d.1.map(|value| -value), d.0);
            let all = [sum(a, b), sum(c, d), difference(a, b), difference(c, d)];
            for (lane, &place) in self.plan.order[i * 4..i * 4 + 4].iter().enumerate() {
                self.points.real[place] = four(|k| all[k].0[lane]);
                self.points.imaginary[place] = four(|k| all[k].1[lane]);
            }
        }
        for (step, roots) in self.plan.roots.iter().enumerate() {
            let span = 1 << step;
            let real = self.points.real.chunks_exact_mut(2 * span);
            let imaginary = self.points.imaginary.chunks_exact_mut(2 * span);
            for (real, imaginary) in real.zip(imaginary) {
                let (a, c) = real.split_at_mut(span);
                let (b, d) = imaginary.split_at_mut(span);
                cross(
                    a.as_flattened_mut(),
                    b.as_flattened_mut(),
                    c.as_flattened_mut(),
                    d.as_flattened_mut(),
                    roots.real.as_flattened(),
                    roots.imaginary.as_flattened(),
                );
            }
        }
        let points = self.points.real.iter_mut().zip(&mut self.points.imaginary);
        for ((real, imaginary), (a, b)) in points.zip(twists.real.iter().zip(&twists.imaginary)) {
            (*real, *imaginary) = turned((*real, *imaginary), (*a, *b));
        }
        let (first, rest) = output.split_at_mut(count * 4);
        let (second, rest) = rest.split_at_mut(count * 4);
        let (third, fourth) = rest.split_at_mut(count * 4);
        for (i, (((first, second), third), fourth)) in first
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(second.as_chunks_mut::<8>().0.iter_mut())
            .zip(third.as_chunks_mut::<8>().0.iter_mut())
            .zip(fourth.as_chunks_mut::<8>().0.iter_mut())
            .enumerate()
        {
            let inner = (
                self.points.real[count / 2 + i],
                self.points.imaginary[count / 2 + i],
            );
            let mirrored = (
                self.points.real[count / 2 - 1 - i],
                self.points.imaginary[count / 2 - 1 - i],
            );
            let outer = (self.points.real[i], self.points.imaginary[i]);
            let last = (
                self.points.real[count - 1 - i],
                self.points.imaginary[count - 1 - i],
            );
            for lane in 0..4 {
                let k = lane * 2;
                let m = 3 - lane;
                first[k] = inner.1[lane];
                first[k + 1] = -mirrored.0[m];
                second[k] = outer.0[lane];
                second[k + 1] = -last.1[m];
                third[k] = inner.0[lane];
                third[k + 1] = -mirrored.1[m];
                fourth[k] = -outer.1[lane];
                fourth[k + 1] = last.0[m];
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_gives_the_sum_of_its_cosines() {
        for size in [32, 64, 128, 256, 512, 1024, 2048, 4096] {
            let mut transform = Transform::new(size, 1.0).unwrap();
            let lines: Vec<_> = (0..size)
                .map(|k| (k * 7919 % 2003) as f32 / 1001.5 - 1.0)
                .collect();
            let mut output = vec![0.0; 2 * size];
            transform.inverse(&lines, &mut output).unwrap();
            for place in (0..2 * size).step_by(size / 32 + 1) {
                let step = PI / size as f64 * (place as f64 + 0.5 + size as f64 / 2.0);
                let cosines = lines
                    .iter()
                    .enumerate()
                    .map(|(k, &line)| f64::from(line) * (step * (k as f64 + 0.5)).cos());
                let expected = cosines.sum::<f64>();
                let found = f64::from(output[place]);
                assert!(
                    (found - expected).abs() < 1e-3,
                    "{size} {place} {found} {expected}"
                );
            }
        }
    }
}
