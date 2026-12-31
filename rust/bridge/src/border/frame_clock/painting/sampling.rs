use crate::border::{guard, lend};
use loom_motion::{Segments, Track};

#[repr(C)]
#[derive(Default)]
struct Part {
    from: usize,
    to: usize,
    fraction: f64,
    value: f64,
}

control_calls! {
    fn loom_sampling_part(keys:*const f64,count:usize,ordered:bool,curves:*const f32,length:usize,values:*const f64,size:usize,
        progress:f64) -> Part = Part::default(),
        lend(keys, count, |keys| lend(curves, length, |curves| lend(values, size, |values| {
            let curves = curves?.as_chunks::<4>().0;
            let part = Segments::sample_keys(keys?, ordered, curves, progress, None)?;
            let value = Track::interpolate(values?, Some(part));
            Some(Part { from: part.from, to: part.to, fraction: part.fraction, value })
        }))).unwrap_or_default();
}

#[cfg(test)]
mod tests {
    use loom_vectors::keyframe_mask::Planar;

    #[test]
    fn a_long_track_finds_the_last_key_before_the_moment() {
        let keys: Vec<f64> = (0..200).map(|i| f64::from(i / 2 * 2) / 200.).collect();
        let ordered = keys.is_sorted();
        for step in -5..=205 {
            let progress = f64::from(step) / 200.;
            let part = super::loom_sampling_part(keys.as_ptr(), keys.len(), ordered, [].as_ptr(), 0, [].as_ptr(), 0, progress);
            assert_eq!(part.from, keys.iter().rposition(|key| *key <= progress).unwrap_or(0), "{progress}");
        }
    }

    fn close(matrix: Planar, expected: [f64; 9]) {
        let found = [
            matrix.m11, matrix.m12, matrix.m14, matrix.m21, matrix.m22, matrix.m24, matrix.m41,
            matrix.m42, matrix.m44,
        ];
        for (found, expected) in found.into_iter().zip(expected) {
            assert!((found - expected).abs() <= 1e-9, "{found} {expected}");
        }
    }

    fn planar(m: [f64; 9]) -> Planar {
        Planar {
            m11: m[0],
            m12: m[1],
            m14: m[2],
            m21: m[3],
            m22: m[4],
            m24: m[5],
            m41: m[6],
            m42: m[7],
            m44: m[8],
        }
    }

    #[test]
    fn a_conjugated_matrix_scales_and_conjugates_around_the_pivot() {
        let identity = planar([1., 0., 0., 0., 1., 0., 0., 0., 1.]).conjugated([10., 20.], [2., 4.]);
        assert!((identity.m11 - 1.).abs() <= 1e-9);
        assert!((identity.m22 - 1.).abs() <= 1e-9);
        assert!(identity.m41.abs() <= 1e-9);
        assert!(identity.m42.abs() <= 1e-9);
        assert!((identity.m44 - 1.).abs() <= 1e-9);
        let scaled = planar([1., 0., 0., 0., 1., 0., 5., 3., 1.]).conjugated([10., 20.], [2., 4.]);
        assert!((scaled.m41 - 10.).abs() <= 1e-9);
        assert!((scaled.m42 - 12.).abs() <= 1e-9);
        let around = planar([2., 0., 0., 0., 2., 0., 0., 0., 1.]).conjugated([10., 20.], [0., 0.]);
        assert!((around.m11 - 2.).abs() <= 1e-9);
        assert!((around.m22 - 2.).abs() <= 1e-9);
        assert!((around.m41 + 10.).abs() <= 1e-9);
        assert!((around.m42 + 20.).abs() <= 1e-9);
    }

    #[test]
    fn a_conjugated_matrix_handles_shear_perspective_and_negative_scale() {
        let matrix = planar([1.5, 0.25, 0.002, -0.5, 2.0, -0.004, 8.0, -12.0, 1.25]);
        close(
            matrix.conjugated([10., -5.], [-2., 4.]),
            [1.49, -0.495, -0.001, 0.24, 2.005, -0.001, -17.2, -39.275, 1.255],
        );
    }
}
