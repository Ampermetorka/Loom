use loom_charts::{
    ChartData, ChartKind, ChartOptions, ChartStrings, DateStyle, Ink, Label, Mark, Point, Series, Size, Tone, Tooltip,
    TooltipDrawing, TooltipLayout, XFormat, currency_detail, detail_date, usd,
};

fn data(x: &[f64], rows: &[(&str, &[f64])]) -> ChartData {
    ChartData::new(x.to_vec(), rows.iter().map(|(name, values)| Series::new(*name, values.to_vec())).collect())
}

fn members() -> ChartData {
    data(&[1.0, 2.5], &[("Joined", &[30.0, 10.0]), ("Left", &[-5.0, 20.0]), ("Muted", &[70.0, 10.0])])
}

fn money(currency: &str, rate: f64) -> ChartOptions {
    ChartOptions { currency: currency.into(), rate, ..ChartOptions::default() }
}

fn tooltip(kind: ChartKind, options: &ChartOptions, visible: &[bool], zoomed: bool, index: usize) -> Option<Tooltip> {
    Tooltip::new(&members(), kind, options, visible, zoomed, index)
}

fn all(kind: ChartKind, options: &ChartOptions) -> Tooltip {
    tooltip(kind, options, &[true; 3], false, 0).expect("a tooltip")
}

fn labels(tooltip: &Tooltip) -> Vec<&str> {
    tooltip.rows.iter().map(|row| row.label.as_str()).collect()
}

fn values(tooltip: &Tooltip) -> Vec<&str> {
    tooltip.rows.iter().map(|row| row.value.as_str()).collect()
}

fn shares(data: &ChartData) -> Vec<String> {
    let visible = vec![true; data.series().len()];
    let shown = Tooltip::new(data, ChartKind::Percent, &ChartOptions::default(), &visible, false, 0);
    shown.expect("a tooltip").rows.into_iter().map(|row| row.share).collect()
}

#[test]
fn rows_follow_the_visible_series() {
    let plain = ChartOptions::default();
    let line = tooltip(ChartKind::Line, &plain, &[true, false, true], false, 0).unwrap();
    assert_eq!((labels(&line), values(&line)), (vec!["Joined", "Muted"], vec!["30", "70"]));
    assert_eq!(line.rows.iter().map(|row| row.tone).collect::<Vec<_>>(), [Tone::Series(0), Tone::Series(2)]);
    assert_eq!(line.title, detail_date(1.0, false));
    assert!(!line.shows_shares);
    assert_eq!(tooltip(ChartKind::Line, &plain, &[false; 3], false, 0), None);
    assert_eq!(tooltip(ChartKind::Line, &plain, &[true; 3], false, 2), None);
}

#[test]
fn shares_ignore_negative_values_and_round_half_up() {
    assert_eq!(shares(&members()), ["30%", "0%", "70%"]);
    assert!(all(ChartKind::Percent, &ChartOptions::default()).shows_shares);
    assert_eq!(shares(&data(&[1.0], &[("A", &[3.0]), ("B", &[5.0])])), ["38%", "63%"]);
}

#[test]
fn shares_round_exact_half_percent_counts_up() {
    for (a, b, expected) in [
        (29.0, 171.0, ["15%", "86%"]),
        (57.0, 143.0, ["29%", "72%"]),
        (28.999, 171.001, ["14%", "86%"]),
        (1e307, 3e307, ["25%", "75%"]),
    ] {
        assert_eq!(shares(&data(&[1.0], &[("A", &[a]), ("B", &[b])])), expected);
    }
}

#[test]
fn shares_survive_sums_that_leave_the_numbers_and_a_short_series_has_a_zero() {
    assert_eq!(shares(&data(&[1.0], &[("A", &[1e308]), ("B", &[1e308])])), ["50%", "50%"]);
    assert_eq!(shares(&data(&[1.0], &[("A", &[f64::INFINITY]), ("B", &[10.0])])), ["0%", "100%"]);
    let short = data(&[1.0, 2.0], &[("A", &[10.0])]);
    for (kind, options) in [(ChartKind::Line, ChartOptions::default()), (ChartKind::Bars, money("TON", 0.0))] {
        let shown = Tooltip::new(&short, kind, &options, &[true], false, 1).unwrap();
        assert_eq!(values(&shown), ["0"], "{kind:?}");
    }
}

