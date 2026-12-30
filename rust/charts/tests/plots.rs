use loom_charts::{ChartData, ChartKind, PlotInput, PlotLayout, Point, Rect, Series, Shape, Size, Span};

#[derive(Debug, PartialEq)]
enum Drawn {
    Line { points: Vec<Point>, stroke: bool, floor: Option<[Point; 2]> },
    Band(Vec<Point>),
    Bars { rects: Vec<Rect>, highlight: Option<Rect> },
}

fn data(x: &[f64], rows: &[&[f64]]) -> ChartData {
    ChartData::new(x.to_vec(), rows.iter().map(|row| Series::new("", row.to_vec())).collect())
}

fn input<'a>(data: &'a ChartData, kind: ChartKind, weights: &'a [f64]) -> PlotInput<'a> {
    PlotInput {
        data,
        kind,
        size: Size { width: 60.0, height: 100.0 },
        scale: 1.0,
        range: Span::new(0.0, 1.0),
        left: Span::new(0.0, 10.0),
        right: None,
        weights,
        hovered: None,
        preview: false,
    }
}

fn draw(layout: &mut PlotLayout, input: PlotInput) -> Vec<(usize, Drawn)> {
    let mut paths = Vec::new();
    let result = layout.paths(&input, |path| {
        let shape = match path.shape {
            Shape::Line { points, stroke, underlay } => {
                Drawn::Line { points: points.to_vec(), stroke, floor: underlay }
            }
            Shape::Band { points } => Drawn::Band(points.to_vec()),
            Shape::Bars { rects, highlight } => Drawn::Bars { rects: rects.to_vec(), highlight },
        };
        paths.push((path.series, shape));
    });
    assert_eq!(result, Ok(()));
    paths
}

fn paths(input: PlotInput) -> Vec<(usize, Drawn)> {
    draw(&mut PlotLayout::default(), input)
}

fn points(places: &[(f64, f64)]) -> Vec<Point> {
    places.iter().map(|&(x, y)| Point { x, y }).collect()
}

fn rects(places: &[[f64; 4]]) -> Vec<Rect> {
    places.iter().map(|&[x, y, width, height]| Rect { x, y, width, height }).collect()
}

fn sample() -> ChartData {
    data(&[1.0, 2.0, 3.0], &[&[2.0, 6.0, 4.0]])
}

#[test]
fn an_area_closes_at_its_floor_and_its_preview_is_a_line() {
    let (data, mut layout) = (sample(), PlotLayout::default());
    let line = points(&[(0.0, 80.0), (30.0, 40.0), (60.0, 60.0)]);
    let floor = Some([Point { x: 60.0, y: 100.0 }, Point { x: 0.0, y: 100.0 }]);
    let area = input(&data, ChartKind::Area, &[1.0]);
    assert_eq!(draw(&mut layout, area), [(0, Drawn::Line { points: line.clone(), stroke: false, floor })]);
    let preview = PlotInput { preview: true, ..area };
    assert_eq!(draw(&mut layout, preview), [(0, Drawn::Line { points: line, stroke: true, floor: None })]);
}

#[test]
fn a_step_starts_one_interval_before_its_first_sample() {
    let data = sample();
    let steps = [(0.0, 80.0), (20.0, 80.0), (20.0, 40.0), (40.0, 40.0), (40.0, 60.0), (60.0, 60.0)];
    let step = PlotInput { preview: true, ..input(&data, ChartKind::Step, &[1.0]) };
    assert_eq!(paths(step), [(0, Drawn::Line { points: points(&steps), stroke: true, floor: None })]);
}

#[test]
fn the_highlight_of_a_bar_goes_with_the_pointer() {
    let (data, mut layout) = (sample(), PlotLayout::default());
    let bars = input(&data, ChartKind::Bars, &[1.0]);
    let hovered = draw(&mut layout, PlotInput { hovered: Some(1), ..bars });
    let [(0, Drawn::Bars { rects: first, highlight })] = &hovered[..] else { panic!("{hovered:?}") };
    assert_eq!(*highlight, Some(Rect { x: 21.0, y: 40.0, width: 18.0, height: 60.0 }));
    assert_eq!(draw(&mut layout, bars), [(0, Drawn::Bars { rects: first.clone(), highlight: None })]);
}

