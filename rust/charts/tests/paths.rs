use loom_charts::{
    ChartData, ChartKind, Error, PlotInput, PlotLayout, Series, Shape, Size, Span, decimate_stacked, y_range,
    zoom_window,
};

fn data(rows: &[&[f64]]) -> ChartData {
    let x = (0..rows[0].len()).map(|index| index as f64).collect();
    ChartData::new(x, rows.iter().map(|row| Series::new("", row.to_vec())).collect())
}

fn numbers(kind: ChartKind, rows: &[&[f64]], weights: &[f64], width: f64) -> Result<Vec<(usize, Vec<f64>)>, Error> {
    let input = PlotInput {
        data: &data(rows),
        kind,
        size: Size { width, height: 100.0 },
        scale: 1.0,
        range: Span::new(0.0, 1.0),
        left: Span::new(0.0, 10.0),
        right: None,
        weights,
        hovered: None,
        preview: true,
    };
    let mut paths = Vec::new();
    PlotLayout::default().paths(&input, |path| {
        paths.push((
            path.series,
            match path.shape {
                Shape::Line { points, .. } | Shape::Band { points } => points.iter().map(|point| point.y).collect(),
                Shape::Bars { rects, .. } => {
                    rects.iter().flat_map(|rect| [rect.x, rect.y, rect.width, rect.height]).collect()
                }
            },
        ));
    })?;
    Ok(paths)
}

#[test]
fn a_short_series_ends_at_its_last_value() {
    let long: Vec<f64> = (0..8).map(f64::from).collect();
    for width in [60.0, 4.0] {
        let paths = numbers(ChartKind::Line, &[&long, &[9.0, 7.0, 5.0]], &[1.0, 1.0], width).expect("paths");
        assert_eq!(paths[1], (1, vec![10.0, 30.0, 50.0]));
    }
    assert_eq!(numbers(ChartKind::StackedArea, &[&long, &[9.0]], &[1.0, 1.0], 60.0), Err(Error::ShortSeries));
    assert_eq!(numbers(ChartKind::Line, &[&long, &long], &[1.0], 60.0), Err(Error::MissingWeight));
}

#[test]
fn a_band_above_a_fading_series_starts_on_that_series() {
    let rows: [&[f64]; 4] = [&[1.0, 2.0, 3.0], &[500.0, 250.0, 0.0], &[2.0, 3.0, 4.0], &[1.0, 1.0, 1.0]];
    let paths = numbers(ChartKind::StackedArea, &rows, &[1.0, 0.004, 0.5, 1.0], 60.0).expect("paths");
    assert_eq!(
        paths,
        [
            (0, vec![90.0, 80.0, 70.0, 100.0, 100.0, 100.0]),
            (2, vec![60.0, 55.0, 50.0, 70.0, 70.0, 70.0]),
            (3, vec![50.0, 45.0, 40.0, 50.0, 55.0, 60.0]),
        ]
    );
}

#[test]
fn grouped_bars_stand_side_by_side_and_empty_ones_are_left_out() {
    let rows: [&[f64]; 3] = [&[2.0, 0.0, 4.0], &[6.0, -3.0, 8.0], &[5.0, 5.0, 10.0]];
    let paths = numbers(ChartKind::Bars, &rows, &[1.0, 0.0, 0.5], 60.0).expect("paths");
    assert_eq!(
        paths,
        [
            (0, vec![1.0, 80.0, 8.5, 20.0, 41.0, 60.0, 8.5, 40.0]),
            (2, vec![10.5, 75.0, 8.5, 25.0, 30.5, 75.0, 8.5, 25.0, 50.5, 50.0, 8.5, 50.0]),
        ]
    );
}