#[test]
fn only_stacked_bars_of_several_series_have_a_total() {
    for name in ["Total", "Together"] {
        let strings = ChartStrings { total: name.into(), ..ChartStrings::default() };
        let options = ChartOptions { strings, ..ChartOptions::default() };
        let stacked = all(ChartKind::StackedBars, &options);
        let total = stacked.rows.last().unwrap();
        assert_eq!((stacked.rows.len(), total.label.as_str(), total.value.as_str()), (4, name, "100"));
        assert_eq!(total.tone, Tone::Text);
        let one = tooltip(ChartKind::StackedBars, &options, &[true, false, false], false, 0).unwrap();
        assert_eq!(labels(&one), ["Joined"]);
        assert_eq!(all(ChartKind::Bars, &options).rows.len(), 3);
    }
}

#[test]
fn a_currency_replaces_the_rows_of_the_series() {
    let stars = all(ChartKind::Bars, &money("XTR", 0.013));
    assert_eq!(labels(&stars), ["Revenue", "Revenue in USD"]);
    assert_eq!(values(&stars), [currency_detail(30.0, "XTR"), usd(30.0, "XTR", 0.013)]);
    assert_eq!(values(&stars), ["30", "~$0.390"]);
    assert_eq!((stars.rows[0].currency.as_str(), stars.rows[1].currency.as_str()), ("XTR", ""));
    assert_eq!((stars.rows[0].tone, stars.rows[1].tone), (Tone::Series(0), Tone::Text));
    assert_eq!(labels(&all(ChartKind::Bars, &money("TON", 0.0))), ["Revenue (TON)"]);
}

#[test]
fn a_step_is_named_by_its_hour_unless_the_chart_has_two_axes() {
    let title = |kind, x_format, dual_axis, zoomed, index| {
        let options = ChartOptions { x_format, dual_axis, ..ChartOptions::default() };
        tooltip(kind, &options, &[true; 3], zoomed, index).unwrap().title
    };
    let hour = |text: &str| Label::Text(text.into());
    use {ChartKind::*, XFormat::*};
    assert_eq!(title(Step, Auto, false, false, 1), hour("2:00"));
    assert_eq!(title(Step, Auto, true, false, 0), detail_date(1.0, false));
    assert_eq!(title(Line, TimeOfDay, false, false, 1), hour("2:00"));
    assert_eq!(title(Bars, TimeOfDay, false, true, 0), hour("1:00"));
    assert_eq!(title(Step, TimeOfDay, true, true, 1), hour("2:00"));
}

#[test]
fn a_step_of_days_is_named_by_its_date() {
    let days = data(&[1_704_067_200.0, 1_704_153_600.0], &[("Views", &[30.0, 10.0])]);
    for x_format in [XFormat::Auto, XFormat::Day] {
        let options = ChartOptions { x_format, ..ChartOptions::default() };
        let shown = Tooltip::new(&days, ChartKind::Step, &options, &[true], false, 1).unwrap();
        assert_eq!(shown.title, Label::Date { seconds: 1_704_153_600.0, style: DateStyle::Medium }, "{x_format:?}");
    }
}

#[test]
fn an_arrow_marks_the_charts_that_open_on_a_click() {
    let arrow = |kind, zoomable, zoom_to_pie, zoomed| {
        let options = ChartOptions { zoomable, zoom_to_pie, ..ChartOptions::default() };
        tooltip(kind, &options, &[true; 3], zoomed, 0).unwrap().shows_arrow
    };
    assert!(!arrow(ChartKind::Line, false, false, false));
    assert!(arrow(ChartKind::Line, true, false, false));
    assert!(!arrow(ChartKind::Line, true, false, true));
    assert!(arrow(ChartKind::Percent, false, true, false));
    assert!(!arrow(ChartKind::Area, false, true, false));
}

#[test]
fn a_slice_shows_its_series_and_its_sum_without_a_title() {
    let pie = |options: &ChartOptions, index, sum| Tooltip::pie(&members(), options, true, index, sum);
    let shown = pie(&ChartOptions::default(), 2, 80.0).unwrap();
    assert_eq!((&shown.title, labels(&shown), values(&shown)), (&Label::Text("".into()), vec!["Muted"], vec!["80"]));
    assert_eq!(pie(&ChartOptions::default(), 3, 80.0), None);
    for zoomed in [false, true] {
        let ton = Tooltip::pie(&members(), &money("TON", 0.0), zoomed, 0, 1_500_000_000.0).unwrap();
        assert_eq!((values(&ton), ton.rows[0].currency.as_str()), (vec!["1.5"], "TON"));
    }
}

