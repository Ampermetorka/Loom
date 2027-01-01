use crate::number::unit;
use crate::transforms::Matrix;
use crate::{Point, Rect, Size};
use std::ops::Add;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Part {
    Whole,
    X,
    Y,
    Width,
    Height,
    Origin,
    Size,
    Scale,
    ScaleX,
    ScaleY,
    Translation,
    TranslationX,
    TranslationY,
    Rotation,
}

impl Part {
    pub(super) fn covered(self, shown: &Value, value: &Value) -> u32 {
        let is_rect = matches!(shown, Value::Rect(_));
        match self {
            Self::Whole if is_rect && matches!(value, Value::Size(_)) => 0b1100,
            Self::X => 0b01,
            Self::Y => 0b10,
            Self::Width => if is_rect { 0b0100 } else { 0b01 },
            Self::Height => if is_rect { 0b1000 } else { 0b10 },
            Self::Origin => 0b0011,
            Self::Size => 0b1100,
            _ => u32::MAX,
        }
    }
}

pub fn key_path(text: &str) -> (&str, Part) {
    let Some((property, suffix)) = text.split_once('.') else {
        return (text, Part::Whole);
    };
    let part = match suffix {
        "x" | "origin.x" => Part::X,
        "y" | "origin.y" => Part::Y,
        "width" | "size.width" => Part::Width,
        "height" | "size.height" => Part::Height,
        "origin" => Part::Origin,
        "size" => Part::Size,
        "scale" => Part::Scale,
        "scale.x" => Part::ScaleX,
        "scale.y" => Part::ScaleY,
        "translation" => Part::Translation,
        "translation.x" => Part::TranslationX,
        "translation.y" => Part::TranslationY,
        "rotation" | "rotation.z" => Part::Rotation,
        _ => return (text, Part::Whole),
    };
    (property, part)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Point(Point),
    Size(Size),
    Rect(Rect),
    Color([f64; 4]),
    Transform(Matrix),
    Numbers(Vec<f64>),
    Colors(Vec<[f64; 4]>),
}

impl Value {
    pub fn is_finite(&self) -> bool {
        let finite = |value: &f64| value.is_finite();
        match self {
            Self::Number(value) => value.is_finite(),
            Self::Point(value) => value.x.is_finite() && value.y.is_finite(),
            Self::Size(value) => value.width.is_finite() && value.height.is_finite(),
            Self::Rect(value) => {
                [value.origin.x, value.origin.y, value.size.width, value.size.height].iter().all(finite)
            }
            Self::Color(value) => value.iter().all(finite),
            Self::Transform(value) => value.0.iter().all(finite),
            Self::Numbers(values) => values.iter().all(finite),
            Self::Colors(values) => values.iter().flatten().all(finite),
        }
    }

    pub fn mixed(&self, other: &Self, fraction: f64) -> Self {
        if let (Self::Transform(a), Self::Transform(b)) = (self, other) {
            return Self::Transform(a.interpolated(*b, fraction));
        }
        self.combined(other, |a, b| a + (b - a) * fraction)
            .unwrap_or_else(|| if fraction < 1. { self.clone() } else { other.clone() })
    }

    fn combined(&self, other: &Self, join: impl Fn(f64, f64) -> f64) -> Option<Self> {
        let point = |a: Point, b: Point| Point { x: join(a.x, b.x), y: join(a.y, b.y) };
        let size = |a: Size, b: Size| Size { width: join(a.width, b.width), height: join(a.height, b.height) };
        let color = |a: &[f64; 4], b: &[f64; 4]| std::array::from_fn(|i| unit(join(a[i], b[i])));
        Some(match (self, other) {
            (Self::Number(a), Self::Number(b)) => Self::Number(join(*a, *b)),
            (Self::Point(a), Self::Point(b)) => Self::Point(point(*a, *b)),
            (Self::Size(a), Self::Size(b)) => Self::Size(size(*a, *b)),
            (Self::Rect(a), Self::Rect(b)) => {
                Self::Rect(Rect { origin: point(a.origin, b.origin), size: size(a.size, b.size) })
            }
            (Self::Color(a), Self::Color(b)) => Self::Color(color(a, b)),
            (Self::Numbers(a), Self::Numbers(b)) if a.len() == b.len() => {
                Self::Numbers(a.iter().zip(b).map(|(&a, &b)| join(a, b)).collect())
            }
            (Self::Colors(a), Self::Colors(b)) if a.len() == b.len() => {
                Self::Colors(a.iter().zip(b).map(|(a, b)| color(a, b)).collect())
            }
            _ => return None,
        })
    }