#[test]
fn the_highlight_covers_the_bar_that_merges_the_hovered_sample() {
    let x: Vec<f64> = (0..40).map(f64::from).collect();
    let row: Vec<f64> = (1..=40).rev().map(f64::from).collect();
    let data = data(&x, &[&row]);
    let drawn = paths(PlotInput {
        size: Size { width: 8.0, height: 100.0 },
        left: Span::new(0.0, 40.0),
        hovered: Some(6),
        ..input(&data, ChartKind::Bars, &[1.0])
    });
    let [(0, Drawn::Bars { rects, highlight })] = &drawn[..] else { panic!("{drawn:?}") };
    assert_eq!(rects.len(), 8);
    assert_eq!(*highlight, Some(rects[1]));
}

#[test]
fn stacked_bars_have_weighted_heights_and_skip_hidden_series() {
    let data = data(&[1.0, 2.0], &[&[2.0, 2.0], &[9.0, 9.0], &[6.0, 6.0]]);
    let stack = input(&data, ChartKind::StackedBars, &[1.0, 0.0, 0.5]);
    let highlights: Vec<_> = paths(PlotInput { hovered: Some(1), ..stack })
        .into_iter()
        .map(|(series, shape)| match shape {
            Drawn::Bars { highlight, .. } => (series, highlight),
            other => panic!("{other:?}"),
        })
        .collect();
    let bar = |y, height| Some(Rect { x: 30.0, y, width: 30.35, height });
    assert_eq!(highlights, [(0, bar(80.0, 20.0)), (2, bar(50.0, 30.0))]);
}

#[test]
fn a_band_of_shares_returns_along_the_floor() {
    let data = sample();
    let band = [(0.0, 0.0), (30.0, 0.0), (60.0, 0.0), (60.0, 100.0), (30.0, 100.0), (0.0, 100.0)];
    assert_eq!(paths(input(&data, ChartKind::Percent, &[1.0])), [(0, Drawn::Band(points(&band)))]);
}

#[test]
fn a_stacked_area_stands_on_zero_when_the_axis_goes_below_it() {
    let data = data(&[0.0, 1.0, 2.0], &[&[0.0, 5.0, 10.0]]);
    let area = PlotInput { left: Span::new(-10.0, 10.0), ..input(&data, ChartKind::StackedArea, &[1.0]) };
    let band = [(0.0, 50.0), (30.0, 25.0), (60.0, 0.0), (60.0, 50.0), (30.0, 50.0), (0.0, 50.0)];
    assert_eq!(paths(area), [(0, Drawn::Band(points(&band)))]);
}

#[test]
fn narrow_bars_have_no_gaps() {
    let data = data(&[0.0, 1.0, 2.0], &[&[2.0, 4.0, 6.0]]);
    let bars = PlotInput { size: Size { width: 12.0, height: 100.0 }, ..input(&data, ChartKind::Bars, &[1.0]) };
    let rects = rects(&[[0.0, 80.0, 4.0, 20.0], [4.0, 60.0, 4.0, 40.0], [8.0, 40.0, 4.0, 60.0]]);
    assert_eq!(paths(bars), [(0, Drawn::Bars { rects, highlight: None })]);
}

#[test]
fn stacked_bars_stand_on_zero_when_the_axis_goes_below_it() {
    let data = data(&[1.0, 2.0], &[&[2.0, 2.0], &[3.0, 3.0]]);
    let stack =
        PlotInput { left: Span::new(-10.0, 10.0), preview: true, ..input(&data, ChartKind::StackedBars, &[1.0, 1.0]) };
    let bars =
        |y, height| Drawn::Bars { rects: rects(&[[0.0, y, 30.3, height], [30.0, y, 30.3, height]]), highlight: None };
    assert_eq!(paths(stack), [(0, bars(40.0, 10.0)), (1, bars(25.0, 15.0))]);
}

