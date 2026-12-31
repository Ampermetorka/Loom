#![forbid(unsafe_code)]

use loom_render::stroke::{Stroke, StrokeOutlines, Trim};
use std::fmt::Write;

struct Sequence(u64);
impl Sequence {
    fn next(&mut self, n: u64) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 17) % n) as i32
    }
    fn path(&mut self, whole: bool) -> (Vec<u8>, Vec<f32>) {
        let mut verbs = Vec::new();
        let mut points = Vec::new();
        for i in 0..=self.next(8) {
            let verb = if i == 0 { 0 } else { self.next(5) as u8 };
            verbs.push(verb);
            for _ in 0..[2, 2, 4, 6, 0][verb as usize] {
                points.push(if whole {
                    (self.next(5) - 2) as f32
                } else {
                    (f64::from(self.next(200001) - 100000) / 1000.) as f32
                });
            }
        }
        (verbs, points)
    }
}

#[test]
fn swift_stroke_commands() {
    let mut sequence = Sequence(413);
    let mut cache = StrokeOutlines::default();
    let mut out = Stroke::default();
    let input =
        std::env::var_os("LOOM_STROKE_BITS").map(|file| std::fs::read_to_string(file).unwrap());
    let mut lines = input.as_deref().map(str::lines);
    let mut sum = 0u64;
    for i in 0..4096 {
        let (verbs, points) = sequence.path(i % 3 == 0);
        let trim = Trim {
            start: f64::from(sequence.next(701)) / 1000.,
            end: f64::from(sequence.next(601) + 400) / 1000.,
            dash: &[12., 8., 4.],
            phase: if i % 2 == 0 {
                0.
            } else {
                f64::from(sequence.next(401) - 200) / 4.
            },
            scale: 1.,
        };
        assert!(cache.trace(&verbs, &points, trim, &mut out).unwrap());
        let mut row = String::new();
        let mut coords = out.points.iter();
        for &verb in &out.verbs {
            if !row.is_empty() {
                row.push(' ')
            }
            write!(row, "{verb}").unwrap();
            for _ in 0..[2, 2, 4, 6, 0][verb as usize] {
                write!(row, " {:x}", coords.next().unwrap().to_bits()).unwrap()
            }
        }
        assert!(coords.next().is_none());
        if let Some(lines) = &mut lines {
            assert_eq!(row, lines.next().unwrap(), "case {i}")
        }
        for value in row.bytes().chain([10]) {
            sum = sum.rotate_left(7).wrapping_add(u64::from(value))
        }
    }
    assert!(lines.is_none_or(|mut lines| lines.next().is_none()));
    assert_eq!(sum, 2410625976999944541);
}

#[test]
fn known_outlines_and_moving_cuts_match_fresh() {
    let mut rng = Sequence(991);
    let mut cache = StrokeOutlines::default();
    let mut a = Stroke::default();
    let mut b = Stroke::default();
    for _ in 0..60 {
        let paths: Vec<_> = (0..4).map(|i| rng.path(i % 2 == 0)).collect();
        let mut compare = |index: usize, trim: Trim| {
            let (v, p) = &paths[index];
            assert_eq!(
                cache.trace(v, p, trim, &mut a),
                StrokeOutlines::default().trace(v, p, trim, &mut b)
            );
            assert_eq!(a, b);
        };
        for _ in 0..200 {
            let dash = [
                f64::from(rng.next(55001) + 5000) / 1000.,
                f64::from(rng.next(55001) + 5000) / 1000.,
            ];
            compare(
                rng.next(4) as usize,
                Trim {
                    start: f64::from(rng.next(1101) - 200) / 1000.,
                    end: f64::from(rng.next(1101) + 100) / 1000.,
                    dash: &dash,
                    phase: if rng.next(2) == 0 {
                        0.
                    } else {
                        f64::from(rng.next(100001) - 50000) / 1000.
                    },
                    scale: 1.,
                },
            );
        }
        for _ in 0..30 {
            let index = rng.next(2) as usize;
            let mut share = || f64::from(rng.next(501)) / 1000.;
            let (s, e) = (share(), 0.5 + share());
            for (start, end) in [
                (s, e),
                (s, 0.5 + share()),
                (share(), e),
                (s, e),
                (1. - e, 1. - s),
            ] {
                compare(
                    index,
                    Trim {
                        start,
                        end,
                        ..Default::default()
                    },
                );
            }
        }
    }
}