#[test]
fn percent_keeps_the_widest_change_of_an_inner_edge() {
    let (mut a, mut b, mut c) = (vec![4.0; 401], vec![3.0; 401], vec![5.0; 401]);
    (b[9], c[9], b[13], c[13]) = (8.0, 0.0, 0.0, 8.0);
    (a[17], b[17], c[17]) = (400.0, 300.0, 500.0);
    let bands = decimate_stacked(&data(&[&a, &b, &c]), &[0.5], 0..401, 17, true).expect("bands");
    assert_eq!(bands.xs.iter().filter(|x| **x == 9.0 || **x == 13.0).count(), 2);
    let middle = bands.bands().nth(1).expect("band");
    assert_eq!(
        (middle.iter().copied().fold(0.0, f64::max), middle.iter().copied().fold(100.0, f64::min)),
        (100.0, 20.0)
    );
}

#[test]
fn many_series_have_the_same_scale_as_a_plain_sum() {
    let rows: Vec<Vec<f64>> = (0..40)
        .map(|series| (0..1500).map(|index| f64::from((index * 37 + series * 101) % 53 - 6)).collect())
        .collect();
    let rows: Vec<&[f64]> = rows.iter().map(Vec::as_slice).collect();
    let sum = |index: usize| rows.iter().map(|row| row[index].max(0.0)).sum::<f64>();
    for window in [0..1500, 7..1400, 64..700] {
        let highest = window.clone().map(sum).fold(0.0, f64::max);
        let range = y_range(&data(&rows), ChartKind::StackedArea, &[], Some(&[1.0; 40]), window, false);
        assert_eq!(range, Ok((Span::new(0.0, highest), None)));
    }
}

#[test]
fn an_index_that_stops_swift_is_an_error() {
    assert_eq!(zoom_window(29, 30), Ok(23..30));
    assert_eq!(zoom_window(i64::MIN, 30), Err(Error::OutOfRange));
}

type Bar = (usize, Vec<loom_charts::Rect>, Option<loom_charts::Rect>);

fn bars(kind: ChartKind, series: &[&[f64]], (width, height): (f64, f64), top: f64, hovered: Option<usize>) -> Vec<Bar> {
    let days = (0..series[0].len()).map(|day| 1_704_067_200. + day as f64 * 86_400.).collect();
    let data = ChartData::new(days, series.iter().map(|values| Series::new("", values.to_vec())).collect());
    let input = PlotInput {
        data: &data,
        kind,
        size: Size { width, height },
        scale: 2.,
        range: Span::new(0., 1.),
        left: Span::new(0., top),
        right: None,
        weights: &[1., 1.],
        hovered,
        preview: false,
    };
    let mut shapes = Vec::new();
    PlotLayout::default()
        .paths(&input, |path| {
            if let Shape::Bars { rects, highlight } = path.shape {
                shapes.push((path.series, rects.to_vec(), highlight));
            }
        })
        .unwrap();
    shapes
}

#[test]
fn bars_of_grouped_and_stacked_charts_fit_the_plot() {
    let series: [&[f64]; 2] = [&[40., 80., 60., 100., 20., 90., 70.], &[10., 30., 90., 20., 50., 40., 60.]];
    for kind in [ChartKind::Bars, ChartKind::StackedBars] {
        let shapes = bars(kind, &series, (368., 175.), 200., None);
        let rects: Vec<_> = shapes.iter().flat_map(|shape| shape.1.iter()).collect();
        assert_eq!(rects.len(), 14, "{kind:?}");
        for rect in rects {
            assert!(rect.x >= 0. && rect.x + rect.width <= 368.5, "{kind:?}");
            assert!(rect.y >= 0. && rect.y + rect.height <= 175.5, "{kind:?}");
        }
    }
}

#[test]
fn a_hovered_column_lights_only_its_bars() {
    let series: [&[f64]; 2] = [&[40., 80., 60.], &[10., 30., 90.]];
    let plain = bars(ChartKind::Bars, &series, (300., 100.), 100., None);
    let hovered = bars(ChartKind::Bars, &series, (300., 100.), 100., Some(1));
    assert_eq!((plain.len(), hovered.len()), (2, 2));
    for (a, b) in plain.iter().zip(&hovered) {
        assert_eq!((a.0, &a.1), (b.0, &b.1));
        assert_eq!(a.2, None);
        assert_eq!(b.2, Some(a.1[1]));
    }
}