#[test]
fn columns_and_rows_have_their_places() {
    let percent = all(ChartKind::Percent, &ChartOptions::default());
    let plain = TooltipLayout::new(&percent, "1", false, 90.0, &[40.0, 20.0, 35.0], &[14.0, 7.0, 14.5]);
    assert_eq!(plain.size, Size { width: 174.0, height: 88.0 });
    let columns = [plain.title_x, plain.label_x, plain.share_trailing, plain.value_trailing, plain.arrow_x];
    assert_eq!(columns, [12.0, 57.0, 43.0, 162.0, 158.0]);
    assert_eq!([plain.title_y, plain.row_y(0), plain.row_y(2)], [8.0, 26.0, 62.0]);
    assert_eq!(plain.corner_radius, 5.0);
    let glass = TooltipLayout::new(&percent, "1", true, 10.0, &[40.0, 20.0, 35.0], &[14.0, 7.0, 14.0]);
    assert_eq!((glass.size, glass.corner_radius), (Size { width: 151.0, height: 92.0 }, 14.0));
}

#[test]
fn a_tooltip_without_a_title_starts_at_the_top() {
    let pie = Tooltip::pie(&members(), &ChartOptions::default(), true, 0, 1.0).unwrap();
    let layout = TooltipLayout::new(&pie, "", false, 0.0, &[10.0], &[5.0]);
    assert_eq!((layout.row_y(0), layout.size), (8.0, Size { width: 89.0, height: 34.0 }));
}

#[test]
fn long_labels_stay_clear_of_the_values() {
    let content = all(ChartKind::Bars, &money("TON", 5.0));
    let (labels, values) = ([90.0, 100.0], [20.0, 35.0]);
    for glass in [false, true] {
        let layout = TooltipLayout::new(&content, "1", glass, 70.0, &labels, &values);
        for (label, value) in labels.iter().zip(values) {
            assert!(layout.value_trailing - value - (layout.label_x + label) >= 8.0, "{glass}");
        }
    }
}

#[test]
fn the_icon_of_a_currency_widens_its_column() {
    let content = all(ChartKind::Bars, &money("TON", 0.0));
    let layout = TooltipLayout::new(&content, "", false, 0.0, &[10.0], &[20.0]);
    assert_eq!(layout.size.width, 24.0 + 60.0 + 20.0 + 11.0);
}

#[test]
fn a_tooltip_stays_inside_the_chart() {
    let left = |anchor, container| TooltipLayout::origin_x(anchor, 100.0, container);
    assert_eq!([left(200.0, 300.0), left(50.0, 300.0), left(90.0, 180.0), left(10.0, 60.0)], [92.0, 58.0, 80.0, 0.0]);
}

#[test]
fn a_drawing_measures_and_places_its_texts() {
    let width = |text: &str, bold: bool| text.chars().count() as f64 * if bold { 7.0 } else { 6.0 };
    let shown = all(ChartKind::Percent, &ChartOptions { zoom_to_pie: true, ..ChartOptions::default() });
    let text = |text: &str, bold, ink, x, y| Mark::Text { text: text.into(), bold, ink, baseline: Point { x, y } };
    for (glass, title, ink, side, top) in
        [(false, Ink::Secondary, Ink::Secondary, 12.0, 8.0), (true, Ink::Text, Ink::SoftText, 16.0, 10.0)]
    {
        let drawing = TooltipDrawing::new(&shown, "1 Jan", glass, width);
        let right = side + 45.0 + 60.0 + 14.0;
        assert_eq!(drawing.layout.size, Size { width: right + side, height: 2.0 * top + 72.0 });
        assert_eq!(drawing.marks.len(), 2 + 3 * 3);
        assert_eq!(drawing.marks[0], text("1 Jan", true, title, side, top + 13.0));
        assert_eq!(drawing.marks[1], text("›", true, Ink::Secondary, right - 4.0, top + 13.0));
        assert_eq!(
            drawing.marks[2..5],
            [
                text("30%", true, ink, side + 31.0 - 21.0, top + 31.0),
                text("Joined", false, ink, side + 45.0, top + 31.0),
                text("30", true, Ink::Series(0), right - 14.0, top + 31.0),
            ]
        );
    }
    let money = TooltipDrawing::new(&all(ChartKind::Bars, &money("TON", 5.0)), "", false, width);
    let icons = money.marks.iter().filter_map(|mark| match mark {
        Mark::Currency { currency, ink, origin } => Some((currency.as_str(), *ink, *origin)),
        Mark::Text { .. } => None,
    });
    let icon = Point { x: money.layout.value_trailing - 7.0 * 10.0 - 11.0, y: 12.0 };
    assert_eq!(icons.collect::<Vec<_>>(), [("TON", Ink::Series(0), icon)]);
}