#[test]
fn ring_at_every_share() {
    let points = [
        30., 1., 46.01626, 1., 59., 13.98374, 59., 30., 59., 46.01626, 46.01626, 59., 30., 59.,
        13.98374, 59., 1., 46.01626, 1., 30., 1., 13.98374, 13.98374, 1., 30., 1.,
    ];
    let mut cache = StrokeOutlines::default();
    let mut out = Stroke::default();
    for i in 1..64 {
        let end = f64::from(i) / 64.;
        let start = end / 3.;
        assert!(
            cache
                .trace(
                    &[0, 3, 3, 3, 3],
                    &points,
                    Trim {
                        start,
                        end,
                        ..Default::default()
                    },
                    &mut out
                )
                .unwrap()
        );
        for (t, xy) in [
            (start, &out.points[..2]),
            (end, &out.points[out.points.len() - 2..]),
        ] {
            let a = t * std::f64::consts::TAU;
            assert!((f64::from(xy[0]) - (30. + 29. * a.sin())).abs() <= 0.02);
            assert!((f64::from(xy[1]) - (30. - 29. * a.cos())).abs() <= 0.02);
        }
    }
}

#[test]
fn similar_paths_have_independent_outlines() {
    let mut cache = StrokeOutlines::default();
    for _ in 0..2 {
        for (v, x, y) in [
            (&[0u8, 1, 1, 1][..], 0., 60.),
            (&[0, 3], 0., 60.),
            (&[0, 3], 0., 61.),
            (&[0, 3], 1., 60.),
            (&[0, 1, 2], 0., 60.),
            (&[0, 2, 1], 0., 60.),
        ] {
            let p = [1., 2., 3., 4., 0., x, 60., 0., 60., 60., 0., y];
            let trim = Trim {
                end: 0.5,
                ..Default::default()
            };
            let mut a = Stroke::default();
            let mut b = Stroke::default();
            cache.trace(v, &p[4..], trim, &mut a).unwrap();
            StrokeOutlines::default()
                .trace(v, &p[4..], trim, &mut b)
                .unwrap();
            assert_eq!(a, b);
        }
    }
    assert_eq!(cache.count(), 6);
}

#[test]
fn changing_paths_do_not_accumulate() {
    let mut cache = StrokeOutlines::default();
    let mut out = Stroke::default();
    let mut trace = |n: usize, step: usize| {
        let mut v = vec![1; n + 1];
        v[0] = 0;
        let p: Vec<_> = (0..(n + 1) * 2).map(|i| (i * step) as f32).collect();
        cache
            .trace(
                &v,
                &p,
                Trim {
                    end: 0.5,
                    ..Default::default()
                },
                &mut out,
            )
            .unwrap();
        cache.count()
    };
    let mut count = 0;
    for i in 1..=2000 {
        count = trace(9, i);
        assert_eq!(count, (i - 1) % (StrokeOutlines::CAPACITY / 10) + 1);
    }
    assert_eq!(trace(9, 2000), count);
    assert_eq!(trace(StrokeOutlines::CAPACITY, 1), count);
}

#[test]
fn long_dashes_fall_back_to_native_pattern() {
    let mut cache = StrokeOutlines::default();
    let mut out = Stroke::default();
    let trim = Trim {
        dash: &[1., 1.],
        phase: 1.,
        ..Default::default()
    };
    assert!(
        !cache
            .trace(&[0, 1], &[0., 0., 1e7, 0.], trim, &mut out)
            .unwrap()
    );
    assert_eq!(out.verbs, [0, 1]);
    assert_eq!(out.dashes, [1., 1.]);
}