fn value(series: usize, index: usize) -> f64 {
    ((index * 37 + series * 101) % 53) as f64 - 6.0
}

fn mixed(count: usize) -> ChartData {
    let x: Vec<f64> = (0..count).map(|index| index as f64 * 2.0).collect();
    let rows: Vec<Vec<f64>> = (0..4).map(|series| (0..count).map(|index| value(series, index)).collect()).collect();
    data(&x, &rows.iter().map(Vec::as_slice).collect::<Vec<_>>())
}

#[test]
fn stacked_bars_stand_on_each_other_and_skip_empty_values() {
    const WEIGHTS: [f64; 4] = [1.0, 0.5, 0.0, 1.0];
    let data = mixed(30);
    let drawn = paths(PlotInput {
        size: Size { width: 300.0, height: 100.0 },
        left: Span::new(0.0, 200.0),
        ..input(&data, ChartKind::StackedBars, &WEIGHTS)
    });
    assert_eq!(drawn.iter().map(|path| path.0).collect::<Vec<_>>(), [0, 1, 3]);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let mut bottoms = [100.0; 30];
    for (series, shape) in drawn {
        let Drawn::Bars { rects, .. } = shape else { panic!("{shape:?}") };
        let mut rects = rects.into_iter();
        for (index, bottom) in bottoms.iter_mut().enumerate() {
            let height = value(series, index).max(0.0) * WEIGHTS[series] / 2.0;
            if height > 0.0 {
                let rect = rects.next().expect("a bar");
                assert!(near(rect.x, index as f64 * 10.0), "{rect:?}");
                assert!(near(rect.y + rect.height, *bottom), "{rect:?}");
                assert!(near(rect.height, height.max(0.5)), "{rect:?}");
                *bottom -= height;
            }
        }
        assert_eq!(rects.next(), None);
    }
}

#[test]
fn the_hovered_bar_is_one_of_the_drawn_bars() {
    let data = mixed(400);
    for kind in [ChartKind::Bars, ChartKind::StackedBars] {
        for (width, hovered) in [(60.0, 7), (60.0, 391), (900.0, 250)] {
            let drawn = paths(PlotInput {
                size: Size { width, height: 100.0 },
                left: Span::new(0.0, 200.0),
                hovered: Some(hovered),
                ..input(&data, kind, &[1.0, 0.5, 0.0, 0.75])
            });
            assert_eq!(drawn.iter().map(|path| path.0).collect::<Vec<_>>(), [0, 1, 3]);
            let mut count = 0;
            for (_, shape) in drawn {
                let Drawn::Bars { rects, highlight } = shape else { panic!("{shape:?}") };
                if let Some(highlight) = highlight {
                    assert!(rects.contains(&highlight));
                    count += 1;
                }
            }
            assert!(count > 0, "{kind:?} {width} {hovered}");
        }
    }
}

#[test]
fn the_first_bar_fills_its_hit_interval_when_the_first_two_times_are_equal() {
    let data = data(&[10.0, 10.0, 20.0], &[&[2.0, 6.0, 4.0]]);
    let interval = data.step_interval();
    assert_eq!(interval, 5.0);
    for (kind, expected) in [
        (ChartKind::Bars, Rect { x: 1.0, y: 80.0, width: 18.0, height: 20.0 }),
        (ChartKind::StackedBars, Rect { x: 0.0, y: 80.0, width: 20.35, height: 20.0 }),
    ] {
        let hit = loom_charts::hit_test(
            data.x(),
            loom_charts::HitTest {
                range: Span::new(0.0, 1.0),
                normalized_x: 0.15,
                step_interval: interval,
                midpoint: true,
                leading_interval: interval,
            },
        ).unwrap();
        assert_eq!(hit.index, 0);
        let drawn = paths(PlotInput { hovered: Some(hit.index), ..input(&data, kind, &[1.0]) });
        let [(0, Drawn::Bars { rects, highlight })] = &drawn[..] else { panic!("{drawn:?}") };
        assert_eq!((rects[0], *highlight), (expected, Some(expected)), "{kind:?}");
    }
}
