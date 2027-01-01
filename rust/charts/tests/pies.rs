use std::f64::consts::PI;

use loom_charts::{
    ChartData, PieCircle, PieSlice, Point, Series, Span, hit_pie, page_index, page_range, pie_slices, zoom_window,
};

const WHOLE: Span = Span::new(0.0, 1.0);

fn data(x: &[f64], rows: &[&[f64]]) -> ChartData {
    ChartData::new(x.to_vec(), rows.iter().map(|row| Series::new("", row.to_vec())).collect())
}

fn sums(slices: &[PieSlice]) -> Vec<f64> {
    slices.iter().map(|slice| slice.sum).collect()
}

fn percents(slices: &[PieSlice]) -> Vec<i64> {
    slices.iter().map(|slice| slice.percent).collect()
}

fn near(value: f64, expected: f64) -> bool {
    (value - expected).abs() < 1e-9
}

#[test]
fn a_part_of_the_days_keeps_fractional_sums_across_quiet_blocks() {
    let x: Vec<f64> = (0..=1024).map(f64::from).collect();
    let mut a = vec![-1.0; x.len()];
    (a[126], a[898]) = (77.0, 77.0);
    (a[127], a[512], a[897]) = (0.1, 0.2, 0.3);
    let data = data(&x, &[&a, &vec![1.0; x.len()]]);
    let range = Span::new(127.0 / 1024.0, 897.0 / 1024.0);
    let slices = pie_slices(&data, &[], Some(&[0.5, 1.0]), range, None);
    assert_eq!(sums(&slices), [(0.1 + 0.2 + 0.3) * 0.5, 771.0]);
    let day = |index| pie_slices(&data, &[true, false], None, range, Some(index));
    assert_eq!(sums(&day(512)), [0.2]);
    assert!(day(513).is_empty());
}

#[test]
fn a_zoom_opens_seven_days_and_shows_one() {
    for (index, count, window) in [(0, 30, 0..7), (12, 30, 9..16), (29, 30, 23..30), (2, 4, 0..4)] {
        assert_eq!(zoom_window(index, count), Ok(window));
    }
    for index in 0..7 {
        let page = page_range(index, 7);
        assert!((page.upper - page.lower - 1.0 / 7.0).abs() < 1e-12);
        assert_eq!(page_index((page.lower + page.upper) / 2.0, 7), index as usize);
    }
    let data = data(&[1.0, 2.0, 3.0], &[&[1.0, 2.0, 3.0], &[10.0, 20.0, 30.0]]);
    assert_eq!(sums(&pie_slices(&data, &[true, true], None, WHOLE, Some(1))), [2.0, 20.0]);
}

#[test]
fn a_zoomed_pie_shows_the_day_it_was_opened_on() {
    let x: Vec<f64> = (1..=9).map(f64::from).collect();
    let left = [10.0, 10.0, 10.0, 10.0, 90.0, 10.0, 10.0, 10.0, 10.0];
    let whole = data(&x, &[&[30.0; 9], &left]);
    let shown = |data: &ChartData, day| -> Vec<_> {
        pie_slices(data, &[true, true], Some(&[1.0, 1.0]), WHOLE, day)
            .iter()
            .map(|slice| (slice.series, slice.sum))
            .collect()
    };
    assert_eq!(shown(&whole, None), [(0, 270.0), (1, 170.0)]);
    let window = zoom_window(4, 9).unwrap();
    let week = data(&x[window.clone()], &[&[30.0; 7], &left[window.clone()]]);
    assert_eq!(shown(&week, Some(4 - window.start)), [(0, 30.0), (1, 90.0)]);

    let hidden = pie_slices(&whole, &[false, true], Some(&[0.0, 1.0]), WHOLE, None);
    assert_eq!((hidden[0].series, percents(&hidden)), (1, vec![100]));
}

#[test]
fn a_day_opened_as_a_pie_keeps_the_percentages_of_its_tooltip() {
    for (a, b, expected) in [
        (29.0, 171.0, [15, 86]),
        (57.0, 143.0, [29, 72]),
        (28.999, 171.001, [14, 86]),
        (1e307, 3e307, [25, 75]),
    ] {
        let day = data(&[1.0], &[&[a], &[b]]);
        assert_eq!(percents(&pie_slices(&day, &[true, true], None, WHOLE, Some(0))), expected);
    }
}

#[test]
fn sums_that_leave_the_numbers_keep_their_shares() {
    let pair = pie_slices(&data(&[0.0], &[&[1e308], &[1e308]]), &[true, true], None, WHOLE, None);
    assert_eq!(percents(&pair), [50, 50]);
    assert!(pair.iter().all(|slice| near(slice.fraction, 0.5)));

    let single = pie_slices(&data(&[0.0, 1.0], &[&[1e308, 1e308]]), &[true], None, WHOLE, None);
    assert_eq!(percents(&single), [100]);
    assert!(near(single[0].fraction, 1.0));

    let weighted = pie_slices(&data(&[0.0], &[&[1e100], &[3e100]]), &[true, true], Some(&[1e308, 1e308]), WHOLE, None);
    assert_eq!(percents(&weighted), [25, 75]);

    let gaps = pie_slices(&data(&[0.0, 1.0], &[&[f64::INFINITY, 10.0]]), &[true], None, WHOLE, None);
    assert_eq!((sums(&gaps), percents(&gaps)), (vec![10.0], vec![100]));

    let short = pie_slices(&data(&[0.0, 1.0, 2.0], &[&[10.0]]), &[true], None, WHOLE, None);
    assert_eq!((sums(&short), percents(&short)), (vec![10.0], vec![100]));
}