    pub fn applied(&self, shown: &Self, part: Part, additive: bool) -> Self {
        let part =
            if matches!((part, shown, self), (Part::Whole, Self::Rect(_), Self::Size(_))) { Part::Size } else { part };
        if part != Part::Whole {
            let Some(old) = shown.value(part) else {
                return shown.clone();
            };
            if !additive {
                return shown.replacing(part, self);
            }
            return old.combined(self, Add::add).map_or_else(|| shown.clone(), |value| shown.replacing(part, &value));
        }
        if !additive {
            return self.clone();
        }
        if let (Self::Transform(own), Self::Transform(base)) = (self, shown) {
            return Self::Transform(own.concat(*base));
        }
        shown.combined(self, Add::add).unwrap_or_else(|| shown.clone())
    }

    pub fn value(&self, part: Part) -> Option<Self> {
        Some(match (part, self) {
            (Part::Whole, _) => self.clone(),
            (Part::X, Self::Point(value) | Self::Rect(Rect { origin: value, .. })) => Self::Number(value.x),
            (Part::Y, Self::Point(value) | Self::Rect(Rect { origin: value, .. })) => Self::Number(value.y),
            (Part::Origin, Self::Rect(value)) => Self::Point(value.origin),
            (Part::Size, Self::Rect(value)) => Self::Size(value.size),
            (Part::Width, Self::Size(value) | Self::Rect(Rect { size: value, .. })) => Self::Number(value.width),
            (Part::Height, Self::Size(value) | Self::Rect(Rect { size: value, .. })) => Self::Number(value.height),
            (Part::Scale | Part::ScaleX, Self::Transform(value)) => Self::Number(plane_scale(value).width),
            (Part::ScaleY, Self::Transform(value)) => Self::Number(plane_scale(value).height),
            (Part::Translation, Self::Transform(Matrix(value))) => {
                Self::Size(Size { width: value[12], height: value[13] })
            }
            (Part::TranslationX, Self::Transform(Matrix(value))) => Self::Number(value[12]),
            (Part::TranslationY, Self::Transform(Matrix(value))) => Self::Number(value[13]),
            (Part::Rotation, Self::Transform(value)) => Self::Number(plane_rotation(value)),
            _ => return None,
        })
    }

    fn replacing(&self, part: Part, new: &Self) -> Self {
        match (self, new) {
            (&Self::Point(mut value), &Self::Number(next)) => {
                if part == Part::X {
                    value.x = next;
                } else {
                    value.y = next;
                }
                Self::Point(value)
            }
            (&Self::Size(mut value), &Self::Number(next)) => {
                if part == Part::Width {
                    value.width = next;
                } else {
                    value.height = next;
                }
                Self::Size(value)
            }
            (&Self::Rect(mut value), &Self::Number(next)) => {
                match part {
                    Part::X => value.origin.x = next,
                    Part::Y => value.origin.y = next,
                    Part::Width => value.size.width = next,
                    _ => value.size.height = next,
                }
                Self::Rect(value)
            }
            (&Self::Rect(value), &Self::Point(next)) => Self::Rect(Rect { origin: next, ..value }),
            (&Self::Rect(value), &Self::Size(next)) => Self::Rect(Rect { size: next, ..value }),
            (&Self::Transform(mut value), &Self::Size(next)) if part == Part::Translation => {
                (value.0[12], value.0[13]) = (next.width, next.height);
                Self::Transform(value)
            }
            (&Self::Transform(mut value), &Self::Number(next)) => {
                match part {
                    Part::TranslationX => value.0[12] = next,
                    Part::TranslationY => value.0[13] = next,
                    Part::Rotation => turn_plane(&mut value, next),
                    Part::ScaleX => scale_plane(&mut value, Some(next), None),
                    Part::ScaleY => scale_plane(&mut value, None, Some(next)),
                    Part::Scale => scale_plane(&mut value, Some(next), Some(next)),
                    _ => {}
                }
                Self::Transform(value)
            }
            _ => self.clone(),
        }
    }
}

