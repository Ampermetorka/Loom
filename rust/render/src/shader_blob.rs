use crate::{Frame, shader_fills::positive};

pub fn lengths(shape: [f32; 4], stack: [f32; 4], detail: f64, time: f32) -> Vec<[f32; 4]> {
    let [seed, count, radius, wave] = shape;
    let knots = (positive(count, 12.) as usize).clamp(3, 32);
    let steps = ((detail.min(512.) / knots as f64) as usize).max(4);
    let layers = layer_count(stack[0]);
    let inset = positive(stack[1], 0.1);
    let random = |salt: f32| {
        let x = (seed * 12.9898 + salt * 78.233).sin() * 43_758.547;
        x - x.floor()
    };
    let mut samples = vec![[0.; 4]; knots * steps];
    for layer in 0..layers {
        let waves: [_; 3] = std::array::from_fn(|i| {
            let salt = (layer * 16 + i) as f32;
            let height = (0.1 + 0.2 * random(salt)) * 0.3;
            let pace = 2. / ((0.4 + 0.1 * random(salt + 8.)) * 0.3);
            (height, pace)
        });
        let mut reaches = [0.; 32];
        for (knot, reach) in reaches[..knots].iter_mut().enumerate() {
            let sum = waves.iter().fold(0., |sum, &(height, pace)| {
                sum + height * (pace * knot as f32 + 0.3 * pace * time).sin()
            });
            *reach = positive(radius, 0.45) + positive(wave, 0.05) * sum;
        }
        let scale = (1. - layer as f32 * inset).max(0.);
        for (knot, section) in samples.chunks_exact_mut(steps).enumerate() {
            let [a, b, c, d] = [knots - 1, 0, 1, 2].map(|i| reaches[(knot + i) % knots]);
            let bend = 2. * a - 5. * b + 4. * c - d;
            let twist = 3. * b - a - 3. * c + d;
            for (i, sample) in section.iter_mut().enumerate() {
                let t = i as f32 / steps as f32;
                sample[layer] = (b + 0.5 * t * (c - a + t * (bend + t * twist))).max(0.) * scale;
            }
        }
    }
    for sample in &mut samples {
        sample[..layers].sort_unstable_by(|a, b| b.total_cmp(a));
    }
    samples
}

pub fn hold(point: [f64; 2], size: [f64; 2], [tl, tr, br, bl]: [f64; 4]) -> [f64; 2] {
    let [w, h] = size.map(|v| v / 2.);
    let (x, y) = (point[0] - w, point[1] - h);
    let far = x.hypot(y);
    if far == 0. {
        return point;
    }
    let radius = match (x < 0., y < 0.) {
        (true, true) => tl,
        (false, true) => tr,
        (false, false) => br,
        (true, false) => bl,
    };
    let (dx, dy) = (x.abs() / far, y.abs() / far);
    let (cx, cy) = (w - radius, h - radius);
    let mut edge = (w / dx).min(h / dy);
    if edge * dx > cx && edge * dy > cy {
        let along = dx * cx + dy * cy;
        edge = along
            + (along * along - cx * cx - cy * cy + radius * radius)
                .max(0.)
                .sqrt();
    }
    if edge < far {
        [w + x / far * edge, h + y / far * edge]
    } else {
        point
    }
}

pub fn opacity(depth: usize, alpha: f64, ink: f64) -> f64 {
    let covered = |n: usize| ink * (1. - (1. - alpha).powf(n as f64));
    let below = covered(depth);
    if below < 1. {
        (covered(depth + 1) - below) / (1. - below)
    } else {
        0.
    }
}

pub fn layer_count(count: f32) -> usize {
    (positive(count, 2.) as usize).clamp(1, 4)
}

pub fn layer_alpha(alpha: f32) -> f64 {
    f64::from(positive(alpha, 0.35).min(1.))
}

pub struct Outlines {
    samples: Vec<[f32; 4]>,
    layers: usize,
    size: [f64; 2],
    radii: [f64; 4],
}

impl Outlines {
    pub fn new(shape: [f32; 4], stack: [f32; 4], time: f32, size: [f64; 2], radii: [f64; 4]) -> Self {
        if !time.is_finite() || !size[0].is_finite() || !size[1].is_finite() {
            return Self { samples: Vec::new(), layers: 0, size, radii };
        }
        let detail = if radii == [0.; 4] { 7. } else { 28. };
        let samples = lengths(shape, stack, detail * size[0].max(size[1]).sqrt(), time);
        let layers = (0..4).take_while(|&depth| samples.iter().any(|sample| sample[depth] > 0.)).count();
        Self { samples, layers, size, radii }
    }

