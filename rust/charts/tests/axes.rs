use loom_charts::{
    ChartData, ChartKind, HitTest, Series, Span, VerticalScale, YTicks, align_scales, hit_test, scale_window,
    vertical_scale, vertical_ticks, y_range,
};

const WHOLE: Span = Span::new(0.0, 1.0);

fn scale(lower: f64, upper: f64, height: f64) -> VerticalScale {
    vertical_scale(Span::new(lower, upper), height, false)
}

fn ticks(scale: VerticalScale) -> YTicks {
    vertical_ticks(scale, scale.range(), "", None)
}

fn values(scale: VerticalScale) -> Vec<f64> {
    ticks(scale).ticks.iter().map(|tick| tick.value).collect()
}

fn heights(scale: VerticalScale) -> Vec<f64> {
    ticks(scale).ticks.iter().map(|tick| tick.normalized_y).collect()
}

fn data(x: &[f64], rows: &[&[f64]]) -> ChartData {
    ChartData::new(x.to_vec(), rows.iter().map(|row| Series::new("", row.to_vec())).collect())
}

#[test]
fn ticks_follow_the_height_and_both_axes_share_theirs() {
    let left = scale(12.0, 480.0, 175.0);
    assert_eq!(left.range(), Span::new(0.0, 600.0));
    assert_eq!(values(left), [0.0, 200.0, 400.0]);
    assert_eq!(heights(left), [0.0, 1.0 / 3.0, 2.0 / 3.0]);
    assert_eq!(values(scale(12.0, 480.0, 350.0)), [0.0, 100.0, 200.0, 300.0, 400.0]);
    assert_eq!(values(scale(0.0, 5.0, 85.0)), [0.0, 2.5]);

    let right = scale(2_100.0, 3_000.0, 175.0);
    let (left_axis, right_axis) = align_scales(left, right, true, true);
    assert_eq!(heights(left_axis), heights(right_axis));
    assert_eq!(values(right_axis), [2_000.0, 2_250.0, 2_500.0, 2_750.0]);
    let (alone, hidden) = align_scales(left, right, true, false);
    assert_eq!(alone, left);
    assert!(values(hidden).is_empty());
}

#[test]
fn abbreviated_ticks_keep_the_half_step_digit() {
    for (lower, upper, expected) in [(10_000., 10_100., "10.025K"), (-1_100_000., -1_000_000., "-1.075M")] {
        let axis = ticks(scale(lower, upper, 300.0));
        let loom_charts::TickLabel::Decimal { value, suffix } = axis.ticks[1].label else { panic!() };
        assert_eq!(format!("{value:.digits$}{suffix}", digits = axis.fraction_digits), expected);
    }
}

#[test]
fn a_range_without_a_span_has_no_ticks() {
    assert!(vertical_ticks(scale(0.0, 30.0, 175.0), Span::new(5.0, 5.0), "", None).ticks.is_empty());
}

#[test]
fn repeated_ends_count_for_the_scale() {
    let x = [0.0, 0.0, 1.0, 2.0, 2.0];
    let window = scale_window(&x, WHOLE, 0.0);
    assert_eq!(window, 0..5);
    let data = data(&x, &[&[90.0, 2.0, 3.0, 4.0, -10.0]]);
    let limits = y_range(&data, ChartKind::Line, &[true], None, window, false);
    assert_eq!(limits, Ok((Span::new(-10.0, 90.0), None)));
}

#[test]
fn repeated_inner_edges_and_a_flat_domain_are_covered() {
    let x = [0.0, 1.0, 1.0, 2.0, 3.0, 3.0, 4.0];
    assert_eq!(scale_window(&x, Span::new(0.25, 0.75), 0.0), 1..6);
    assert_eq!(scale_window(&x, Span::new(0.375, 0.625), 0.0), 2..5);
    assert_eq!(scale_window(&[7.0, 7.0, 7.0], WHOLE, 0.0), 0..3);
}

