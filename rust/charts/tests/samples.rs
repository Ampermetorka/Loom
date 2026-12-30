use loom_charts::{ChartData, ChartKind, ChartOptions, Series, Span, Tooltip, XFormat, range_title, y_range};

fn data(x: &[f64], rows: &[&[f64]]) -> ChartData {
    ChartData::from_samples(x.to_vec(), rows.iter().map(|row| (String::new(), row.to_vec())).collect())
}

fn rows(data: &ChartData) -> Vec<&[f64]> {
    data.series().iter().map(|series| series.values()).collect()
}

#[test]
fn samples_follow_the_order_of_the_axis() {
    let short = data(&[3.0, 1.0, 2.0], &[&[30.0, 10.0, 20.0]]);
    assert_eq!((short.x(), rows(&short)), (&[1.0, 2.0, 3.0][..], vec![&[10.0, 20.0, 30.0][..]]));
    let uneven = data(&[4.0, 2.0, 2.0, 3.0], &[&[40.0, 21.0, 22.0, 30.0, 999.0], &[4.5, 1.0], &[]]);
    assert_eq!(uneven.x(), [2.0, 2.0, 3.0, 4.0]);
    assert_eq!(rows(&uneven), [&[21.0, 22.0, 30.0, 40.0], &[1.0, 0.0, 0.0, 4.5], &[0.0; 4]]);

    let axis: Vec<f64> = (0..300).rev().map(f64::from).collect();
    let row: Vec<f64> = (0..295).map(|index| f64::from(index) * 2.0).collect();
    let reversed = data(&axis, &[&row]);
    assert_eq!(rows(&reversed)[0][..6], [0.0, 0.0, 0.0, 0.0, 0.0, 588.0]);
    for (window, low, high) in [(0..64, 0.0, 588.0), (25..295, 10.0, 548.0)] {
        let range = y_range(&reversed, ChartKind::Line, &[true], None, window, false);
        assert_eq!(range, Ok((Span::new(low, high), None)));
    }
}

#[test]
fn a_chart_without_an_axis_counts_its_samples_and_keeps_only_real_numbers() {
    let counted = data(&[], &[&[f64::INFINITY, f64::NAN, 1e101, -3.0], &[2.0]]);
    assert_eq!(counted.x(), [0.0, 1.0, 2.0, 3.0]);
    assert_eq!(rows(&counted), [&[0.0, 0.0, 1e100, -3.0], &[2.0, 0.0, 0.0, 0.0]]);
    assert!(data(&[], &[]).x().is_empty());
}

#[test]
fn bars_and_steps_begin_one_step_before_the_first_sample() {
    let data = data(&[10.0, 13.0, 16.0], &[]);
    let early = [ChartKind::Bars, ChartKind::StackedBars, ChartKind::Step];
    let others = [ChartKind::Line, ChartKind::Area, ChartKind::StackedArea, ChartKind::Percent, ChartKind::Pie];
    for (kinds, leading) in [(&early[..], 3.0), (&others[..], 0.0)] {
        for &kind in kinds {
            assert_eq!(data.leading_interval(kind), leading, "{kind:?}");
        }
    }
}

#[test]
fn a_chart_without_a_first_date_has_no_title() {
    for x in [&[][..], &[f64::NAN, 1_704_067_200.0]] {
        assert_eq!(range_title(x, Span::new(0.0, 1.0), XFormat::Day, 86_400.0, ChartKind::Line, false), None);
    }
}

#[test]
fn a_tooltip_lists_the_shown_series_or_names_its_slice() {
    let series = vec![Series::new("Joined", vec![30.0, 15.0, 5.0]), Series::new("Left", vec![10.0, 0.0, 5.0])];
    let (data, plain) = (ChartData::new(vec![1.0, 2.0, 3.0], series), ChartOptions::default());
    let rows = |shown: Option<Tooltip>| {
        let rows = shown?.rows.into_iter().map(|row| row.label + " " + &row.value);
        Some(rows.collect::<Vec<_>>().join(", "))
    };
    let line = |index, visible: [bool; 2]| rows(Tooltip::new(&data, ChartKind::Line, &plain, &visible, false, index));
    assert_eq!(line(0, [true, true]).as_deref(), Some("Joined 30, Left 10"));
    assert_eq!(line(0, [false, true]).as_deref(), Some("Left 10"));
    assert_eq!((line(0, [false, false]), line(3, [true, true])), (None, None));
    let slice = |index| rows(Tooltip::pie(&data, &plain, false, index, 45.0));
    assert_eq!((slice(1).as_deref(), slice(2)), (Some("Left 45"), None));
}
