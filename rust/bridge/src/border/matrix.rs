use super::guard;
use loom_motion::transforms::Matrix;

#[repr(C)]
#[derive(Clone, Copy)]
struct Transform {
    elements: [f64; 16],
}

impl From<Matrix> for Transform {
    fn from(value: Matrix) -> Self {
        Self { elements: value.0 }
    }
}

control_calls! {
    fn loom_matrix_rotation(angle:f64, x:f64, y:f64, z:f64) -> Transform = Matrix::IDENTITY.into(),
        Matrix::rotation(angle, [x, y, z]).into();
    fn loom_matrix_mix(a:Transform, b:Transform, k:f64) -> Transform = a,
        Matrix(a.elements).interpolated(Matrix(b.elements), k).into();
    fn loom_matrix_concat(a:Transform, b:Transform) -> Transform = a,
        Matrix(a.elements).concat(Matrix(b.elements)).into();
    fn loom_matrix_translate(a:Transform, x:f64, y:f64, z:f64) -> Transform = a,
        Matrix(a.elements).translated(x, y, z).into();
    fn loom_matrix_scale(a:Transform, x:f64, y:f64, z:f64) -> Transform = a,
        Matrix(a.elements).scaled(x, y, z).into();
    fn loom_matrix_rotate(a:Transform, angle:f64, x:f64, y:f64, z:f64) -> Transform = a,
        Matrix(a.elements).rotated(angle, [x, y, z]).into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_border_preserves_every_component_and_composition_order() {
        let a = Matrix(std::array::from_fn(|i| i as f64 - 7.));
        let b = Matrix(std::array::from_fn(|i| (i * i) as f64 + 1.));
        assert_ne!(a.concat(b), b.concat(a));
        assert_eq!(
            loom_matrix_concat(a.into(), b.into()).elements,
            a.concat(b).0
        );
        assert_eq!(
            loom_matrix_mix(a.into(), b.into(), 0.25).elements,
            a.interpolated(b, 0.25).0
        );
        assert_eq!(
            loom_matrix_translate(a.into(), -2., 3., 4.).elements,
            a.translated(-2., 3., 4.).0
        );
        assert_eq!(
            loom_matrix_scale(a.into(), 3., 0.5, -1.).elements,
            a.scaled(3., 0.5, -1.).0
        );
        assert_eq!(
            loom_matrix_rotate(a.into(), 1., 3., 2., 1.).elements,
            a.rotated(1., [3., 2., 1.]).0
        );
    }

    #[test]
    fn rotation_is_independent_of_axis_magnitude_and_ignores_invalid_axes() {
        let rotation = |scale: f64| {
            loom_matrix_rotation(std::f64::consts::FRAC_PI_3, scale, -2. * scale, 2. * scale)
                .elements
        };
        for magnitude in [f64::MAX / 4., f64::MIN_POSITIVE] {
            assert_eq!(rotation(magnitude), rotation(1.));
        }
        for x in [0., f64::INFINITY, f64::NAN] {
            assert_eq!(
                loom_matrix_rotation(1., x, 0., 0.).elements,
                Matrix::IDENTITY.0
            );
        }
    }
}