#[test]
fn the_range_of_a_long_line_is_its_lowest_and_highest_value() {
    let row: Vec<f64> =
        (0..10_000).map(|index| (f64::from(index) * 0.037).sin() * 500.0 + f64::from(index % 97) * 3.5).collect();
    let x: Vec<f64> = (0..10_000).map(f64::from).collect();
    let data = data(&x, &[&row]);
    for window in [0..10_000, 13..9876, 64..128, 63..257, 4000..4200, 9950..10_000] {
        let low = row[window.clone()].iter().copied().fold(f64::INFINITY, f64::min);
        let high = row[window.clone()].iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let range = y_range(&data, ChartKind::Line, &[true], None, window, false);
        assert_eq!(range, Ok((Span::new(low, high), None)));
    }
}

#[test]
fn the_range_covers_both_ends_and_the_blocks_between() {
    let x: Vec<f64> = (0..1000).map(f64::from).collect();
    for (low, high) in [(3, 700), (700, 3), (300, 900), (999, 4), (4, 999), (511, 512)] {
        let mut row = vec![5.0; 1000];
        (row[low], row[high]) = (-2.0, 9.0);
        let range = y_range(&data(&x, &[&row]), ChartKind::Line, &[true], None, 1..1000, false);
        assert_eq!(range, Ok((Span::new(-2.0, 9.0), None)), "lowest at {low}, highest at {high}");
    }
}

#[test]
fn a_stack_is_as_high_as_its_highest_sum_in_part_of_a_block_and_in_quiet_ones() {
    const COUNT: usize = 1067;
    let (mut a, mut b) = (vec![-1.0; COUNT], vec![0.0; COUNT]);
    (a[0], a[17], a[933]) = (900.0, 80.0, 60.0);
    (b[31], b[933], b[COUNT - 1]) = (24.0, 48.0, 800.0);
    let x: Vec<f64> = (0..COUNT).map(|index| index as f64).collect();
    let data = data(&x, &[&a, &b, &a]);
    for window in [0..COUNT, 1..COUNT - 1, 17..933, 32..932, 64..128, 933..934] {
        let peak = window.clone().map(|i| a[i].max(0.0) * 0.75 + b[i].max(0.0) * 0.5).fold(0.0, f64::max);
        for kind in [ChartKind::StackedArea, ChartKind::StackedBars] {
            let range = y_range(&data, kind, &[], Some(&[0.75, 0.5, 0.0]), window.clone(), false);
            assert_eq!(range, Ok((Span::new(0.0, if peak > 0.0 { peak } else { 1.0 }), None)), "{kind:?} {window:?}");
        }
    }
}

#[test]
fn bars_and_stacks_without_positive_values_have_a_scale_of_one() {
    for row in [[0.0, 0.0, 0.0], [-4.0, 0.0, -2.0]] {
        let data = data(&[0.0, 1.0, 2.0], &[&row, &row]);
        for kind in [ChartKind::Bars, ChartKind::StackedBars, ChartKind::StackedArea, ChartKind::Step] {
            for visible in [[true, true], [true, false], [false, false]] {
                let range = y_range(&data, kind, &visible, None, 0..3, false);
                assert_eq!(range, Ok((WHOLE, None)), "{kind:?} {visible:?}");
            }
        }
        assert_eq!(y_range(&data, ChartKind::Step, &[true, true], None, 0..3, true), Ok((WHOLE, Some(WHOLE))));
    }
}

#[test]
fn the_step_of_the_samples_is_the_first_one_that_is_longer_than_zero() {
    for (x, step) in [(&[10.0, 10.0, 20.0][..], 5.0), (&[10.0, 10.0, 10.0], 1.0), (&[5.0], 1.0), (&[], 1.0)] {
        assert_eq!(data(x, &[x]).step_interval(), step);
    }
}

fn pointer(normalized_x: f64) -> HitTest {
    HitTest { range: WHOLE, normalized_x, step_interval: 1.0, midpoint: false, leading_interval: 0.0 }
}