#[test]
fn with_cached_reuses_outlines_across_calls() {
    let verbs = [0, 3, 3, 3, 3, 4];
    let k = 0.5522847498_f32 * 24.;
    let points = [
        24., 0.,
        24. + k, 0., 48., 24. - k, 48., 24.,
        48., 24. + k, 24. + k, 48., 24., 48.,
        24. - k, 48., 0., 24. + k, 0., 24.,
        0., 24. - k, 24. - k, 0., 24., 0.,
    ];
    let trim = Trim { start: 0.15, end: 0.72, ..Default::default() };
    let mut fresh_out = Stroke::default();
    StrokeOutlines::default().trace(&verbs, &points, trim, &mut fresh_out).unwrap();
    let mut cached_out = Stroke::default();
    StrokeOutlines::with_cached(|outlines| outlines.trace(&verbs, &points, trim, &mut cached_out)).unwrap();
    assert_eq!(cached_out.verbs, fresh_out.verbs);
    assert_eq!(cached_out.points, fresh_out.points);
    let count = StrokeOutlines::with_cached(|outlines| outlines.count());
    assert!(count >= 1);
}

#[test]
fn traced_part_stops_at_the_next_path_even_when_cached() {
    let mut cache = StrokeOutlines::default();
    let mut out = Stroke::default();
    let trim = Trim { end: 0.5, ..Default::default() };
    let verbs = [0, 1];
    let points = [0., 0., 80., 0., 90., 50.];
    for _ in 0..2 {
        assert!(cache.trace_part(&verbs, &points, trim, &mut out).unwrap());
        assert_eq!(out.points, [0., 0., 40., 0.]);
        assert!(cache.trace(&verbs, &points, trim, &mut out).is_err());
        assert!(cache.trace_part(&verbs, &points[..3], trim, &mut out).is_err());
        assert!(cache.trace_part(&[0, 5], &points, trim, &mut out).is_err());
        assert!(cache.trace_part(&verbs, &[0., 0., f32::NAN, 0.], trim, &mut out).is_err());
    }
    assert_eq!(cache.count(), 1);
    assert!(cache.trace_part(&verbs, &points[2..], trim, &mut out).unwrap());
    assert_eq!(out.points, [80., 0., 85., 25.]);
    assert_eq!(cache.count(), 2);
}

fn outline(verbs: &[u8], points: &[f32], trim: Trim<'_>) -> Stroke {
    let mut out = Stroke::default();
    assert!(StrokeOutlines::default().trace(verbs, points, trim, &mut out).unwrap());
    out
}

#[test]
fn the_dash_phase_repeats_and_restarts_at_each_contour() {
    for (dash, phase, xs) in [
        (&[4., 2.][..], 1., &[0., 3., 5., 9., 11., 12.][..]),
        (&[4., 2.], 4., &[2., 6., 8., 12.]),
        (&[4., 2.], 5., &[1., 5., 7., 11.]),
        (&[4., 2.], -1., &[1., 5., 7., 11.]),
        (&[4., 2.], 13., &[0., 3., 5., 9., 11., 12.]),
        (&[6., 0., 4., 8.], 7., &[0., 3., 11., 12.]),
        (&[0., 4.], 2., &[]),
    ] {
        let trim = Trim { dash, phase, ..Trim::default() };
        assert!(trim.is_shifted());
        let line = outline(&[0, 1], &[0., 0., 12., 0.], trim);
        assert_eq!(line.points.iter().step_by(2).copied().collect::<Vec<_>>(), xs);
    }
    let trim = Trim { dash: &[10., 5.], phase: 3., ..Trim::default() };
    let path = outline(&[0, 1, 1, 0, 1], &[0., 0., 4., 0., 4., 16., 30., 0., 50., 0.], trim);
    assert_eq!(path.verbs, [0, 1, 1, 0, 1, 0, 1, 0, 1]);
    assert_eq!(path.points, [0., 0., 4., 0., 4., 3., 4., 8., 4., 16., 30., 0., 37., 0., 42., 0., 50., 0.]);
}