    pub fn vertices(&self) -> usize { self.samples.len() }

    pub fn layers(&self) -> usize {
        self.layers
    }

    pub fn trace(&self, mut put: impl FnMut(usize, usize, [f64; 2])) {
        let layers = self.layers();
        let rounded = self.radii != [0.; 4];
        for (i, sample) in self.samples.iter().enumerate() {
            let angle = std::f64::consts::TAU * i as f64 / self.samples.len() as f64;
            let (x, y) = (angle.cos(), angle.sin());
            for (depth, &length) in sample[..layers].iter().enumerate() {
                let point = [
                    self.size[0] * (0.5 + f64::from(length) * x),
                    self.size[1] * (0.5 - f64::from(length) * y),
                ];
                put(depth, i, if rounded { hold(point, self.size, self.radii) } else { point });
            }
        }
    }
}

pub struct BlobLayer {
    pub color: [f64; 4],
    pub verbs: Vec<u8>,
    pub coordinates: Vec<f32>,
}

pub fn layers(
    arguments: &[[f32; 4]; 8],
    time: f32,
    frame: Frame,
    radii: [f64; 4],
) -> Vec<BlobLayer> {
    if frame.width <= 0. || frame.height <= 0. {
        return Vec::new();
    }
    let [r, g, b, a] = if arguments[0][3] > 0. {
        arguments[0].map(f64::from)
    } else {
        [1.; 4]
    };
    let alpha = layer_alpha(arguments[2][2]);
    let outlines = Outlines::new(arguments[1], arguments[2], time, [frame.width, frame.height], radii);
    let n = outlines.vertices();
    let mut result: Vec<_> = (0..outlines.layers()).map(|depth| {
        let mut verbs = vec![1; n + 1];
        verbs[0] = 0;
        verbs[n] = 4;
        BlobLayer {
            color: [r, g, b, opacity(depth, alpha, a)],
            verbs,
            coordinates: Vec::with_capacity(n * 2),
        }
    }).collect();
    outlines.trace(|depth, _, [dx, dy]| {
        result[depth].coordinates.extend([(frame.x + dx) as f32, (frame.y + dy) as f32]);
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_samples_wrap_and_sort_nested_layers() {
        let lengths = lengths([0.; 4], [4., 0.001, 0., 0.], 70., 0.);
        assert_eq!(lengths.len(), 60);
        assert_eq!(lengths[0][0], 0.45);
        assert!(
            lengths
                .iter()
                .all(|length| length.windows(2).all(|p| p[0] >= p[1]))
        );
        assert!(lengths.iter().any(|length| length[0] > 0.45));
    }

    #[test]
    fn overlapping_layers_share_the_ink_opacity() {
        let outer = opacity(0, 0.5, 0.5);
        let inner = opacity(1, 0.5, 0.5);
        assert_eq!(outer, 0.25);
        assert_eq!(outer + inner * (1. - outer), 0.375);
        assert_eq!(opacity(1, 1., 1.), 0.);
    }

    #[test]
    fn rounded_corner_holds_the_outline_on_its_ray() {
        let point = hold([10., 10.], [10., 10.], [0., 0., 5., 0.]);
        assert!((point[0] - (5. + 5. / 2f64.sqrt())).abs() < 1e-12);
        assert_eq!(point[0], point[1]);
        assert_eq!(hold([3., 3.], [10., 10.], [5.; 4]), [3., 3.]);
    }

    fn trace_all(shape: [f32; 4], stack: [f32; 4], time: f32, size: [f64; 2], radii: [f64; 4]) -> Vec<Vec<[f64; 2]>> {
        let outlines = Outlines::new(shape, stack, time, size, radii);
        let mut layers = vec![vec![[0.; 2]; outlines.vertices()]; outlines.layers()];
        outlines.trace(|layer, vertex, point| layers[layer][vertex] = point);
        layers
    }

    fn reach(points: &[[f64; 2]], side: f64) -> Vec<f64> {
        points.iter().map(|p| (p[0] - side / 2.).hypot(p[1] - side / 2.)).collect()
    }

    #[test]
    fn blob_stays_inside_rounded_corners() {
        let full = trace_all([7., 12., 0.7, 0.05], [1., 0., 0., 0.], 0., [100., 100.], [50.; 4]);
        for length in reach(&full[0], 100.) {
            assert!((length - 50.).abs() < 1e-6);
        }
        for (corner, right, down) in [(0, false, false), (1, true, false), (2, true, true), (3, false, true)] {
            let mut radii = [0.; 4];
            radii[corner] = 20.;
            let raw = trace_all([7., 12., 0.7, 0.05], [1., 0., 0., 0.], 0., [100., 100.], radii);
            let points: Vec<_> = raw[0]
                .iter()
                .map(|p| [if right { p[0] } else { 100. - p[0] }, if down { p[1] } else { 100. - p[1] }])
                .collect();
            let cut: Vec<_> = points.iter().filter(|p| p[0] > 80. && p[1] > 80.).collect();
            assert!(cut.len() > 8);
            for point in cut {
                assert!(((point[0] - 80.).hypot(point[1] - 80.) - 20.).abs() < 1e-6);
            }
            let closest = points.iter().filter(|p| p[0] < 50. && p[1] < 50.).map(|p| p[0] + p[1]).reduce(f64::min).unwrap();
            assert!(closest < 5.);
        }
    }

    #[test]
    fn wave_outside_first_layer_is_covered() {
        let shape = [0., 12., 0.25, 0.8];
        let first = reach(&trace_all(shape, [1., 0.01, 1., 0.], 0.35, [200., 200.], [0.; 4])[0], 200.);
        let both: Vec<_> = trace_all(shape, [2., 0.01, 1., 0.], 0.35, [200., 200.], [0.; 4])
            .iter()
            .map(|layer| reach(layer, 200.))
            .collect();
        assert_eq!(both.len(), 2);
        let max_gap = both[0].iter().zip(&first).map(|(a, b)| a - b).reduce(f64::max).unwrap();
        assert!(max_gap > 9.);
        assert!(both[0].iter().zip(&first).all(|(a, b)| *a >= *b - 1e-6));
        assert!(both[0].iter().zip(&both[1]).all(|(a, b)| a >= b));
    }

    #[test]
    fn negative_radius_covers_nothing() {
        assert!(trace_all([0., 3., 0.01, 2.], [1., 0., 0., 0.], 0.8, [200., 200.], [0.; 4]).is_empty());
        let layer = &trace_all([0., 3., 0.01, 2.], [1., 0., 0., 0.], 0.7, [200., 200.], [0.; 4])[0];
        assert!(layer.contains(&[100., 100.]));
    }

    #[test]
    fn blob_passes_through_its_knots() {
        let points = &trace_all([7., 3., 0.4, 1e-9], [0.; 4], 0., [200., 100.], [0.; 4])[0];
        assert_eq!(points.len() % 3, 0);
        for knot in 0..3 {
            let point = points[points.len() / 3 * knot];
            let angle = std::f64::consts::TAU * knot as f64 / 3.;
            assert!((point[0] - (100. + 80. * angle.cos())).abs() < 0.001);
            assert!((point[1] - (50. - 40. * angle.sin())).abs() < 0.001);
        }
    }

    #[test]
    fn blob_waves_within_its_reach() {
        let at_13 = trace_all([7., 0., 0., 0.], [0.; 4], 1.3, [100., 100.], [0.; 4]);
        let radii = reach(&at_13[0], 100.);
        let span = radii.iter().copied().reduce(f64::max).unwrap() - radii.iter().copied().reduce(f64::min).unwrap();
        assert!(span > 0.1);
        assert!(radii.iter().all(|r| (r - 45.).abs() < 1.5));
        assert_eq!(at_13, trace_all([7., 0., 0., 0.], [0.; 4], 1.3, [100., 100.], [0.; 4]));
        assert_ne!(at_13, trace_all([7., 0., 0., 0.], [0.; 4], 2.6, [100., 100.], [0.; 4]));
    }

    #[test]
    fn blob_layers_add_up_to_coverage_and_respect_limits() {
        let whole = 0.8 * 128. / 255.;
        let alpha = layer_alpha(0.5);
        let mut shown = 0.;
        let mut uncovered = 1.;
        for layer in 0..layer_count(3.) {
            shown += opacity(layer, alpha, whole) * (1. - shown);
            uncovered /= 2.;
            assert!((shown - whole * (1. - uncovered)).abs() < 1e-6);
        }
        assert_eq!(layer_count(1e9), 4);
        assert_eq!(
            trace_all([1e6; 4], [1e6, 0.4, 1e6, 0.], 0., [1e9, 1e9], [50.; 4])
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            vec![512, 512, 512]
        );
        assert!(trace_all([1e6; 4], [1e6, 0.4, 1e6, 0.], f32::INFINITY, [100., 100.], [0.; 4]).is_empty());
        assert_eq!(
            trace_all([0., -5., 0., 0.], [0.; 4], 0., [0., 0.], [0.; 4])[0].len(),
            48
        );
        assert_eq!(opacity(1, layer_alpha(1e9), 1.), 0.);
    }
}
