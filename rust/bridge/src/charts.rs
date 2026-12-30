#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, find, keep};
use loom_charts::{
    ChartData, ChartKind, HitTest, Life, PieCount, PieLayout, PieSlice, Point, Samples, Sector,
    Series, Size, Span, Unit, ValueTick, VerticalScale, XFormat, cut_pie, decimate_stacked,
    hit_angles, hit_test, range_title, simulate, tracks, vertical_scale, weight_at, y_range,
};

fn kind(number: u32) -> Option<ChartKind> {
    use ChartKind::*;
    let kinds = [
        Line,
        Area,
        StackedArea,
        Bars,
        StackedBars,
        Percent,
        Step,
        Pie,
    ];
    kinds.get(number as usize).copied()
}

fn write(output: &mut [f64], numbers: &[f64]) -> bool {
    let is_whole = output.len() == numbers.len();
    if is_whole {
        output.copy_from_slice(numbers);
    }
    is_whole
}

pub(crate) fn series(values: Option<&[f64]>) -> LoomBridgeAnswer {
    keep(
        |_| values.map_or(0, <[f64]>::len),
        || Some(Samples::new(values?.to_vec())),
    )
}

fn kept_series(id: u64) -> Option<Series> {
    find::<Samples>(id).map(Series::from)
}