#[test]
fn a_trim_uses_distance_along_curves_and_closing_edges() {
    let trim = |start, end| Trim { start, end, ..Trim::default() };
    let cubic = outline(&[0, 3], &[0., 0., 0., 0., 0., 0., 100., 0.], trim(0.25, 0.75));
    assert_eq!(cubic.verbs, [0, 3]);
    assert!((cubic.points[0] - 25.).abs() <= 0.001);
    assert!((cubic.points[6] - 75.).abs() <= 0.001);
    let quad = outline(&[0, 2], &[0., 0., 50., 100., 100., 0.], trim(0., 0.5));
    let [.., x, y] = quad.points.as_slice() else { panic!("missing end of curve") };
    assert!((x - 50.).abs() <= 0.001 && (y - 50.).abs() <= 0.001, "{x} {y}");

    let closed = |cut| outline(&[0, 1, 4, 0, 1], &[0., 0., 10., 0., 20., 0., 40., 0.], cut);
    let part = closed(trim(0.375, 0.75));
    assert_eq!(part.verbs, [0, 1, 0, 1]);
    assert_eq!(part.points, [5., 0., 0., 0., 20., 0., 30., 0.]);
    assert_eq!(closed(trim(0., 0.5)).verbs, [0, 1, 4]);
    let adjacent = |cut| outline(&[0, 1, 1, 1, 4, 0, 1], &[0., 0., 14., 0., 14., 15., 0., 15., 30., 0., 72., 0.], cut);
    assert_eq!(adjacent(trim(0., 0.58)).verbs, [0, 1, 1, 1, 4]);
    let tail = adjacent(trim(0.58, 1.));
    assert_eq!(tail.verbs, [0, 1]);
    assert_eq!(tail.points, [30., 0., 72., 0.]);
}

#[test]
fn dense_dashes_keep_the_trim_when_switching_to_native_stroking() {
    let trim = Trim { start: 0.2, end: 0.8, ..Trim::default() };
    let dense = Trim { dash: &[0.01, 0.01], phase: 0.005, ..trim };
    assert!(dense.is_shifted());
    let mut cache = StrokeOutlines::default();
    let mut out = Stroke::default();
    let points = [0., 0., 1000., 0.];
    assert!(!cache.trace(&[0, 1], &points, dense, &mut out).unwrap());
    assert!(cache.trace(&[0, 1], &points, trim, &mut out).unwrap());
    assert_eq!(out.points, [200., 0., 800., 0.]);
}

#[test]
fn the_dash_phase_starts_at_the_trimmed_curve() {
    let trim = Trim { start: 0.25, end: 0.6, dash: &[10.], phase: -5., ..Trim::default() };
    assert!(trim.is_shifted());
    let line = outline(&[0, 3], &[0., 0., 0., 0., 0., 0., 100., 0.], trim);
    assert_eq!(line.verbs, [0, 3, 0, 3]);
    for (index, x) in [(0, 30.), (6, 40.), (8, 50.), (14, 60.)] {
        assert!((line.points[index] - x).abs() <= 0.001);
    }
    for (dash, phase) in [(&[0., 0.][..], 1.), (&[5., 5.], 20.), (&[1.], f64::INFINITY)] {
        assert!(!Trim { dash, phase, ..Trim::default() }.is_shifted());
    }
}

#[test]
fn only_drawn_edges_count_towards_the_trim() {
    let verbs = [0, 1, 0, 1, 1, 0];
    let points = [0., 0., 0., 0., 10., 10., 90., 10., 90., 30., 100., 100.];
    let part = |start, end| outline(&verbs, &points, Trim { start, end, ..Trim::default() });
    let cut = part(0.25, 0.9);
    assert_eq!(cut.verbs, [0, 1, 1]);
    assert_eq!(cut.points, [35., 10., 90., 10., 90., 20.]);
    assert!(part(0., 0.).verbs.is_empty());
    assert!(part(0.6, 0.4).verbs.is_empty());
    assert_eq!(part(-1., 2.), part(0., 1.));
}
