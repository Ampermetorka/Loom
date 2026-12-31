#![forbid(unsafe_code)]

use loom_render::{geometry::Affine, list::Error, vector::path_bounds};

#[test]
fn subpath_offsets_and_empty_close_steps() {
    let points = [
        60., 60., 61., 61., 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12., 13., 14., 15., 16.,
    ];
    let frame = path_bounds(
        &[0, 1, 0, 1, 2, 3, 4, 0][2..],
        &points[4..],
        Affine::IDENTITY,
        true,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        [frame.x, frame.y, frame.width, frame.height],
        [1., 2., 14., 14.]
    );
}

#[test]
fn curve_uses_its_outline_and_optionally_the_move() {
    for (end, moves, height) in [
        (4, false, 50.),
        (4, true, 50.),
        (0, false, 50.),
        (0, true, 80.),
    ] {
        let points = [0., 0., 50., 100., 100., 0., 100., 80.];
        let frame = path_bounds(
            &[0, 2, end],
            &points[..if end == 4 { 6 } else { 8 }],
            Affine::IDENTITY,
            moves,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            [frame.x, frame.y, frame.width, frame.height],
            [0., 0., 100., height]
        );
    }
    assert!(matches!(
        path_bounds(&[0, 3], &[0., 0., 1., 2.], Affine::IDENTITY, true),
        Err(Error::Index)
    ));
}

#[test]
fn quadratic_bounds_use_the_internal_extremum() {
    let frame = path_bounds(
        &[0, 2],
        &[10., 20., 50., -20., 90., 20.],
        Affine::IDENTITY,
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        [frame.x, frame.y, frame.width, frame.height],
        [10., 0., 80., 20.]
    );
}

#[test]
fn selected_prefix_bounds_and_unknown_verb() {
    let mut verbs = [1, 0, 1, 4, 1, 0, 3];
    let points = [80., 90., 2., 3., 4., 5., 6., 8., 10., 12., 100., 100.];
    let frame = path_bounds(&verbs[1..5], &points[2..8], Affine::IDENTITY, true)
        .unwrap()
        .unwrap();
    assert_eq!(
        [frame.x, frame.y, frame.width, frame.height],
        [2., 3., 4., 5.]
    );

    verbs[4] = 255;
    assert!(matches!(
        path_bounds(&verbs[1..], &points[2..], Affine::IDENTITY, false),
        Err(Error::Geometry)
    ));
}

#[test]
fn rotated_prefix_bounds_respect_moves_and_reject_an_incomplete_curve() {
    let verbs = [1, 0, 2, 0, 3];
    let points = [80., 90., 0., 0., 2., 4., 4., 0., 7., 8., 99., 100.];
    let rotation = Affine {
        a: 0.,
        b: 1.,
        c: -1.,
        d: 0.,
        tx: 5.,
        ty: 6.,
    };
    for (moves, expected) in [(false, [3., 6., 2., 4.]), (true, [-3., 6., 8., 7.])] {
        let frame = path_bounds(&verbs[1..4], &points[2..10], rotation, moves)
            .unwrap()
            .unwrap();
        assert_eq!([frame.x, frame.y, frame.width, frame.height], expected);
    }
    let move_only = path_bounds(&verbs[1..2], &points[2..4], rotation, false).unwrap();
    assert!(move_only.is_none());
    assert!(matches!(
        path_bounds(&verbs[1..], &points[2..], rotation, true),
        Err(Error::Index)
    ));
}

struct Sequence(u64);
impl Sequence {
    fn next(&mut self, n: u64) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 17) % n) as i32
    }
    fn part(&mut self, n: i32) -> f64 {
        f64::from(self.next(2 * n as u64 + 1) - n) / 1000.
    }
}

#[test]
fn random_paths_match_swift_bounds() {
    let mut random = Sequence(413);
    let reference =
        std::env::var_os("LOOM_CURVE_BITS").map(|path| std::fs::read_to_string(path).unwrap());
    let mut rows = reference.as_deref().map(str::lines);
    let mut summary = 0u64;
    let mut verbs = Vec::new();
    let mut points = Vec::new();
    for round in 0..20_000 {
        verbs.clear();
        points.clear();
        for _ in 0..random.next(25) {
            let verb = random.next(5) as u8;
            verbs.push(verb);
            for _ in 0..[2, 2, 4, 6, 0][verb as usize] {
                points.push(if round % 3 == 0 || random.next(2) == 0 {
                    (random.next(7) - 3) as f32
                } else {
                    random.part(1000000) as f32
                });
            }
        }
        let t = if round % 3 == 0 {
            Affine::IDENTITY
        } else {
            Affine {
                a: random.part(3000),
                b: random.part(1000),
                c: random.part(1000),
                d: random.part(3000),
                tx: random.part(500000),
                ty: random.part(500000),
            }
        };
        for moves in [false, true] {
            let bits = path_bounds(&verbs, &points, t, moves)
                .unwrap()
                .map(|f| [f.x, f.y, f.width, f.height].map(f64::to_bits));
            if let Some(rows) = &mut rows {
                let row = rows.next().unwrap();
                let expected = (row != "-").then(|| {
                    let mut values = row
                        .split_whitespace()
                        .map(|word| u64::from_str_radix(word, 16).unwrap());
                    std::array::from_fn(|_| values.next().unwrap())
                });
                assert_eq!(
                    bits, expected,
                    "round {round} moves {moves} {verbs:?} {points:?}"
                );
            }
            for word in bits.unwrap_or([u64::MAX; 4]) {
                summary = summary.rotate_left(7).wrapping_add(word);
            }
        }
    }
    assert!(rows.is_none_or(|mut lines| lines.next().is_none()));
    assert_eq!(summary, 6595599676423468584);
}
