type Matrix = [f64; 20];

fn matrix(rows: [[f64; 4]; 3]) -> Matrix {
    let mut out = [0.0; 20];
    for (row, values) in rows.iter().enumerate() {
        out[row * 5..row * 5 + 3].copy_from_slice(&values[..3]);
        out[row * 5 + 4] = values[3];
    }
    out[18] = 1.0;
    out
}

fn diagonal(value: f64, offset: f64) -> Matrix {
    matrix(std::array::from_fn(|row| {
        std::array::from_fn(|c| {
            if c == 3 {
                offset
            } else if c == row {
                value
            } else {
                0.0
            }
        })
    }))
}

pub fn same() -> Matrix {
    diagonal(1.0, 0.0)
}

pub fn highlight(dark: bool) -> Matrix {
    if dark {
        [
            1.1298, -0.2361, -0.0237, 0.0, -0.07, -0.0701, 0.964, -0.0238, 0.0, -0.07, -0.0702,
            -0.236, 1.1762, 0.0, -0.07, 0.0, 0.0, 0.0, 1.0, 0.0,
        ]
    } else {
        [
            1.1851, -0.0502, -0.005, 0.0, -0.2, -0.0149, 1.1499, -0.0051, 0.0, -0.2, -0.0149,
            -0.05, 1.1949, 0.0, -0.2, 0.0, 0.0, 0.0, 1.0, 0.0,
        ]
    }
}

pub fn neutral(dark: bool) -> Matrix {
    diagonal(0.3125, if dark { 0.9375 } else { -0.25 })
}

pub fn selected(color: &[f64], dark: bool) -> Matrix {
    let [r, g, b] = match color {
        [r, g, b, ..] => [*r, *g, *b],
        _ => return neutral(dark),
    };
    let high = [g, b]
        .iter()
        .fold(r, |top, &v| if top < v { v } else { top });
    let low = [g, b]
        .iter()
        .fold(r, |bottom, &v| if v < bottom { v } else { bottom });
    if (high - low)
        .partial_cmp(&(0.05 * high))
        .is_none_or(|order| order.is_le())
    {
        return neutral(dark);
    }
    let saturation = 1.0 - low / high;
    let weights = [r, g, b].map(|v| if dark { v } else { 1.0 - v });
    let length = weights.iter().fold(0.0, |sum, w| sum + w * w);
    matrix(std::array::from_fn(|row| {
        let gain = (if dark { 0.5 } else { 0.15 * (1.0 + color[row]) }) * saturation / length;
        let slope: [f64; 3] = std::array::from_fn(|c| {
            weights[c] * gain
                + if c == row {
                    0.5 * (1.0 - saturation)
                } else {
                    0.0
                }
        });
        let total = slope.iter().fold(0.0, |sum, v| sum + v);
        [
            slope[0],
            slope[1],
            slope[2],
            color[row] - if dark { 0.0 } else { total },
        ]
    }))
}

pub fn blend(matrix: &Matrix, color: &[f64], amount: f64) -> Matrix {
    if color.len() < 3 {
        return *matrix;
    }
    std::array::from_fn(|index| {
        if index >= 15 {
            matrix[index]
        } else {
            matrix[index] * amount
                + if index % 5 == 4 {
                    color[index / 5] * (1.0 - amount)
                } else {
                    0.0
                }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(matrix: Matrix, rows: &[[f64; 4]]) {
        for (row, expected) in rows.iter().enumerate() {
            for (column, value) in [0, 1, 2, 4].into_iter().zip(expected) {
                let found = matrix[row * 5 + column];
                assert!(
                    (found - value).abs() <= 1e-4,
                    "{row} {column}: {found} is not {value}"
                );
            }
        }
    }

    #[test]
    fn selected_ink_follows_the_accent_as_on_ios() {
        let blue = [36.0, 129.0, 204.0].map(|v| v / 255.0);
        check(
            selected(&blue, false),
            &[
                [0.2067, 0.0682, 0.0276, -0.1613],
                [0.1564, 0.1782, 0.0364, 0.1349],
                [0.1869, 0.1075, 0.1318, 0.3738],
            ],
        );
        check(
            selected(&blue, true),
            &[
                [0.1517, 0.2274, 0.3597, 0.1412],
                [0.0635, 0.3157, 0.3597, 0.5059],
                [0.0635, 0.2274, 0.4479, 0.8],
            ],
        );
        check(
            selected(&[1.0, 0.0, 0.0], false),
            &[
                [0.0, 0.15, 0.15, 0.7],
                [0.0, 0.075, 0.075, -0.15],
                [0.0, 0.075, 0.075, -0.15],
            ],
        );
        check(
            selected(&[1.0, 0.0, 0.0], true),
            &[
                [0.5, 0.0, 0.0, 1.0],
                [0.5, 0.0, 0.0, 0.0],
                [0.5, 0.0, 0.0, 0.0],
            ],
        );
    }

    #[test]
    fn grey_accents_use_the_neutral_ink() {
        assert_eq!(selected(&[0.0, 0.0, 0.0], false), neutral(false));
        assert_eq!(selected(&[1.0, 1.0, 1.0], true), neutral(true));
        check(
            neutral(false),
            &[
                [0.3125, 0.0, 0.0, -0.25],
                [0.0, 0.3125, 0.0, -0.25],
                [0.0, 0.0, 0.3125, -0.25],
            ],
        );
        check(neutral(true), &[[0.3125, 0.0, 0.0, 0.9375]]);
    }

    #[test]
    fn ink_starts_as_the_icons_own_color() {
        let ink = neutral(false);
        check(
            blend(&ink, &[0.2, 0.4, 0.6], 0.0),
            &[
                [0.0, 0.0, 0.0, 0.2],
                [0.0, 0.0, 0.0, 0.4],
                [0.0, 0.0, 0.0, 0.6],
            ],
        );
        assert_eq!(blend(&ink, &[0.2, 0.4, 0.6], 1.0), ink);
        check(
            blend(&ink, &[0.2, 0.4, 0.6], 0.5),
            &[[0.15625, 0.0, 0.0, -0.025]],
        );
    }

    #[test]
    fn the_neutral_ink_of_a_light_bar_is_the_matrix_the_icon_colour_test_uses() {
        assert_eq!(
            neutral(false),
            [
                0.3125, 0.0, 0.0, 0.0, -0.25, 0.0, 0.3125, 0.0, 0.0, -0.25, 0.0, 0.0, 0.3125, 0.0,
                -0.25, 0.0, 0.0, 0.0, 1.0, 0.0
            ]
        );
    }
}
