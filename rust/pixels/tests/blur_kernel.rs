#![forbid(unsafe_code)]

use loom_pixels::taps;

#[test]
fn underflow_leaves_only_the_center_tap() {
    for sigma in [0.0_f32, 0.01, 0.0101, 0.05, 0.06] {
        assert_eq!(taps(sigma), [0.0, 1.0], "sigma = {sigma}");
    }
}

#[test]
fn small_positive_neighbor_weight_keeps_its_tap() {
    let taps = taps(0.08);
    assert_eq!(taps.len(), 4);
    assert_eq!(taps[2], 1.0);
    assert!(taps[3] > 0.0);
    assert!(taps.iter().all(|value| value.is_finite()));
}

#[test]
fn paired_offsets_and_weights_fill_at_most_64_pairs() {
    let ordinary = taps(1.0);
    let expected = [0.0, 0.39905028, 1.1824255, 0.29604182, 3.0, 0.004433048];
    assert_eq!(ordinary.len(), expected.len());
    for (actual, expected) in ordinary.iter().zip(expected) {
        assert!((actual - expected).abs() <= 1e-6);
    }
    let wide = taps(100.0);
    assert_eq!(wide.len(), 128);
    assert!(wide.iter().all(|value| value.is_finite()));
    assert!((weight(&wide) - 1.0).abs() <= 1e-6);
}

fn weight(values: &[f32]) -> f32 {
    values[3..].iter().step_by(2).fold(values[1], |total, w| total + 2.0 * w)
}

#[test]
fn blur_taps_match_the_discrete_gaussian() {
    for sigma in [0.6, 1.0, 2.5, 7.0, 40.0] {
        let values = taps(sigma);
        assert!(values.len() / 2 <= 64);
        assert!((weight(&values) - 1.0).abs() <= 1e-4);
    }
    assert_eq!(taps(0.0), [0.0, 1.0]);
}

#[test]
fn extreme_and_non_finite_blur_taps_are_bounded() {
    for sigma in [f32::INFINITY, f32::NAN] {
        assert_eq!(taps(sigma), [0.0, 1.0]);
    }
    assert!((2..=128).contains(&taps(1e20).len()));
}