fn plane_sign(Matrix(m): &Matrix) -> f64 {
    if m[0] * m[5] - m[1] * m[4] < 0. { -1. } else { 1. }
}

fn plane_rotation(matrix: &Matrix) -> f64 {
    let [a, b, _, _, c, d, ..] = matrix.0;
    if b == 0. && c == 0. && a > 0. && d < 0. {
        0.
    } else if a == 0. && b == 0. {
        (-c).atan2(d)
    } else {
        let sign = plane_sign(matrix);
        (b * sign).atan2(a * sign)
    }
}

fn plane_scale(matrix: &Matrix) -> Size {
    let [a, b, _, _, c, d, ..] = matrix.0;
    let sign = plane_sign(matrix);
    Size { width: sign * a.hypot(b), height: sign * c.hypot(d) }
}

fn scale_plane(matrix: &mut Matrix, width: Option<f64>, height: Option<f64>) {
    let old = plane_scale(matrix);
    let turn = plane_rotation(matrix);
    let m = &mut matrix.0;
    if let Some(width) = width {
        (m[0], m[1]) = if old.width == 0. {
            (turn.cos() * width, turn.sin() * width)
        } else {
            (m[0] / old.width * width, m[1] / old.width * width)
        };
    }
    if let Some(height) = height {
        (m[4], m[5]) = if old.height == 0. {
            (-turn.sin() * height, turn.cos() * height)
        } else {
            (m[4] / old.height * height, m[5] / old.height * height)
        };
    }
}

fn turn_plane(matrix: &mut Matrix, angle: f64) {
    let (up, across) = (angle - plane_rotation(matrix)).sin_cos();
    let m = &mut matrix.0;
    for row in [0, 4] {
        let (x, y) = (m[row], m[row + 1]);
        (m[row], m[row + 1]) = (x * across - y * up, x * up + y * across);
    }
}

#[cfg(test)]
mod tests {
    use super::{Part, Value, key_path};
    use crate::transforms::{Affine, Matrix};
    use crate::{Point, Rect, Size};

    #[test]
    fn every_kind_of_property_moves_halfway() {
        let cases = [
            (Value::Number(0.), Value::Number(3.), Value::Number(1.5)),
            (Value::Number(1.), Value::Number(2.), Value::Number(1.5)),
            (
                Value::Point(Point { x: 0., y: 4. }),
                Value::Point(Point { x: 2., y: 0. }),
                Value::Point(Point { x: 1., y: 2. }),
            ),
            (
                Value::Size(Size { width: 2., height: 0. }),
                Value::Size(Size { width: 4., height: 6. }),
                Value::Size(Size { width: 3., height: 3. }),
            ),
            (
                Value::Rect(Rect::new(0., 0., -10., 0.)),
                Value::Rect(Rect::new(2., 4., 10., 8.)),
                Value::Rect(Rect::new(1., 2., 0., 4.)),
            ),
            (Value::Color([0., 0., 1., 1.]), Value::Color([1., 0., 0., 0.]), Value::Color([0.5, 0., 0.5, 0.5])),
            (
                Value::Transform(Matrix::IDENTITY),
                Value::Transform(Matrix::IDENTITY.translated(10., 4., 0.)),
                Value::Transform(Matrix::IDENTITY.translated(5., 2., 0.)),
            ),
            (Value::Numbers(vec![0., 1.]), Value::Numbers(vec![1., 1.]), Value::Numbers(vec![0.5, 1.])),
        ];
        for (from, to, half) in cases {
            assert_eq!(from.mixed(&to, 0.5), half);
        }
    }