#[test]
fn a_weight_that_makes_a_sum_fit_keeps_it_finite() {
    let data = data(&[0.0, 1.0], &[&[1e308, 1e308], &[1e308, 1e308]]);
    let slices = pie_slices(&data, &[true, true], Some(&[0.5, 0.5]), WHOLE, None);
    assert_eq!(percents(&slices), [50, 50]);
    for slice in slices {
        assert!((slice.sum - 1e308).abs() <= 1e299, "{}", slice.sum);
        assert!(near(slice.fraction, 0.5));
    }
}

#[test]
fn a_point_finds_the_slice_under_it() {
    let days: Vec<f64> = (0..10).map(|day| 1_704_067_200.0 + f64::from(day) * 86_400.0).collect();
    let slices = pie_slices(&data(&days, &[&[75.0; 10], &[25.0; 10]]), &[true, true], None, WHOLE, None);
    assert_eq!(percents(&slices), [75, 25]);
    let hit = |x, y| hit_pie(Point { x, y }, Point { x: 100.0, y: 100.0 }, 80.0, &slices);
    assert_eq!(hit(60.0, 100.0), Some(0));
    assert_eq!(hit(140.0, 100.0), Some(1));
    assert_eq!(hit(200.0, 200.0), None);
}

const CIRCLE: PieCircle = PieCircle { center: Point { x: 200.0, y: 150.0 }, radius: 150.0, reach: 140.0 };

fn sector(fraction: f64, start: f64) -> [f64; 2] {
    [start, start + fraction * 2.0 * PI]
}

#[test]
fn a_raised_slice_moves_along_its_middle_with_its_label() {
    let half = |count, raised| CIRCLE.place(sector(0.5, 0.0), 0.5, count, raised);
    assert_eq!(half(2, 0.0).center, CIRCLE.center);
    let raised = half(2, 1.0);
    assert!(near(raised.center.x, 200.0) && near(raised.center.y, 160.0), "{raised:?}");
    assert!(near(half(2, 0.5).center.y, 155.0));
    assert!(near(raised.label.y - half(2, 0.0).label.y, 10.0));
    assert_eq!(CIRCLE.place(sector(1.0, 0.0), 1.0, 1, 1.0).center, CIRCLE.center);
}

#[test]
fn labels_get_smaller_and_move_out_with_the_slice() {
    let large = CIRCLE.place(sector(0.5, 0.0), 0.5, 2, 0.0);
    assert_eq!(large.font_size, 22.0);
    assert!(near(large.label.x, 200.0) && near(large.label.y, 220.0), "{large:?}");
    let small = CIRCLE.place(sector(0.0625, -PI / 16.0), 0.0625, 2, 0.0);
    assert_eq!(small.font_size, 13.0);
    assert!(near(small.label.x, 305.0) && near(small.label.y, 150.0), "{small:?}");
}

#[test]
fn a_thin_slice_has_no_label_and_an_empty_circle_keeps_a_font_size() {
    assert_eq!(CIRCLE.place(sector(0.0149, 0.0), 0.0149, 3, 0.0).font_size, 0.0);
    assert!(CIRCLE.place(sector(0.015, 0.0), 0.015, 3, 0.0).font_size > 0.0);
    let empty = PieCircle { center: Point::default(), radius: 0.0, reach: 0.0 };
    assert_eq!(empty.place(sector(1.0, 0.0), 1.0, 1, 0.0).font_size, 1.0);
}

#[test]
fn slices_need_room_for_every_series_and_take_missing_weights_as_one() {
    use loom_charts::{cut_pie, weight_at};

    let chart = data(&[0., 1., 2.], &[&[1., 2., 3.], &[6.]]);
    let mut out = [PieSlice::default(); 2];
    let slices = |selected, weights: &[f64], output: &mut [PieSlice]| {
        cut_pie(&chart, |index| weight_at(weights, index), WHOLE, selected, output)
    };
    assert_eq!(slices(None, &[], &mut out[..1]), 0);
    assert_eq!(slices(None, &[], &mut out), 2);
    assert_eq!((out[0].sum, out[1].percent), (6., 50));
    assert_eq!(slices(None, &[0.5], &mut out), 2);
    assert_eq!((out[0].sum, out[1].percent), (3., 67));
    assert_eq!(slices(Some(2), &[1.], &mut out), 1);
    assert_eq!((out[0].sum, out[0].percent), (3., 100));
}