#[test]
fn the_pointer_finds_the_nearest_sample_and_the_bar_under_it() {
    let days: Vec<f64> = (0..10).map(|index| 1_704_067_200.0 + f64::from(index) * 86_400.0).collect();
    let middle = HitTest { step_interval: 86_400.0, ..pointer(0.5) };
    assert!(matches!(hit_test(&days, middle).map(|hit| hit.index), Some(4 | 5)));
    assert_eq!(hit_test(&days, HitTest { midpoint: true, ..middle }).map(|hit| hit.index), Some(5));

    let bars = HitTest { leading_interval: 1.0, ..pointer(0.6) };
    assert_eq!(hit_test(&[1.0, 2.0, 3.0, 4.0], bars).map(|hit| hit.index), Some(1));
    assert_eq!(hit_test(&[1.0, 2.0, 3.0, 4.0], HitTest { midpoint: true, ..bars }).map(|hit| hit.index), Some(2));
}

const UNEVEN: [f64; 3] = [10.0, 20.0, 100.0];

fn bucket(normalized_x: f64) -> HitTest {
    HitTest { step_interval: 10.0, midpoint: true, leading_interval: 10.0, ..pointer(normalized_x) }
}

fn near(value: f64, expected: f64) -> bool {
    (value - expected).abs() < 1e-12
}

#[test]
fn a_wide_bucket_has_one_selection_and_one_anchor() {
    for position in [0.3, 0.6, 0.99] {
        let hit = hit_test(&UNEVEN, bucket(position)).unwrap();
        assert_eq!((hit.index, hit.x), (2, 100.0));
        assert!(near(hit.normalized_x, 0.6), "{hit:?}");
    }
}

#[test]
fn a_zoomed_bucket_is_found_where_it_is_shown() {
    let hit = hit_test(&UNEVEN, HitTest { range: Span::new(0.2, 1.0), ..bucket(0.1) }).unwrap();
    assert_eq!(hit.index, 2);
    assert!(near(hit.normalized_x, 0.5), "{hit:?}");
}

#[test]
fn the_first_bucket_has_a_middle_and_a_shared_edge_belongs_to_the_left_one() {
    let first = hit_test(&UNEVEN, bucket(0.0)).unwrap();
    assert!(near(first.normalized_x, 0.05), "{first:?}");
    assert_eq!(hit_test(&UNEVEN, bucket(0.2)).map(|hit| hit.index), Some(1));
    let line = HitTest { step_interval: 10.0, ..pointer(0.2) };
    assert_eq!(hit_test(&UNEVEN, line).map(|hit| hit.index), Some(1));
}

#[test]
fn a_pointer_over_a_chart_without_points_hits_nothing() {
    let test = pointer(0.6);
    assert!(hit_test(&[], test).is_none());
    let hit = hit_test(&[4., 5., 6.], test).unwrap();
    assert_eq!((hit.index, hit.normalized_x), (1, 0.5));
}

#[test]
fn limits_have_a_second_axis_only_when_the_chart_has_one() {
    let chart = data(&[1., 2.], &[&[3., 5.], &[-7., 2.]]);
    let limits = |kind, window, dual| y_range(&chart, kind, &[], Some(&[1., 1.]), window, dual).unwrap();
    assert_eq!(limits(ChartKind::Line, 0..2, true), (Span::new(3., 5.), Some(Span::new(-7., 2.))));
    assert_eq!(limits(ChartKind::Line, 0..2, false), (Span::new(-7., 5.), None));
    assert_eq!(limits(ChartKind::Line, 2..2, true), (WHOLE, Some(WHOLE)));
    assert_eq!(limits(ChartKind::Percent, 0..usize::MAX, true), (Span::new(0., 100.), None));
}

#[test]
fn limits_skip_missing_numbers_and_reach_the_last_one() {
    let chart = data(&[0., 1., 2., 3., 4.], &[&[4., 1., 2., f64::NAN, 9.]]);
    let limits = |window| y_range(&chart, ChartKind::Line, &[], Some(&[1.]), window, false).unwrap().0;
    for window in [0..5, 1..5, 1..usize::MAX] {
        assert_eq!(limits(window), Span::new(1., 9.));
    }
    assert_eq!(limits(0..2), Span::new(1., 4.));
    for (first, end) in [(3, 4), (2, 2), (1, 0), (5, 9)] {
        assert_eq!(limits(first..end), WHOLE);
    }
}