pub(crate) fn data(x: Option<&[f64]>, series: Option<&[u64]>) -> LoomBridgeAnswer {
    keep(
        |_| 0,
        || {
            let (x, ids) = (x?.to_vec(), series?);
            let mut kept = Vec::with_capacity(ids.len());
            for &id in ids {
                kept.push(match id {
                    0 => Series::new("", Vec::new()),
                    id => kept_series(id)?,
                });
            }
            Some(ChartData::new(x, kept))
        },
    )
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomChartRun {
    first: usize,
    end: usize,
}

impl From<std::ops::Range<usize>> for LoomChartRun {
    fn from(run: std::ops::Range<usize>) -> Self {
        Self {
            first: run.start,
            end: run.end,
        }
    }
}

pub(crate) fn limits(
    data: u64,
    number: u32,
    first: usize,
    end: usize,
    dual_axis: bool,
    weights: &[f64],
    output: &mut [f64],
) -> bool {
    let range = || {
        let (data, kind) = (find::<ChartData>(data)?, kind(number)?);
        y_range(&data, kind, &[], Some(weights), first..end, dual_axis).ok()
    };
    range().is_some_and(|(left, right)| {
        let right = right.unwrap_or(Span::new(0.0, 0.0));
        write(output, &[left.lower, left.upper, right.lower, right.upper])
    })
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LoomChartPoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

pub(crate) const LAST: LoomChartPoint = LoomChartPoint { x: -1.0, y: 0.0 };

pub(crate) fn bands(
    data: u64,
    first: usize,
    end: usize,
    buckets: usize,
    normalized: bool,
    weights: &[f64],
    output: &mut [f64],
) -> bool {
    let mut bands = || {
        let data = find::<ChartData>(data)?;
        let bands = decimate_stacked(&data, weights, first..end, buckets, normalized).ok()?;
        let (count, rows) = output.split_first_mut()?;
        let width = rows.len() / (data.series().len() + 1);
        *count = bands.xs.len() as f64;
        let sources = std::iter::once(bands.xs.as_slice()).chain(bands.bands());
        for (row, source) in rows.chunks_exact_mut(width.max(1)).zip(sources) {
            row.get_mut(..source.len())?.copy_from_slice(source);
        }
        Some(())
    };
    bands().is_some()
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoomChartScale {
    start: f64,
    step: f64,
    count: usize,
    intervals: usize,
    fraction_digits: usize,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct AxisCounts {
    left: usize,
    right: usize,
    intervals: usize,
}

pub(crate) fn aligned(left: usize, right: usize, show_left: bool, show_right: bool) -> AxisCounts {
    let scale = |count| VerticalScale { count, intervals: 0, ..Default::default() };
    let (a, b) = loom_charts::align_scales(scale(left), scale(right), show_left, show_right);
    AxisCounts { left: a.count, right: b.count, intervals: a.intervals }
}

pub(crate) fn number(kind: u8, value: f64, rate: f64) -> String {
    match kind {
        1 => loom_charts::scale_number(value),
        2 => loom_charts::currency_detail(value, "TON"),
        3 => loom_charts::usd_amount(value),
        4 => loom_charts::usd(value, "", rate),
        5 => loom_charts::usd(value, "TON", rate),
        6 => loom_charts::fixed(value, rate as u8 as usize),
        _ => loom_charts::detail_number(value),
    }
}

pub(crate) fn scale(range: Span, height: f64, percent: bool) -> LoomChartScale {
    let scale = vertical_scale(range, height, percent);
    LoomChartScale {
        start: scale.start,
        step: scale.step,
        count: scale.count,
        intervals: scale.intervals,
        fraction_digits: scale.fraction_digits,
    }
}

pub(crate) fn hit(x: &[f64], test: HitTest) -> LoomChartPoint {
    hit_test(x, test).map_or(LAST, |hit| LoomChartPoint {
        x: hit.index as f64,
        y: hit.normalized_x,
    })
}

pub(crate) fn slices(
    data: u64,
    range: Span,
    selected: usize,
    weights: &[f64],
    output: &mut [PieSlice],
) -> usize {
    let Some(data) = find::<ChartData>(data) else {
        return 0;
    };
    let weight = |index| weight_at(weights, index);
    cut_pie(&data, weight, range, Some(selected), output)
}

pub(crate) fn slice_hit(
    point: LoomChartPoint,
    center: LoomChartPoint,
    radius: f64,
    angles: &[LoomChartPoint],
) -> Option<usize> {
    let place = |LoomChartPoint { x, y }| Point { x, y };
    let angles = angles.iter().map(|angle| [angle.x, angle.y]);
    hit_angles(place(point), place(center), radius, angles)
}

impl From<Span> for LoomChartPoint {
    fn from(range: Span) -> Self {
        Self {
            x: range.lower,
            y: range.upper,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomChartValueAxis {
    start: f64,
    step: f64,
    lower: f64,
    upper: f64,
    rate: f64,
    fraction_digits: usize,
    unit: u32,
    converts: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomChartValueTicks {
    count: usize,
    fraction_digits: usize,
}

pub(crate) fn value_ticks(
    axis: LoomChartValueAxis,
    output: &mut [ValueTick],
) -> LoomChartValueTicks {
    let scale = VerticalScale {
        start: axis.start,
        step: axis.step,
        count: output.len(),
        intervals: 0,
        fraction_digits: axis.fraction_digits,
    };
    let unit = match axis.unit {
        0 => Unit::Plain,
        1 => Unit::Ton,
        _ => Unit::Currency,
    };
    let displayed = Span::new(axis.lower, axis.upper);
    let rate = axis.converts.then_some(axis.rate);
    let mut count = 0;
    let fraction_digits = loom_charts::value_ticks(scale, displayed, unit, rate, |tick| {
        output[count] = tick;
        count += 1;
    });
    LoomChartValueTicks {
        count,
        fraction_digits,
    }
}

const FORMATS: [XFormat; 5] = [
    XFormat::Auto,
    XFormat::Day,
    XFormat::Hour,
    XFormat::Minutes5,
    XFormat::TimeOfDay,
];

fn format(number: u32) -> XFormat {
    FORMATS
        .get(number as usize)
        .copied()
        .unwrap_or(XFormat::Auto)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoomChartSpan {
    lower: f64,
    upper: f64,
    known: bool,
}

impl From<Span> for LoomChartSpan {
    fn from(range: Span) -> Self {
        Self {
            lower: range.lower,
            upper: range.upper,
            known: true,
        }
    }
}

pub(crate) fn title(
    x: &[f64],
    range: Span,
    number: u32,
    step: f64,
    chart: u32,
    dual_axis: bool,
) -> LoomChartSpan {
    kind(chart)
        .and_then(|kind| range_title(x, range, format(number), step, kind, dual_axis))
        .map_or_else(LoomChartSpan::default, |title| {
            Span::new(title.from, title.to).into()
        })
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LoomPieCount {
    value: i64,
    target: i64,
    time: f64,
    landed: i64,
}

pub(crate) fn pie_counts(rows: &mut [LoomPieCount], steps: i64) -> bool {
    rows.iter_mut().all(|row| {
        let mut count = PieCount {
            value: row.value,
            time: row.time,
        };
        let landed = count.advance(row.target, steps);
        (row.value, row.time) = (count.value, count.time);
        row.landed = landed.unwrap_or(None).unwrap_or(0);
        landed.is_ok()
    })
}

pub(crate) fn pie_hover(
    selection: &[f64],
    shrinks: &[f64],
    selected: usize,
    step: f64,
    output: &mut [f64],
) -> usize {
    let (selection, shrinks, frames) =
        simulate(selection.to_vec(), shrinks.to_vec(), Some(selected), step);
    let (left, right) = output.split_at_mut(output.len() / 2);
    if let (Some(left), Some(right)) = (
        left.get_mut(..selection.len()),
        right.get_mut(..shrinks.len()),
    ) {
        left.copy_from_slice(&selection);
        right.copy_from_slice(&shrinks);
    }
    frames
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomPieFrame {
    width: f64,
    height: f64,
    stroke: f64,
}

impl From<LoomPieFrame> for PieLayout {
    fn from(frame: LoomPieFrame) -> Self {
        Self {
            size: Size {
                width: frame.width,
                height: frame.height,
            },
            stroke_width: frame.stroke,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoomPieTotal {
    total: f64,
    count: usize,
}

pub(crate) fn pie_sectors(frame: LoomPieFrame, sectors: &mut [Sector]) -> LoomPieTotal {
    let (count, total) = PieLayout::from(frame).lay(sectors);
    LoomPieTotal { total, count }
}

pub(crate) fn pie_hit(frame: LoomPieFrame, x: f64, y: f64, sectors: &[Sector]) -> Option<usize> {
    PieLayout::from(frame).place_at(Point { x, y }, sectors)
}

pub(crate) fn pie_tooltip(frame: LoomPieFrame, middle: f64) -> LoomChartPoint {
    let Point { x, y } = PieLayout::from(frame).tooltip_at(middle);
    LoomChartPoint { x, y }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoomPieLabel {
    size: f64,
    x: f64,
    y: f64,
}

pub(crate) fn pie_label(middle: f64, radius: f64) -> LoomPieLabel {
    let (size, Point { x, y }) = PieLayout::label(middle, radius);
    LoomPieLabel { size, x, y }
}

pub(crate) fn pie_lives(output: &mut [Life]) -> bool {
    let lives = tracks().iter().flat_map(|track| &track.cycle);
    let is_whole = lives.clone().count() == output.len();
    for (place, life) in output.iter_mut().zip(lives) {
        *place = *life;
    }
    is_whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DONE, REFUSED, free};
    use std::sync::Arc;

    fn keep_data(x: &[f64], rows: &[Vec<f64>]) -> u64 {
        let ids: Vec<u64> = rows.iter().map(|row| series(Some(row)).id).collect();
        let kept = data(Some(x), Some(&ids));
        assert_eq!(kept.state, DONE);
        assert!(ids.into_iter().all(free));
        kept.id
    }

    fn noise(count: usize, series: usize) -> (Vec<f64>, Vec<Vec<f64>>) {
        let mut state = 7u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 58) as f64 - 9.0
        };
        let x = (0..count).map(|index| index as f64).collect();
        (
            x,
            (0..series)
                .map(|_| (0..count).map(|_| next()).collect())
                .collect(),
        )
    }

    fn crate_data(x: &[f64], series: &[Vec<f64>]) -> ChartData {
        let series = series
            .iter()
            .map(|values| Series::new("", values.clone()))
            .collect();
        ChartData::new(x.to_vec(), series)
    }

    #[test]
    fn a_pointer_over_a_chart_without_points_hits_nothing() {
        let test = HitTest {
            range: Span::new(0.0, 1.0),
            normalized_x: 0.6,
            step_interval: 1.0,
            midpoint: false,
            leading_interval: 0.0,
        };
        assert_eq!(hit(&[], test), LAST);
        assert_eq!(
            hit(&[4.0, 5.0, 6.0], test),
            LoomChartPoint { x: 1.0, y: 0.5 }
        );
    }

    #[test]
    fn charts_share_a_series_and_refuse_one_that_is_gone() {
        assert_eq!(series(None).state, REFUSED);
        assert_eq!(data(None, Some(&[])).state, REFUSED);
        assert_eq!(data(Some(&[]), None).state, REFUSED);
        let row = series(Some(&[3.0, 5.0]));
        assert_eq!((row.length, row.state), (2, DONE));
        let charts = [&[row.id][..], &[0, row.id]].map(|ids| data(Some(&[1.0, 2.0]), Some(ids)).id);
        assert!(free(row.id));
        assert_eq!(data(Some(&[1.0, 2.0]), Some(&[row.id])).state, REFUSED);
        for (id, weights) in charts.into_iter().zip([&[1.0][..], &[1.0, 1.0]]) {
            let mut output = [0.0; 4];
            assert!(limits(id, 3, 0, 2, false, weights, &mut output));
            assert_eq!(output, [0.0, 5.0, 0.0, 0.0]);
            assert!(free(id));
            assert!(!limits(id, 3, 0, 2, false, weights, &mut output));
        }
    }

    #[test]
    fn a_chart_holds_the_kept_numbers_themselves() {
        let id = series(Some(&[3.0, 5.0])).id;
        let kept = find::<Samples>(id).unwrap();
        let charts = [(); 2].map(|_| data(Some(&[1.0, 2.0]), Some(&[id])).id);
        assert_eq!(Arc::strong_count(&kept), 4);
        assert!(free(id) && charts.into_iter().all(free));
        assert_eq!(Arc::strong_count(&kept), 1);
    }

    #[test]
    fn slices_need_room_for_every_series_and_take_missing_weights_as_one() {
        let id = keep_data(&[0.0, 1.0, 2.0], &[vec![1.0, 2.0, 3.0], vec![6.0]]);
        let mut out = [PieSlice::default(); 2];
        let ask = |selected, weights: &[f64], out: &mut [PieSlice]| {
            slices(id, Span::new(0.0, 1.0), selected, weights, out)
        };
        assert_eq!(ask(usize::MAX, &[], &mut out[..1]), 0);
        assert_eq!(ask(usize::MAX, &[], &mut out), 2);
        assert_eq!((out[0].sum, out[1].percent), (6.0, 50));
        assert_eq!(ask(usize::MAX, &[0.5], &mut out), 2);
        assert_eq!((out[0].sum, out[1].percent), (3.0, 67));
        assert_eq!(ask(2, &[1.0], &mut out), 1);
        assert_eq!((out[0].sum, out[0].percent), (3.0, 100));
        assert!(free(id));
        assert_eq!(ask(usize::MAX, &[], &mut out), 0);
    }

    #[test]
    fn limits_have_a_second_axis_only_when_the_chart_has_one() {
        let id = keep_data(&[1.0, 2.0], &[vec![3.0, 5.0], vec![-7.0, 2.0]]);
        let ask = |kind, first, end, dual_axis| {
            let mut output = [0.0; 4];
            limits(id, kind, first, end, dual_axis, &[1.0, 1.0], &mut output).then_some(output)
        };
        assert_eq!(ask(0, 0, 2, true), Some([3.0, 5.0, -7.0, 2.0]));
        assert_eq!(ask(0, 0, 2, false), Some([-7.0, 5.0, 0.0, 0.0]));
        assert_eq!(ask(0, 2, 2, true), Some([0.0, 1.0, 0.0, 1.0]));
        assert_eq!(ask(5, 0, usize::MAX, true), Some([0.0, 100.0, 0.0, 0.0]));
        assert_eq!(ask(8, 0, 2, false), None);
        for length in [0, 3, 5] {
            assert!(!limits(
                id,
                0,
                0,
                2,
                false,
                &[1.0, 1.0],
                &mut vec![0.0; length]
            ));
        }
        assert!(free(id));
    }

    #[test]
    fn bands_stand_in_rows_of_one_width() {
        let (x, series) = noise(400, 2);
        let (id, data) = (keep_data(&x, &series), crate_data(&x, &series));
        for (end, buckets, width) in [(400, 16, 16), (10, 16, 10), (400, 17, 20)] {
            let expected = decimate_stacked(&data, &[1.0], 3..end, buckets, true).unwrap();
            let mut numbers = vec![0.0; 1 + 3 * width];
            assert!(bands(id, 3, end, buckets, true, &[1.0], &mut numbers));
            let count = numbers[0] as usize;
            let row = |index: usize| &numbers[1 + index * width..][..count];
            assert_eq!(row(0), expected.xs);
            assert_eq!([row(1), row(2)], *expected.bands().collect::<Vec<_>>());
        }
        assert!(!bands(id, 0, 400, 16, false, &[], &mut [0.0; 46]));
        assert!(!bands(id, 0, 400, 16, false, &[], &mut []));
        assert!(free(id));
    }

    #[test]
    fn limits_skip_missing_numbers_and_reach_the_last_one() {
        let row = vec![4.0, 1.0, 2.0, f64::NAN, 9.0];
        let id = keep_data(&[0.0, 1.0, 2.0, 3.0, 4.0], &[row]);
        let ask = |first, end| {
            let mut output = [0.0; 4];
            limits(id, 0, first, end, false, &[1.0], &mut output).then_some([output[0], output[1]])
        };
        for (first, end) in [(0, 5), (1, 5), (1, usize::MAX)] {
            assert_eq!(ask(first, end), Some([1.0, 9.0]));
        }
        assert_eq!(ask(0, 2), Some([1.0, 4.0]));
        for (first, end) in [(3, 4), (2, 2), (1, 0), (5, 9)] {
            assert_eq!(ask(first, end), Some([0.0, 1.0]));
        }
        assert!(free(id));
        assert_eq!(ask(0, 5), None);
    }
}