    #[test]
    fn parts_of_a_property_change_only_themselves() {
        let model = Value::Point(Point { x: 20., y: 20. });
        let bounds = Value::Rect(Rect::new(1., 2., 30., 40.));
        let apply = |path, value: Value, model: &Value, additive| value.applied(model, key_path(path).1, additive);
        assert_eq!(apply("position.x", Value::Number(3.), &model, false), Value::Point(Point { x: 3., y: 20. }));
        assert_eq!(apply("position.y", Value::Number(3.), &model, true), Value::Point(Point { x: 20., y: 23. }));
        let narrow = apply("bounds.size.width", Value::Number(5.), &bounds, false);
        assert_eq!(
            apply("bounds.size.height", Value::Number(-4.), &narrow, true),
            Value::Rect(Rect::new(1., 2., 5., 36.))
        );
        assert_eq!(
            apply("bounds", Value::Rect(Rect::new(4., 0., -10., 0.)), &bounds, true),
            Value::Rect(Rect::new(5., 2., 20., 40.))
        );
        assert_eq!(
            apply("bounds.origin", Value::Point(Point { x: 9., y: 9. }), &bounds, false),
            Value::Rect(Rect::new(9., 9., 30., 40.))
        );
        assert_eq!(key_path("shadow.unknown"), ("shadow.unknown", Part::Whole));
        assert_eq!(
            apply("bounds", Value::Size(Size { width: -5., height: -6. }), &bounds, false).value(Part::Size),
            Some(Value::Size(Size { width: -5., height: -6. }))
        );
    }

    #[test]
    fn scales_and_transforms_add_up_as_in_core_animation() {
        let turned = Value::Transform(Matrix::affine(Affine::rotation(0.5)));
        let scaled = Value::Number(0.5).applied(&turned, Part::Scale, false);
        let scaled = Value::Number(0.25).applied(&scaled, Part::Scale, true);
        let moved = Value::Transform(Matrix::IDENTITY.translated(10., 0., 0.)).applied(&scaled, Part::Whole, true);
        let Value::Transform(Matrix(matrix)) = moved else {
            panic!("Expected a transform");
        };
        for (index, expected) in [
            (0, 0.6581869214177796),
            (1, 0.35956915395315225),
            (4, -0.35956915395315225),
            (12, 6.581869214177796),
            (13, 3.5956915395315225),
        ] {
            assert!((matrix[index] - expected).abs() <= 1e-9);
        }
        let zero = Value::Transform(Matrix::affine(Affine([0.; 6])));
        let identity = Value::Transform(Matrix::IDENTITY);
        assert_eq!(Value::Number(1.).applied(&zero, Part::Scale, false), identity);
        let turned = Value::Number(1.).applied(&identity, Part::Rotation, false);
        let Some(Value::Number(angle)) = turned.value(Part::Rotation) else {
            panic!("Expected a rotation angle");
        };
        assert!((angle - 1.).abs() <= 1e-9);
    }

    #[test]
    fn a_mirrored_transform_has_the_scales_core_animation_reports() {
        for (x, y) in [(-2., 3.), (2., -3.)] {
            let mirrored = Value::Transform(Matrix::IDENTITY.scaled(x, y, 1.));
            assert_eq!(mirrored.value(Part::ScaleX), Some(Value::Number(-2.)));
            assert_eq!(mirrored.value(Part::ScaleY), Some(Value::Number(-3.)));
            assert_eq!(Value::Number(-2.).applied(&mirrored, Part::ScaleX, false), mirrored);
        }
        let flipped = Value::Transform(Matrix::IDENTITY.scaled(1., -1., 1.));
        assert_eq!(Value::Number(0.).applied(&flipped, Part::Rotation, false), flipped);
    }

    #[test]
    fn colors_of_a_gradient_mix_one_by_one() {
        let (black, white) = ([0., 0., 0., 1.], [1.; 4]);
        let from = Value::Colors(vec![black, white]);
        let to = Value::Colors(vec![white, white]);
        assert_eq!(from.mixed(&to, 0.5), Value::Colors(vec![[0.5, 0.5, 0.5, 1.], white]));
        let shorter = Value::Colors(vec![white]);
        assert_eq!(from.mixed(&shorter, 0.5), from);
        assert_eq!(from.mixed(&shorter, 1.), shorter);
        assert_eq!(from.applied(&shorter, Part::Whole, true), shorter);
        assert_eq!(Value::Colors(vec![[0.5; 4]; 2]).applied(&from, Part::Whole, true), from.mixed(&to, 0.5));
    }
}
